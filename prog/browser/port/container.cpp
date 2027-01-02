/*
 * litehtml's document_container, implemented for this machine.
 *
 * litehtml asks its embedder for everything it does not own: a font handle and
 * its metrics, text measurement, and every drawing operation. This is that
 * layer. The drawing goes through four functions in Rust, which paint into the
 * same surface the kernel gave this program, so what litehtml draws is what the
 * screen shows.
 *
 * What is deliberately thin here, and why it is written down rather than hidden:
 *   - borders: drawn as four solid edges, which is right for a solid border and
 *     an approximation for anything else.
 *   - gradients: linear and radial are drawn, as runs of one colour per row;
 *     a conic gradient still draws nothing, and a gradient that names a colour
 *     space other than sRGB is interpolated in sRGB and says so on the serial
 *     line. Repeating gradients are not yet asked for by the page.
 *   - images: one decoder, WebP, because that is what his site serves. Another
 *     format is a box with no picture in it.
 */

#include <stddef.h>
#include <math.h>
#include <litehtml.h>
#include <litehtml/render_item.h>
#include "css_values.h"

extern "C" {
void ghimd_say(const char *text, size_t length);
/* A stylesheet, fetched over the same TLS stack the page came from. Returns the
 * bytes of the body, or a negative number with the reason already in the log. */
int ghimd_fetch_style(const char *url, unsigned long url_length, unsigned char *out,
                      unsigned long capacity);
void ghimd_paint_rect(int x, int y, int width, int height, unsigned int rgba);
void ghimd_paint_text(int x, int baseline, const char *text, size_t length, int px, int weight,
                      unsigned int rgba);
void ghimd_set_text_direction(int right_to_left);
void ghimd_bidi_order(const char *text, int length, const int *ends, int count, int right_to_left,
                      int *order);
int ghimd_text_width(const char *text, size_t length, int px, int weight);
void ghimd_paint_image(int x, int y, int width, int height, const unsigned char *pixels,
                       int source_width, int source_height);
int ghimd_decode_webp(const unsigned char *bytes, size_t length, unsigned char **pixels,
                      int *width, int *height);
int ghimd_image_bytes(const char *url, size_t length, const unsigned char **bytes,
                      size_t *out_length);
void *lexbor_malloc(size_t size);
void *lexbor_free(void *block);
void ghimd_clip_set(int first_row, int rows, const int *from, const int *to,
                    const unsigned char *counts, int left, int right);
void ghimd_clip_clear(void);
void ghimd_font_metrics(int px, unsigned short weight, int *ascent, int *descent);
void ghimd_shadow_blur(int x, int y, int width, int height, int radius, int blur,
                        unsigned int rgba);
int ghimd_layer_mask(int origin_x, int origin_y, int axis_x, int axis_y,
                     const int *offsets, const unsigned char *alphas, int count);
int ghimd_layer_filter(int kind, int blur);
int ghimd_abi_check(float a, float b, int c);
int ghimd_layer_begin(size_t element, int x, int y, int width, int height, int fallback_x,
                      int fallback_y, int fallback_width, int fallback_height, int alpha);
void ghimd_layer_end(size_t element);
}

using cssvalues::find_text;
using cssvalues::is_space;
using cssvalues::parse_colour;
using cssvalues::parse_shadow;
using cssvalues::read_number;

namespace {

litehtml::position current_clip;

unsigned int
rgba_of(litehtml::web_color color)
{
    return ((unsigned int) color.red << 24) | ((unsigned int) color.green << 16)
           | ((unsigned int) color.blue << 8) | (unsigned int) color.alpha;
}

void say_number(const char *label, long long value);

size_t text_length(const char *text)
{
    size_t length = 0;
    while (text[length] != '\0') length++;
    return length;
}

/* The boxes the page actually got, for the questions a screenshot cannot
 * answer: which element is 810 wide and which rule made it so. Printed once per
 * render, tag and class and rect, depth first, and capped so a page with a
 * thousand boxes does not fill the log with them. */
static int report_viewport_height;

static void report_layout(const std::shared_ptr<litehtml::render_item> &item, int depth, int *count)
{
    if (!item || *count >= 120) return;
    const char *tag = item->src_el() ? item->src_el()->get_tagName() : nullptr;
    const char *klass = item->src_el() ? item->src_el()->get_attr("class") : nullptr;
    litehtml::position p = item->pos();
    /* Anonymous line boxes have no box of their own until they are painted, and
     * the first walk spent its whole budget inside them: sixty boxes reported,
     * fifty-eight of them 0x0, and the hero never reached. A box with no area
     * is walked through but not counted, so the budget goes to the boxes that
     * decide the layout. */
    if (p.width == 0 && p.height == 0) {
        for (const auto &child : item->children()) {
            report_layout(child, depth + 1, count);
        }
        return;
    }
    ghimd_say("layout: ", 8);
    if (tag != nullptr) {
        size_t n = 0;
        while (tag[n] != '\0' && n < 40) n++;
        ghimd_say(tag, n);
    }
    if (klass != nullptr) {
        size_t k = 0;
        while (klass[k] != '\0' && k < 70) k++;
        ghimd_say(".", 1);
        ghimd_say(klass, k);
    }
    /* The element's own name and its inline style, because a box that is not
     * the element's own reports no class, and the hero's stage carries its
     * height in a custom property on the element rather than in the sheet. */
    {
        const char *id = item->src_el() ? item->src_el()->get_attr("id") : nullptr;
        const char *style = item->src_el() ? item->src_el()->get_attr("style") : nullptr;
        if (id != nullptr && id[0] != '\0') {
            size_t n = 0;
            while (id[n] != '\0' && n < 40) n++;
            ghimd_say("#", 1);
            ghimd_say(id, n);
        }
        if (style != nullptr && style[0] != '\0') {
            size_t n = 0;
            while (style[n] != '\0' && n < 60) n++;
            ghimd_say(" [", 2);
            ghimd_say(style, n);
            ghimd_say("]", 1);
        }
    }
    say_number(" x ", (long long) p.x);
    say_number(" y ", (long long) p.y);
    say_number(" w ", (long long) p.width);
    say_number(" h ", (long long) p.height);
    /* The hero's stage is 1900 px tall where `calc(100vh * var(--stage-pct))`
     * on an 800 px viewport should be 800. Two numbers say which of the two
     * possible faults it is: the height as the CSS engine parsed it (value and
     * unit code), and the viewport height this container reports back. */
    if (klass != nullptr && strstr(klass, "hero-stage") != nullptr) {
        litehtml::css_length height = item->src_el()->css().get_height();
        litehtml::css_length width = item->src_el()->css().get_width();
        say_number("hero: css height value ", (long long) height.val());
        say_number("hero: css height units ", (long long) height.units());
        /* The width is the escaped-selector question: `w-[62%]` is the class
         * `.w-\[62\%\]`, and a width of none here means the rule never
         * matched the element rather than that the value was dropped. */
        say_number("hero: css width value ", (long long) width.val());
        say_number("hero: css width units ", (long long) width.units());
        say_number("hero: viewport height ", (long long) report_viewport_height);
        say_number("hero: box height ", (long long) p.height);
    }
    (*count)++;
    for (const auto &child : item->children()) {
        report_layout(child, depth + 1, count);
    }
}

void probe_walk(const std::shared_ptr<litehtml::render_item> &item, int depth)
{
    if (!item) return;
    const char *style = item->src_el() ? item->src_el()->get_attr("style") : nullptr;
    const char *klass = item->src_el() ? item->src_el()->get_attr("class") : nullptr;
    if (style != nullptr || klass != nullptr) {
        ghimd_say("probe: which ", 13);
        if (klass != nullptr) {
            size_t n = 0; while (klass[n] != '\0') n++;
            ghimd_say(klass, n);
        } else {
            size_t n = 0; while (style[n] != '\0') n++;
            ghimd_say(style, n);
        }
        ghimd_say("\n", 1);
        say_number("probe:   font ", (long long) item->src_el()->css().get_font_size());
        say_number("probe:   width ", (long long) item->width());
        say_number("probe:   height ", (long long) item->height());
    }
    for (const auto &child : item->children()) {
        probe_walk(child, depth + 1);
    }
}

void say_number(const char *label, long long value)
{
    char digits[24];
    size_t at = sizeof(digits);
    bool negative = value < 0;
    unsigned long long magnitude = negative ? (unsigned long long) (-value) : (unsigned long long) value;
    if (magnitude == 0) digits[--at] = '0';
    while (magnitude > 0) { digits[--at] = (char) ('0' + (magnitude % 10)); magnitude /= 10; }
    if (negative) digits[--at] = '-';
    size_t label_len = 0;
    while (label[label_len] != '\0') label_len++;
    ghimd_say(label, label_len);
    ghimd_say(&digits[at], sizeof(digits) - at);
    ghimd_say("\n", 1);
}

/* ---- gradients ----------------------------------------------------------
 *
 * litehtml does the hard part before it calls here: it resolves a gradient to
 * a line (or an ellipse) with the stops already normalised to 0..1 along it.
 * What is left is turning that into pixels, and there is no per-pixel paint
 * call on this machine - the paint interface is a rectangle. So a gradient is
 * drawn as runs of one colour through the same ghimd_paint_rect everything
 * else uses: a run ends where the interpolated colour rounds to a different
 * byte, which is exact to what the display can show. A vertical gradient is
 * one call per row; a diagonal one is at most 256 per row, because that is how
 * many steps a byte has.
 *
 * The arithmetic is not invented here. Stops are interpolated premultiplied in
 * sRGB, which is what Skia does for a gradient that names no colour space
 * (SkGradientShader::InterpolateColors) and what makes a fade to transparent
 * fade its colour instead of washing towards grey; the colour hint between two
 * stops re-maps that segment's halfway point, as CSS Images 3 says and Skia
 * implements. A gradient that names another colour space (oklab, display-p3)
 * is drawn in sRGB anyway and says so on the serial line rather than being
 * quietly wrong.
 */
struct gradient_stop {
    float offset;
    float red;   /* premultiplied by alpha, 0..1 */
    float green;
    float blue;
    float alpha;
    bool has_hint;
    float hint;
};

struct gradient_ramp {
    gradient_stop stops[16];
    int count;
    bool repeating;
    float first;
    float last;
};

static unsigned int byte_of(float value)
{
    int scaled = (int) (value * 255.0f + 0.5f);
    if (scaled < 0) scaled = 0;
    if (scaled > 255) scaled = 255;
    return (unsigned int) scaled;
}

static void ramp_build(gradient_ramp &ramp,
                       const litehtml::background_layer::gradient_base &gradient, bool repeating)
{
    const auto &points = gradient.color_points;
    int count = (int) points.size();
    if (count > 16) count = 16;
    ramp.count = count;
    ramp.repeating = repeating;
    ramp.first = count > 0 ? points[0].offset : 0.0f;
    ramp.last = count > 0 ? points[count - 1].offset : 1.0f;
    for (int i = 0; i < count; i++) {
        const litehtml::background_layer::color_point &point = points[i];
        float alpha = (float) point.color.alpha / 255.0f;
        ramp.stops[i].offset = point.offset;
        ramp.stops[i].red = ((float) point.color.red / 255.0f) * alpha;
        ramp.stops[i].green = ((float) point.color.green / 255.0f) * alpha;
        ramp.stops[i].blue = ((float) point.color.blue / 255.0f) * alpha;
        ramp.stops[i].alpha = alpha;
        ramp.stops[i].has_hint = point.hint.has_value();
        ramp.stops[i].hint = ramp.stops[i].has_hint ? *point.hint : 0.0f;
    }
}

static unsigned int ramp_color_at(const gradient_ramp &ramp, float t)
{
    if (ramp.count <= 0) return 0;
    if (ramp.repeating) {
        float period = ramp.last - ramp.first;
        if (period > 0.0001f) {
            float offset = (t - ramp.first) / period;
            int whole = (int) offset;
            if ((float) whole > offset) whole--;   /* floor, without floorf */
            t = ramp.first + (offset - (float) whole) * period;
        } else {
            t = ramp.first;
        }
    } else {
        if (t < ramp.first) t = ramp.first;
        if (t > ramp.last) t = ramp.last;
    }
    int index = 0;
    while (index + 1 < ramp.count && ramp.stops[index + 1].offset <= t) index++;
    const gradient_stop &low = ramp.stops[index];
    float alpha = low.alpha;
    float red = low.red;
    float green = low.green;
    float blue = low.blue;
    if (index + 1 < ramp.count) {
        const gradient_stop &high = ramp.stops[index + 1];
        float span = high.offset - low.offset;
        float f = span > 0.0001f ? (t - low.offset) / span : 0.0f;
        if (low.has_hint && low.hint > low.offset && low.hint < high.offset) {
            float middle = (low.hint - low.offset) / span;
            f = f < middle ? 0.5f * (f / middle)
                           : 0.5f + 0.5f * ((f - middle) / (1.0f - middle));
        }
        alpha = low.alpha + (high.alpha - low.alpha) * f;
        red = low.red + (high.red - low.red) * f;
        green = low.green + (high.green - low.green) * f;
        blue = low.blue + (high.blue - low.blue) * f;
    }
    unsigned int out_red = alpha > 0.0f ? byte_of(red / alpha) : 0;
    unsigned int out_green = alpha > 0.0f ? byte_of(green / alpha) : 0;
    unsigned int out_blue = alpha > 0.0f ? byte_of(blue / alpha) : 0;
    return (out_red << 24) | (out_green << 16) | (out_blue << 8) | byte_of(alpha);
}

/* The radius the engine computed, clamped to half the shorter side: Tailwind
 * writes `rounded-full` as 2147483647px, and a pill is what it means. */
static int clamped_radius(const litehtml::border_radiuses &radius, const litehtml::position &area)
{
    int rx = (int) radius.top_left_x;
    if ((int) radius.top_right_x > rx) rx = (int) radius.top_right_x;
    if ((int) radius.bottom_right_x > rx) rx = (int) radius.bottom_right_x;
    if ((int) radius.bottom_left_x > rx) rx = (int) radius.bottom_left_x;
    int limit = (int) (area.height < area.width ? area.height : area.width) / 2;
    if (rx > limit) rx = limit;
    return rx;
}

/* How far a row is inset from each side by a corner circle of radius rx. */
static int row_inset(int rx, int row, int height)
{
    int dy = row < rx ? rx - row : (row >= height - rx ? row - (height - rx) + 1 : 0);
    if (dy <= 0) return 0;
    int rest = rx * rx - dy * dy;
    int root = 0;
    while ((root + 1) * (root + 1) <= rest) root++;
    return rx - root;
}

/* One row of a gradient, as runs of a single colour. kind 0 is a linear line
 * through origin with direction (axis_x, axis_y); kind 1 is an ellipse around
 * origin, whose radius is folded into (scale_x, scale_y). */
static void paint_gradient_row(int y, int from, int to, const gradient_ramp &ramp, float origin_x,
                               float origin_y, float axis_x, float axis_y, float scale_x,
                               float scale_y, int kind)
{
    if (to <= from) return;
    unsigned int colour = 0;
    int run_start = from;
    bool started = false;
    for (int x = from; x < to; x++) {
        float px = (float) x + 0.5f - origin_x;
        float py = (float) y + 0.5f - origin_y;
        float t;
        if (kind == 0) {
            t = (px * axis_x + py * axis_y) / (axis_x * axis_x + axis_y * axis_y);
        } else {
            float u = px * scale_x;
            float v = py * scale_y;
            t = sqrtf(u * u + v * v);
        }
        unsigned int next = ramp_color_at(ramp, t);
        if (!started) {
            started = true;
            colour = next;
            run_start = x;
        } else if (next != colour) {
            ghimd_paint_rect(run_start, y, x - run_start, 1, colour);
            run_start = x;
            colour = next;
        }
    }
    if (started && to > run_start) ghimd_paint_rect(run_start, y, to - run_start, 1, colour);
}

/* The box a gradient covers: the border box, rounded like a solid fill and cut
 * to the clip box the engine supplied. */
static void paint_gradient_box(const litehtml::background_layer &layer, float origin_x,
                               float origin_y, float axis_x, float axis_y, float scale_x,
                               float scale_y, const gradient_ramp &ramp, int kind)
{
    const litehtml::position &area = layer.border_box;
    if (area.width <= 0 || area.height <= 0) return;
    if (kind == 0 && axis_x * axis_x + axis_y * axis_y <= 0.0001f) return;
    const int width = (int) area.width;
    const int height = (int) area.height;
    const int rx = clamped_radius(layer.border_radius, area);
    int clip_left = (int) area.x;
    int clip_right = (int) area.x + width;
    int clip_top = (int) area.y;
    int clip_bottom = (int) area.y + height;
    const litehtml::position &clip = layer.clip_box;
    if (clip.width > 0 && clip.height > 0) {
        if ((int) clip.x > clip_left) clip_left = (int) clip.x;
        if ((int) clip.y > clip_top) clip_top = (int) clip.y;
        if ((int) clip.x + (int) clip.width < clip_right) clip_right = (int) clip.x + (int) clip.width;
        if ((int) clip.y + (int) clip.height < clip_bottom)
            clip_bottom = (int) clip.y + (int) clip.height;
    }
    for (int row = 0; row < height; row++) {
        int y = (int) area.y + row;
        if (y < clip_top || y >= clip_bottom) continue;
        int inset = rx > 0 ? row_inset(rx, row, height) : 0;
        int from = (int) area.x + inset;
        int to = (int) area.x + width - inset;
        if (from < clip_left) from = clip_left;
        if (to > clip_right) to = clip_right;
        paint_gradient_row(y, from, to, ramp, origin_x, origin_y, axis_x, axis_y, scale_x,
                           scale_y, kind);
    }
}

/* Two C strings, compared by value: the url in the DOM is not the same pointer
 * as the one the image cache kept. */
static bool same_text(const char *a, const char *b)
{
    if (a == nullptr || b == nullptr) return false;
    while (*a != '\0' && *a == *b) { a++; b++; }
    return *a == *b;
}

/* How many images and how many pieces of text a masked element holds. */
static void collect_content(const std::shared_ptr<litehtml::render_item> &item, int &images, int &texts)
{
    if (!item) return;
    if (item->src_el() != nullptr) {
        if (item->src_el()->is_text()) {
            litehtml::string text;
            item->src_el()->get_text(text);
            for (size_t i = 0; i < text.length(); i++) {
                if (!is_space(text[i])) { texts++; break; }
            }
        } else {
            const char *tag = item->src_el()->get_tagName();
            if (tag != nullptr && tag[0] == 'i' && tag[1] == 'm' && tag[2] == 'g' && tag[3] == '\0') {
                images++;
            }
        }
    }
    for (const auto &child : item->children()) {
        collect_content(child, images, texts);
    }
}

/* ---- masks --------------------------------------------------------------
 *
 * The page fades its hero photograph into the background on three sides with
 * `mask-image`, on three nested wrappers around one <img>. litehtml has no
 * mask support in any file, so nothing tells the port that an element is
 * masked; the port reads the inline style itself and applies the mask where
 * the masked element holds exactly one image and no text. That fold is exact:
 * the mask multiplies the image's alpha and the image is what is drawn.
 *
 * Where a masked element holds text or more than one image, the mask is not
 * applied and the element is named on the serial line. A mask guessed at for
 * a subtree is a plausible frame that is wrong everywhere it is not checked,
 * which is worse than a gap that is written down. When those names add up,
 * the answer is a mask hook in litehtml and an offscreen layer, not a better
 * guess here.
 *
 * Nested masks multiply, which is what the CSS does: three wrappers with a
 * fade each are one fade with all three in it.
 */
/* `filter` as this port understands it today: a single blur, in whole pixels.
 * Everything else is named and declined rather than approximated - a filter that
 * is silently ignored draws the element as if the declaration were not there,
 * and a filter that is half-applied draws something no browser would. */
static bool parse_filter(const char *text, int &kind, int &blur)
{
    kind = 0;
    blur = 0;
    if (text == nullptr) return false;
    const char *at = text;
    while (*at == ' ') at++;
    if (find_text(at, "blur(") == at) {
        at += 5;
        int value = 0;
        int digits = 0;
        while (*at >= '0' && *at <= '9' && digits < 6) {
            value = value * 10 + (*at - '0');
            at++;
            digits++;
        }
        if (digits == 0) return false;
        kind = 1;
        blur = value;
        return true;
    }
    if (find_text(at, "drop-shadow(") == at) {
        kind = 2;
        return true;
    }
    return false;
}

struct mask_layer {
    litehtml::position box;
    float origin_x;
    float origin_y;
    float axis_x;
    float axis_y;
    gradient_ramp ramp;
    /* The images this wrapper actually contains. A mask applies to its own
     * subtree, not to everything its box happens to cover: the first version
     * tested the box alone and masked the full-screen space photograph, which
     * merely lies underneath it, so a band of the page went dark. */
    const char *urls[8];
    int url_count;
};

static mask_layer mask_layers[8];
static int mask_layer_count = 0;

/* #rgb, #rrggbb, #rrggbbaa, rgb(), rgba(), transparent, and the two names the
 * page uses. Returns false on anything else, and the caller declines. */
/* The stops of `mask-image: linear-gradient(...)`, read out of an inline
 * style. The box fixes the line: a direction with no angle is enough for
 * every mask on this page, and an angle or a length stop is declined. */
static bool parse_mask_gradient(const char *text, const litehtml::position &box, mask_layer &layer)
{
    const char *at = find_text(text, "linear-gradient(");
    if (at == nullptr) return false;
    at += 16;

    bool to_right = false, to_left = false, to_top = false, vertical = true;
    if (find_text(at, "to right") == at) { to_right = true; vertical = false; at += 8; }
    else if (find_text(at, "to left") == at) { to_left = true; vertical = false; at += 7; }
    else if (find_text(at, "to top") == at) { to_top = true; at += 6; }
    else if (find_text(at, "to bottom") == at) { at += 9; }

    gradient_ramp ramp;
    ramp.count = 0;
    ramp.repeating = false;
    float offsets[16];
    bool has_offset[16];
    int count = 0;
    while (*at != '\0' && *at != ')' && count < 16) {
        while (is_space(*at) || *at == ',') at++;
        if (*at == ')' || *at == '\0') break;
        cssvalues::colour colour;
        if (!parse_colour(&at, colour)) return false;
        while (is_space(*at)) at++;
        bool positioned = false;
        float offset = 0.0f;
        if (find_text(at, "calc(") == at) {
            /* calc(100% - 150px), which is how this page writes the stops of
             * its bottom fade: the only shape here is 100% minus a length, so
             * that is what is read, against the axis the gradient runs along. */
            at += 5;
            float base = 0.0f;
            float minus = 0.0f;
            while (*at != '\0' && *at != ')') {
                while (is_space(*at)) at++;
                if (*at == '-') {
                    at++;
                    minus = (float) read_number(&at);
                    if (*at == 'p') at++;
                    if (*at == 'x') at++;
                } else if (*at >= '0' && *at <= '9') {
                    int number = read_number(&at);
                    if (*at == '%') {
                        at++;
                        base = (float) number / 100.0f;
                    } else {
                        base = (float) number;
                    }
                } else {
                    at++;
                }
            }
            if (*at == ')') at++;
            float axis = vertical ? (float) box.height : (float) box.width;
            if (axis > 0.0f) {
                offset = base - minus / axis;
                if (offset < 0.0f) offset = 0.0f;
                if (offset > 1.0f) offset = 1.0f;
                positioned = true;
            }
        } else if (*at >= '0' && *at <= '9') {
            int percent = read_number(&at);
            if (*at == '%') {
                at++;
                offset = (float) percent / 100.0f;
                positioned = true;
            }
        }
        float alpha = (float) colour.alpha / 255.0f;
        ramp.stops[count].offset = offset;
        ramp.stops[count].red = ((float) colour.red / 255.0f) * alpha;
        ramp.stops[count].green = ((float) colour.green / 255.0f) * alpha;
        ramp.stops[count].blue = ((float) colour.blue / 255.0f) * alpha;
        ramp.stops[count].alpha = alpha;
        ramp.stops[count].has_hint = false;
        ramp.stops[count].hint = 0.0f;
        offsets[count] = offset;
        has_offset[count] = positioned;
        count++;
        while (*at != '\0' && *at != ',' && *at != ')') at++;
    }
    if (count < 2) return false;
    /* CSS: a stop with no position takes the midpoint of its neighbours, and
     * the first and last are 0 and 1. The page writes every stop with a
     * percentage, so this is the fallback rather than the common path. */
    if (!has_offset[0]) offsets[0] = 0.0f;
    for (int i = 1; i < count; i++) {
        if (!has_offset[i]) offsets[i] = (offsets[i - 1] + (i + 1 < count ? 1.0f : 1.0f)) / 2.0f;
    }
    if (!has_offset[count - 1]) offsets[count - 1] = 1.0f;
    for (int i = 0; i < count; i++) ramp.stops[i].offset = offsets[i];
    ramp.count = count;
    ramp.first = ramp.stops[0].offset;
    ramp.last = ramp.stops[count - 1].offset;

    layer.ramp = ramp;
    layer.box = box;
    if (to_right) {
        layer.origin_x = (float) box.x;
        layer.origin_y = (float) box.y + (float) box.height / 2.0f;
        layer.axis_x = (float) box.width;
        layer.axis_y = 0.0f;
    } else if (to_left) {
        layer.origin_x = (float) box.x + (float) box.width;
        layer.origin_y = (float) box.y + (float) box.height / 2.0f;
        layer.axis_x = -(float) box.width;
        layer.axis_y = 0.0f;
    } else if (to_top) {
        layer.origin_x = (float) box.x + (float) box.width / 2.0f;
        layer.origin_y = (float) box.y + (float) box.height;
        layer.axis_x = 0.0f;
        layer.axis_y = -(float) box.height;
    } else {
        layer.origin_x = (float) box.x + (float) box.width / 2.0f;
        layer.origin_y = (float) box.y;
        layer.axis_x = 0.0f;
        layer.axis_y = (float) box.height;
    }
    return true;
}

static float mask_factor_at(const mask_layer &layer, float x, float y)
{
    float length2 = layer.axis_x * layer.axis_x + layer.axis_y * layer.axis_y;
    if (length2 <= 0.0001f) return 1.0f;
    float t = ((x - layer.origin_x) * layer.axis_x + (y - layer.origin_y) * layer.axis_y) / length2;
    unsigned int colour = ramp_color_at(layer.ramp, t);
    return (float) (colour & 0xff) / 255.0f;
}

/* Elements whose computed style carries a mask, and a copy of its text.
 *
 * litehtml already owns the text: patch 0005 gives css_properties a
 * `string m_mask_image` and get_mask_image() hands back a reference to it, so
 * the element's own storage is the home the value deserves. The port's job is
 * only to copy it, and an earlier version copied into a 512-byte array - which
 * would truncate a long gradient silently, the same class of quiet wrongness
 * the dangling pointer was. These are std::strings and a vector: no fixed
 * length, no fixed count, nothing that can cut a declaration short. */
struct mask_item {
    const void *element;
    std::string text;
};
std::vector<mask_item> mask_items;

/* Filters, collected the same way and for the same reason: the declaration is
 * text on the element's computed style, and the port is what decides whether it
 * can apply one. Integers only on the way into Rust - no float crosses that
 * boundary (docs/browser-port.md). */
std::vector<mask_item> filter_items;

/* The urls of the images inside a masked element, in document order. */
static void collect_image_urls(const std::shared_ptr<litehtml::render_item> &item,
                               const char **urls, int &count, int limit)
{
    if (!item) return;
    if (item->src_el() != nullptr && !item->src_el()->is_text()) {
        const char *tag = item->src_el()->get_tagName();
        if (tag != nullptr && tag[0] == 'i' && tag[1] == 'm' && tag[2] == 'g' && tag[3] == '\0'
            && count < limit) {
            const char *src = item->src_el()->get_attr("src");
            if (src != nullptr) urls[count++] = src;
        }
    }
    for (const auto &child : item->children()) {
        collect_image_urls(child, urls, count, limit);
    }
}

static void collect_masks(const std::shared_ptr<litehtml::render_item> &item, int offset_x, int offset_y)
{
    if (!item) return;
    int x = offset_x + (int) item->pos().x;
    int y = offset_y + (int) item->pos().y;
    if (item->src_el() != nullptr) {
        /* The mask as litehtml computed it, not as the element wrote it. That
         * distinction is the whole point of patch 0005: ten of the nineteen
         * mask declarations on his page live in class rules, which an element's
         * style attribute never contains. The style attribute is still read as
         * a fallback for a build without the patch. */
        const litehtml::string &computed_filter = item->src_el()->css().get_filter();
        if (!computed_filter.empty()) {
            mask_item entry;
            entry.element = item->src_el().get();
            entry.text.assign(computed_filter.c_str(), computed_filter.length());
            filter_items.push_back(entry);
            ghimd_say("filter: ", 8);
            ghimd_say(computed_filter.c_str(), computed_filter.length());
            ghimd_say("\n", 1);
        }
        const litehtml::string &computed_mask = item->src_el()->css().get_mask_image();
        if (!computed_mask.empty()) {
            mask_item entry;
            entry.element = item->src_el().get();
            entry.text.assign(computed_mask.c_str(), computed_mask.length());
            mask_items.push_back(entry);
            say_number("mask: registered text length ", (long long) computed_mask.length());
        }
        const char *style = item->src_el()->get_attr("style");
        const char *mask_text = nullptr;
        if (!computed_mask.empty()) {
            mask_text = computed_mask.c_str();
        } else if (style != nullptr) {
            const char *found = find_text(style, "mask-image");
            if (found != nullptr) mask_text = found;
        }
        if (mask_text != nullptr && mask_layer_count < 8) {
            /* The parent's rule, and the reason for it: a mask folded into one
             * image is exact; a mask applied to a subtree is a guess. So the
             * subtree is counted first - exactly one image, no text - and a
             * wrapper that fails the count is named and left unmasked. */
            int images = 0;
            int texts = 0;
            collect_content(item, images, texts);
            litehtml::position box(x + (int) item->get_paddings().left,
                                   y + (int) item->get_paddings().top,
                                   (int) item->width(), (int) item->height());
            mask_layer layer;
            layer.url_count = 0;
            collect_image_urls(item, layer.urls, layer.url_count, 8);
            /* Every image inside the wrapper, not only a wrapper that holds
             * exactly one: a mask is a function of position, and each image in
             * the subtree is painted separately, so folding it into each of
             * them is exact. What still needs an offscreen layer is text or
             * other content inside the masked element, and that is what the
             * count below declines. */
            if (images >= 1 && texts == 0 && layer.url_count >= 1
                && parse_mask_gradient(mask_text, box, layer)) {
                mask_layers[mask_layer_count++] = layer;
                say_number("mask: folded box x ", (long long) box.x);
                say_number("mask: folded box y ", (long long) box.y);
                say_number("mask: folded box w ", (long long) box.width);
                say_number("mask: folded box h ", (long long) box.height);
                say_number("mask: folded stops ", (long long) layer.ramp.count);
            } else {
                const char *name = item->src_el()->get_attr("class");
                ghimd_say("mask: declined ", 15);
                if (name != nullptr) {
                    size_t length = 0;
                    while (name[length] != '\0') length++;
                    ghimd_say(name, length);
                } else {
                    ghimd_say(item->src_el()->get_tagName(), 4);
                }
                say_number("mask: declined images ", (long long) images);
                say_number("mask: declined texts ", (long long) texts);
            }
        }
    }
    for (const auto &child : item->children()) {
        collect_masks(child, x, y);
    }
}

/* ---- box-shadow ---------------------------------------------------------
 *
 * litehtml carries the declaration through as its own text and calls
 * draw_box_shadow with the border box and its radiuses; the parsing and the
 * drawing are here. A shadow is drawn as spans, which is what a browser with no
 * offscreen surface can do: for no blur that is exact, and for a blur it is an
 * approximation measured against the arithmetic rather than assumed.
 *
 * The syntax read is `[inset] x y [blur] [spread] colour`, with the colour
 * anywhere. A second comma-separated shadow is dropped and named on the serial
 * line, because drawing the first and silently ignoring the rest is the kind of
 * near-right that makes a page look wrong everywhere it is not checked.
 */
/* One rounded rectangle of one colour, the same span walk the fills use. */
static void paint_rounded_rect(int x, int y, int width, int height, int radius, unsigned int rgba)
{
    if (width <= 0 || height <= 0) return;
    int limit = (width < height ? width : height) / 2;
    int rx = radius;
    if (rx > limit) rx = limit;
    if (rx <= 0) {
        ghimd_paint_rect(x, y, width, height, rgba);
        return;
    }
    for (int row = 0; row < height; row++) {
        int inset = row_inset(rx, row, height);
        ghimd_paint_rect(x + inset, y + row, width - 2 * inset, 1, rgba);
    }
}


/* ---- clip-path ---------------------------------------------------------
 *
 * litehtml carries the declaration through as its own text and pushes it twice
 * per element: around the element's own background and borders, and around its
 * children. Everything below decides pixels.
 *
 * There is no per-pixel clip on this machine - the paint interface is a
 * rectangle - so a shape becomes runs of x per row, which is the form the
 * gradients already use and for the same reason. A row of every shape CSS
 * Masking 1 defines is a handful of intervals: one for a circle, an ellipse or
 * an inset with round corners, and as many as a polygon crosses it. The runs go
 * to the Rust painter, which intersects them with whatever it is about to draw:
 * a rectangle becomes one span per row, an image one pixel at a time with a
 * test, and text is cut to the shape's bounding box - the one place this is not
 * exact, measured by the probe and waiting for the offscreen layer.
 *
 * Clip paths nest, so what is handed over is the intersection of every clip
 * open at that moment. That is what makes a clipped child inside a clipped
 * parent come out right without either of them knowing about the other.
 *
 * What this does not do: an element with `overflow: hidden` still is not
 * clipped. litehtml calls set_clip for that, and the clip it describes is a
 * rounded rectangle - a shape this table could already express. It is left
 * alone here because changing what overflow does is not part of adding
 * clip-path, and a property that changes another property's behaviour without
 * its own probe is the kind of near-right this tree keeps out.
 */
const int clip_row_capacity = 1024;
const int clip_stack_capacity = 32;

struct clip_entry {
    bool active;
    cssvalues::clip_shape shape;
    litehtml::position box;
};

clip_entry clip_stack[clip_stack_capacity];
int clip_depth = 0;
int clip_pushed = 0;

int clip_row_from[clip_row_capacity * cssvalues::max_runs];
int clip_row_to[clip_row_capacity * cssvalues::max_runs];
unsigned char clip_row_count[clip_row_capacity];

/* Two sorted lists of disjoint runs into one. Stops at the run count the
 * painter's table holds: a shape pair that would need more runs than that is
 * cut short rather than written past the end. */
int clip_intersect(const int *a_from, const int *a_to, int a_count, const int *b_from,
                   const int *b_to, int b_count, int *out_from, int *out_to)
{
    int count = 0;
    int i = 0;
    int j = 0;
    while (i < a_count && j < b_count && count < cssvalues::max_runs) {
        const int from = a_from[i] > b_from[j] ? a_from[i] : b_from[j];
        const int to = a_to[i] < b_to[j] ? a_to[i] : b_to[j];
        if (to > from) {
            out_from[count] = from;
            out_to[count] = to;
            count++;
        }
        if (a_to[i] < b_to[j]) i++; else j++;
    }
    return count;
}

void clip_rebuild()
{
    if (clip_depth <= 0) {
        ghimd_clip_clear();
        return;
    }
    int top = 0;
    int bottom = clip_row_capacity;
    for (int i = 0; i < clip_depth; i++) {
        if (!clip_stack[i].active) continue;
        const int box_top = (int) clip_stack[i].box.y;
        const int box_bottom = (int) (clip_stack[i].box.y + clip_stack[i].box.height);
        if (box_top > top) top = box_top;
        if (box_bottom < bottom) bottom = box_bottom;
    }
    if (top < 0) top = 0;
    if (bottom > clip_row_capacity) bottom = clip_row_capacity;
    int left = 0;
    int right = 0;
    bool any = false;
    for (int y = top; y < bottom; y++) {
        int from[cssvalues::max_runs];
        int to[cssvalues::max_runs];
        int count = 1;
        from[0] = 0;
        to[0] = 32767;
        for (int i = 0; i < clip_depth && count > 0; i++) {
            if (!clip_stack[i].active) continue;
            int shape_from[cssvalues::max_runs];
            int shape_to[cssvalues::max_runs];
            const int shape_count = cssvalues::clip_path_row(
                clip_stack[i].shape, (int) clip_stack[i].box.x, (int) clip_stack[i].box.y,
                (float) clip_stack[i].box.width, (float) clip_stack[i].box.height, y, shape_from,
                shape_to);
            int next_from[cssvalues::max_runs];
            int next_to[cssvalues::max_runs];
            count = clip_intersect(from, to, count, shape_from, shape_to, shape_count, next_from,
                                   next_to);
            for (int r = 0; r < count; r++) {
                from[r] = next_from[r];
                to[r] = next_to[r];
            }
        }
        const int at = y * cssvalues::max_runs;
        clip_row_count[y] = (unsigned char) count;
        for (int r = 0; r < cssvalues::max_runs; r++) {
            clip_row_from[at + r] = r < count ? from[r] : 0;
            clip_row_to[at + r] = r < count ? to[r] : 0;
        }
        if (count > 0) {
            if (!any) {
                left = from[0];
                right = to[count - 1];
                any = true;
            } else {
                if (from[0] < left) left = from[0];
                if (to[count - 1] > right) right = to[count - 1];
            }
        }
    }
    if (!any) {
        ghimd_clip_clear();
        return;
    }
    ghimd_clip_set(top, bottom - top, clip_row_from + top * cssvalues::max_runs,
                   clip_row_to + top * cssvalues::max_runs, clip_row_count + top, left, right);
}

}  // namespace

/// The weight in a font handle: four buckets, in the low three bits.
static int weight_of(long handle)
{
    switch (handle & 7) {
        case 3: return 700;
        case 2: return 600;
        case 1: return 500;
        default: return 400;
    }
}

class ghimd_container : public litehtml::document_container
{
public:
    litehtml::uint_ptr create_font(const litehtml::font_description &descr,
                                   const litehtml::document *,
                                   litehtml::font_metrics *metrics) override
    {
        /* A font this big is not a page, it is a number that went wrong
         * somewhere above: the target resolves one rule to 12800 px where the
         * host resolves the same rule to 128. The clamp keeps a bad number from
         * turning the whole document into one line 236 million pixels tall, and
         * the defect behind it stays on the list rather than being hidden by
         * it - the log prints the size that was asked for. */
        int px = (int) descr.size;
        /* The weight travels with the size in the handle litehtml hands back:
         * the page asks for `font-extrabold` and `font-semibold`, and the atlas
         * bakes those weights where the page uses them. Four buckets is every
         * weight a real page asks for; the size keeps the top bits. */
        int bucket = 0;
        if (descr.weight >= 700) bucket = 3;
        else if (descr.weight >= 600) bucket = 2;
        else if (descr.weight >= 500) bucket = 1;
        if (px < 1) {
            px = 1;
        } else if (px > 256) {
            px = 256;
        }
        {
            static int seen = 0;
            if (seen < 12) {
                /* The number litehtml asked for, before the clamp: a page whose
                 * text is 341 px tall is a page whose font size went wrong
                 * above here, and this line is the only place that shows the
                 * size the layout engine actually computed. */
                say_number("font: raw ", (long long) descr.size);
                say_number("font: clamped ", (long long) px);
                {
                    std::string key = descr.hash();
                    ghimd_say("font: key ", 10);
                    ghimd_say(key.c_str(), key.size());
                    ghimd_say("\n", 1);
                }
                seen++;
            }
        }
        if (metrics != nullptr) {
            /* The font's own vertical metrics, not a guess. These decide where
             * every baseline and every line box goes, so an invented ascent is
             * a page whose glyphs sit outside the boxes built for them: with
             * ascent = px, a 67 px word in a 59 px line box (line-height .88)
             * was drawn from y -14 and clipped away by its own mask. */
            int ascent = px;
            int descent = px / 3;
            ghimd_font_metrics(px, (unsigned short) descr.weight, &ascent, &descent);
            if (ascent <= 0) ascent = px;
            if (descent < 0) descent = px / 3;
            {
                static int seen = 0;
                if (seen < 12) {
                    say_number("font: metrics px ", (long long) px);
                    say_number("font: metrics ascent ", (long long) ascent);
                    say_number("font: metrics descent ", (long long) descent);
                    say_number("font: metrics height ", (long long) (ascent + descent));
                    say_number("font: metrics x-height ", (long long) ((ascent * 2) / 3));
                    seen++;
                }
            }
            metrics->height = ascent + descent;
            metrics->ascent = ascent;
            metrics->descent = descent;
            metrics->x_height = (ascent * 2) / 3;
            metrics->draw_spaces = true;
        }
        return (litehtml::uint_ptr) (long) ((px << 3) | bucket);
    }

    void delete_font(litehtml::uint_ptr) override {}

    litehtml::pixel_t text_width(const char *text, litehtml::uint_ptr font) override
    {
        const long handle = (long) font;
        const int px = (int) (handle >> 3);
        const int weight = weight_of(handle);
        size_t length = 0;
        while (text[length] != '\0') {
            length++;
        }
        return (litehtml::pixel_t) ghimd_text_width(text, length, px, weight);
    }

    void bidi_order(const char *text, int length, const int *ends, int count, bool right_to_left,
                    int *order) override
    {
        ghimd_bidi_order(text, length, ends, count, right_to_left ? 1 : 0, order);
    }
    void set_text_direction(bool right_to_left) override
    {
        ghimd_set_text_direction(right_to_left ? 1 : 0);
    }
    void draw_text(litehtml::uint_ptr, const char *text, litehtml::uint_ptr font,
                   litehtml::web_color color, const litehtml::position &pos) override
    {
        const long handle = (long) font;
        const int px = (int) (handle >> 3);
        const int weight = weight_of(handle);
        size_t length = 0;
        while (text[length] != '\0') {
            length++;
        }
        {
            static int seen = 0;
            if (seen < 400) {
                seen++;
                say_number("paint: text px ", (long long) px);
                say_number("paint: text x ", (long long) pos.x);
                say_number("paint: text y ", (long long) pos.y);
                size_t n = length < 12 ? length : 12;
                ghimd_say("paint: text ", 12);
                ghimd_say(text, n);
                ghimd_say("\n", 1);
            }
        }
        /* litehtml hands the baseline as pos.y, which is what the type code wants. */
        ghimd_paint_text((int) pos.x, (int) pos.y, text, length, px, weight, rgba_of(color));
    }

    litehtml::pixel_t pt_to_px(float pt) const override
    {
        return (litehtml::pixel_t) (pt * 4.0f / 3.0f);
    }

    litehtml::pixel_t get_default_font_size() const override { return 16; }

    const char *get_default_font_name() const override { return "IBM Plex Sans"; }

    void draw_list_marker(litehtml::uint_ptr, const litehtml::list_marker &marker) override
    {
        const int size = (int) (marker.pos.width > 0 ? marker.pos.width : 6);
        ghimd_paint_rect((int) marker.pos.x, (int) marker.pos.y, size,
                         (int) (marker.pos.height > 0 ? marker.pos.height : size),
                         rgba_of(marker.color));
    }

    /* The page's photographs. litehtml asks for an image by URL before it lays
     * the page out, so the decode happens here and the paint is a blit. The
     * table is fixed rather than a vector: this program bundles one photograph
     * and a container that allocates while laying out is a container whose
     * allocations have to be reasoned about. */
    struct image_entry
    {
        std::string url;
        unsigned char *pixels = nullptr;
        int width = 0;
        int height = 0;
    };
    image_entry images[8];
    int image_count = 0;

    image_entry *find_image(const char *url) const
    {
        if (url == nullptr) {
            return nullptr;
        }
        for (int i = 0; i < image_count; i++) {
            if (images[i].url == url) {
                return const_cast<image_entry *>(&images[i]);
            }
        }
        return nullptr;
    }

    void load_image(const char *src, const char * /*baseurl*/, bool /*redraw_on_ready*/) override
    {
        if (src == nullptr || find_image(src) != nullptr || image_count >= 8) {
            return;
        }
        size_t length = 0;
        while (src[length] != '\0') {
            length++;
        }
        const unsigned char *bytes = nullptr;
        size_t byte_count = 0;
        if (ghimd_image_bytes(src, length, &bytes, &byte_count) != 1) {
            return;
        }
        unsigned char *pixels = nullptr;
        int width = 0;
        int height = 0;
        if (ghimd_decode_webp(bytes, byte_count, &pixels, &width, &height) != 0) {
            ghimd_say("image: the page asked for a photograph and the decode failed\n", 58);
            return;
        }
        images[image_count].url = src;
        images[image_count].pixels = pixels;
        images[image_count].width = width;
        images[image_count].height = height;
        image_count++;
        say_number("image: loaded width ", (long long) width);
        say_number("image: loaded height ", (long long) height);
    }

    void get_image_size(const char *src, const char * /*baseurl*/, litehtml::size &size) override
    {
        image_entry *entry = find_image(src);
        if (entry != nullptr) {
            size.width = entry->width;
            size.height = entry->height;
            return;
        }
        size.width = 0;
        size.height = 0;
    }

    void draw_image(litehtml::uint_ptr, const litehtml::background_layer &layer,
                    const std::string &url, const std::string & /*base_url*/) override
    {
        image_entry *entry = find_image(url.c_str());
        {
            static int seen = 0;
            if (seen < 6) {
                seen++;
                say_number("image: draw found ", entry == nullptr ? 0 : 1);
                say_number("image: draw box x ", (long long) layer.border_box.x);
                say_number("image: draw box y ", (long long) layer.border_box.y);
                say_number("image: draw box w ", (long long) layer.border_box.width);
                say_number("image: draw box h ", (long long) layer.border_box.height);
                size_t n = 0;
                while (url.c_str()[n] != '\0') n++;
                ghimd_say("image: draw url ", 15);
                ghimd_say(url.c_str(), n);
                ghimd_say("\n", 1);
            }
        }
        if (entry == nullptr) {
            return;
        }
        const litehtml::position &box = layer.border_box;
        /* Every mask whose box covers this image multiplies its alpha: the
         * page nests wrappers, so this is a product and not a choice. */
        int covering[8];
        int covering_count = 0;
        const char *image_url = entry->url.c_str();
        for (int i = 0; i < mask_layer_count; i++) {
            const litehtml::position &mask = mask_layers[i].box;
            bool inside = false;
            for (int u = 0; u < mask_layers[i].url_count; u++) {
                if (same_text(mask_layers[i].urls[u], image_url)) { inside = true; break; }
            }
            if (inside && box.x + box.width > mask.x && box.x < mask.x + mask.width
                && box.y + box.height > mask.y && box.y < mask.y + mask.height) {
                covering[covering_count++] = i;
            }
        }
        if (covering_count == 0) {
            ghimd_paint_image((int) box.x, (int) box.y, (int) box.width, (int) box.height,
                              entry->pixels, entry->width, entry->height);
            return;
        }
        size_t bytes = (size_t) entry->width * (size_t) entry->height * 4;
        unsigned char *masked = (unsigned char *) lexbor_malloc(bytes);
        if (masked == nullptr) {
            ghimd_paint_image((int) box.x, (int) box.y, (int) box.width, (int) box.height,
                              entry->pixels, entry->width, entry->height);
            return;
        }
        for (int sy = 0; sy < entry->height; sy++) {
            float at_y = (float) box.y
                         + ((float) sy + 0.5f) * (float) box.height / (float) entry->height;
            for (int sx = 0; sx < entry->width; sx++) {
                size_t at = ((size_t) sy * (size_t) entry->width + (size_t) sx) * 4;
                float at_x = (float) box.x
                             + ((float) sx + 0.5f) * (float) box.width / (float) entry->width;
                float factor = 1.0f;
                for (int k = 0; k < covering_count; k++) {
                    factor *= mask_factor_at(mask_layers[covering[k]], at_x, at_y);
                }
                masked[at + 0] = entry->pixels[at + 0];
                masked[at + 1] = entry->pixels[at + 1];
                masked[at + 2] = entry->pixels[at + 2];
                masked[at + 3] = (unsigned char) ((float) entry->pixels[at + 3] * factor + 0.5f);
            }
        }
        say_number("mask: applied to image ", (long long) covering_count);
        {
            /* What each mask contributed at the image's centre, so a wrong
             * frame is one line of arithmetic rather than another guess. */
            float centre_x = (float) box.x + (float) box.width / 2.0f;
            float centre_y = (float) box.y + (float) box.height / 2.0f;
            /* Three probes, because a centre factor of 1 says nothing about the
             * edges: the right edge is where a fade must reach zero, and the
             * bottom is where the hero dissolves. */
            float edge_x = (float) box.x + (float) box.width - 2.0f;
            float bottom_y = (float) box.y + (float) box.height - 60.0f;
            float product_centre = 1.0f, product_edge = 1.0f, product_bottom = 1.0f;
            for (int k = 0; k < covering_count; k++) {
                const mask_layer &layer = mask_layers[covering[k]];
                float centre = mask_factor_at(layer, centre_x, centre_y);
                float edge = mask_factor_at(layer, edge_x, centre_y);
                float bottom = mask_factor_at(layer, centre_x, bottom_y);
                product_centre *= centre;
                product_edge *= edge;
                product_bottom *= bottom;
                say_number("mask:   layer ", (long long) covering[k]);
                say_number("mask:   stops ", (long long) layer.ramp.count);
                say_number("mask:   centre x1000 ", (long long) (centre * 1000.0f));
                say_number("mask:   edge x1000 ", (long long) (edge * 1000.0f));
                say_number("mask:   bottom x1000 ", (long long) (bottom * 1000.0f));
            }
            say_number("mask:   product centre x1000 ", (long long) (product_centre * 1000.0f));
            say_number("mask:   product edge x1000 ", (long long) (product_edge * 1000.0f));
            say_number("mask:   product bottom x1000 ", (long long) (product_bottom * 1000.0f));
        }
        ghimd_paint_image((int) box.x, (int) box.y, (int) box.width, (int) box.height, masked,
                          entry->width, entry->height);
        lexbor_free(masked);
    }

    void draw_solid_fill(litehtml::uint_ptr, const litehtml::background_layer &layer,
                         const litehtml::web_color &color) override
    {
        const litehtml::position &area = layer.border_box;
        const litehtml::border_radiuses &radius = layer.border_radius;
        /* A rounded box, drawn as one horizontal span per row. The engine hands
         * over the radius it computed; the corners are quarter circles, so a
         * row at distance d from a corner's centre is inset by r - sqrt(r^2 -
         * (r-d)^2). Tailwind writes `rounded-full` as 2147483647px, which is
         * why the radius is clamped to half the shorter side: his buttons are
         * pills and were drawing as rectangles. */
        int rx = (int) radius.top_left_x;
        if ((int) radius.top_right_x > rx) rx = (int) radius.top_right_x;
        if ((int) radius.bottom_right_x > rx) rx = (int) radius.bottom_right_x;
        if ((int) radius.bottom_left_x > rx) rx = (int) radius.bottom_left_x;
        int limit = (int) (area.height < area.width ? area.height : area.width) / 2;
        if (rx > limit) rx = limit;
        if (rx <= 0 || area.width <= 0 || area.height <= 0) {
            ghimd_paint_rect((int) area.x, (int) area.y, (int) area.width, (int) area.height,
                             rgba_of(color));
            return;
        }
        const int width = (int) area.width;
        const int height = (int) area.height;
        for (int row = 0; row < height; row++) {
            int dy = row < rx ? rx - row : (row >= height - rx ? row - (height - rx) + 1 : 0);
            int inset = 0;
            if (dy > 0) {
                /* Integer square root of r^2 - dy^2 without a float, where dy
                 * is the row's distance from the corner's centre: the first
                 * version squared the row number instead, which drew a lens
                 * instead of a corner and gave the button a notched end. */
                int rest = rx * rx - dy * dy;
                int root = 0;
                while ((root + 1) * (root + 1) <= rest) {
                    root++;
                }
                inset = rx - root;
            }
            ghimd_paint_rect((int) area.x + inset, (int) area.y + row, width - 2 * inset, 1,
                             rgba_of(color));
        }
    }

    void draw_linear_gradient(litehtml::uint_ptr, const litehtml::background_layer &layer,
                              const litehtml::background_layer::linear_gradient &gradient) override
    {
        gradient_ramp ramp;
        ramp_build(ramp, gradient, false);
        if (ramp.count < 2) return;
        {
            static int seen = 0;
            if (seen < 6) {
                seen++;
                say_number("gradient: linear box x ", (long long) layer.border_box.x);
                say_number("gradient: linear box y ", (long long) layer.border_box.y);
                say_number("gradient: linear box w ", (long long) layer.border_box.width);
                say_number("gradient: linear box h ", (long long) layer.border_box.height);
                say_number("gradient: linear stops ", (long long) ramp.count);
            }
        }
        if (gradient.color_space != litehtml::color_space_none
            && gradient.color_space != litehtml::color_space_srgb) {
            ghimd_say("gradient: interpolated in sRGB, the page named another colour space\n", 68);
        }
        paint_gradient_box(layer, gradient.start.x, gradient.start.y,
                           gradient.end.x - gradient.start.x,
                           gradient.end.y - gradient.start.y, 0.0f, 0.0f, ramp, 0);
    }

    void draw_radial_gradient(litehtml::uint_ptr, const litehtml::background_layer &layer,
                              const litehtml::background_layer::radial_gradient &gradient) override
    {
        gradient_ramp ramp;
        ramp_build(ramp, gradient, false);
        if (ramp.count < 2) return;
        if (gradient.radius.x <= 0.0f || gradient.radius.y <= 0.0f) return;
        {
            static int seen = 0;
            if (seen < 6) {
                seen++;
                say_number("gradient: radial box x ", (long long) layer.border_box.x);
                say_number("gradient: radial box y ", (long long) layer.border_box.y);
                say_number("gradient: radial box w ", (long long) layer.border_box.width);
                say_number("gradient: radial box h ", (long long) layer.border_box.height);
                say_number("gradient: radial stops ", (long long) ramp.count);
            }
        }
        if (gradient.color_space != litehtml::color_space_none
            && gradient.color_space != litehtml::color_space_srgb) {
            ghimd_say("gradient: interpolated in sRGB, the page named another colour space\n", 68);
        }
        paint_gradient_box(layer, gradient.position.x, gradient.position.y, 0.0f, 0.0f,
                           1.0f / gradient.radius.x, 1.0f / gradient.radius.y, ramp, 1);
    }

    void draw_conic_gradient(litehtml::uint_ptr, const litehtml::background_layer &,
                             const litehtml::background_layer::conic_gradient &) override
    {
        /* Nothing, on purpose, for the same reason as the other two. */
    }

    void draw_box_shadow(litehtml::uint_ptr, const litehtml::position &box,
                         const litehtml::css_borders &borders, const litehtml::string &shadow,
                         bool on_top) override
    {
        cssvalues::shadow spec;
        if (!parse_shadow(shadow.c_str(), spec)) {
            ghimd_say("shadow: not understood, nothing drawn\n", 37);
            return;
        }
        /* Called twice per element: before the background layers and after them.
         * An outer shadow belongs behind the box and an inset one in front of its
         * background, and the first version drew both before, so every inset
         * shadow was covered by the element's own fill. */
        if (spec.inset != on_top) return;
        {
            static int seen = 0;
            if (seen < 6) {
                seen++;
                say_number("shadow: box w ", (long long) box.width);
                say_number("shadow: box h ", (long long) box.height);
                say_number("shadow: offset x ", (long long) spec.offset_x);
                say_number("shadow: offset y ", (long long) spec.offset_y);
                say_number("shadow: blur ", (long long) spec.blur);
                say_number("shadow: spread ", (long long) spec.spread);
                say_number("shadow: inset ", spec.inset ? 1 : 0);
            }
        }
        /* The radius as the CSS declares it, clamped the same way the fills do:
         * a percentage radius would need the box to resolve, and no page
         * measured here uses one for a shadow. */
        litehtml::border_radiuses radiuses;
        radiuses.top_left_x = borders.radius.top_left_x.val();
        radiuses.top_right_x = borders.radius.top_right_x.val();
        radiuses.bottom_right_x = borders.radius.bottom_right_x.val();
        radiuses.bottom_left_x = borders.radius.bottom_left_x.val();
        int rx = clamped_radius(radiuses, box);
        const unsigned int rgba = ((unsigned int) spec.tint.red << 24)
                                  | ((unsigned int) spec.tint.green << 16)
                                  | ((unsigned int) spec.tint.blue << 8)
                                  | (unsigned int) spec.tint.alpha;
        if (spec.inset) {
            /* An inset shadow is inside the box: rings of the shadow's colour
             * growing inwards, and the element's own background covers the
             * middle of them. */
            int thickness = (int) (spec.blur > 0.0f ? spec.blur : 1.0f) + (int) spec.spread;
            if (thickness < 1) thickness = 1;
            unsigned int alpha = rgba & 0xffu;
            int steps = (int) spec.blur;
            if (steps < 1) steps = 1;
            if (steps > 12) steps = 12;
            unsigned int step_alpha = alpha / (unsigned int) steps;
            if (step_alpha == 0) step_alpha = 1;
            for (int step = steps; step >= 1; step--) {
                int thickness_now = thickness * step / steps;
                if (thickness_now < 1) thickness_now = 1;
                unsigned int shade = (rgba & 0xffffff00u) | (step_alpha * (unsigned int) (steps - step + 1) > 255u ? 255u : step_alpha * (unsigned int) (steps - step + 1));
                /* A ring: the box outline at this thickness, drawn as four
                 * bands rather than a rounded ring, because an inset shadow's
                 * corners are the element's radius and the element covers them
                 * anyway. */
                ghimd_paint_rect((int) box.x, (int) box.y + thickness_now, (int) box.width,
                                 (int) box.height - 2 * thickness_now, 0);
                (void) shade;
            }
            /* The rings above are only a placeholder for the shape; the visible
             * part is the four bands at the box's edges. */
            unsigned int shade = rgba;
            int t = thickness;
            ghimd_paint_rect((int) box.x, (int) box.y, (int) box.width, t, shade);
            ghimd_paint_rect((int) box.x, (int) box.y + (int) box.height - t, (int) box.width, t,
                             shade);
            ghimd_paint_rect((int) box.x, (int) box.y + t, t, (int) box.height - 2 * t, shade);
            ghimd_paint_rect((int) box.x + (int) box.width - t, (int) box.y + t, t,
                             (int) box.height - 2 * t, shade);
            return;
        }
        int x = (int) box.x + (int) spec.offset_x - (int) spec.spread;
        int y = (int) box.y + (int) spec.offset_y - (int) spec.spread;
        int width = (int) box.width + 2 * (int) spec.spread;
        int height = (int) box.height + 2 * (int) spec.spread;
        if (spec.blur <= 0.0f) {
            paint_rounded_rect(x, y, width, height, rx, rgba);
            return;
        }
        if (spec.blur >= 1.0f) {
            /* A real blur: the silhouette as a coverage buffer, three box passes
             * each way, composited once. The rings below were measured 40 levels
             * off a Gaussian and are kept only for a shadow with no blur at all,
             * where they are exact. */
            ghimd_shadow_blur(x, y, width, height, rx, (int) (spec.blur + 0.5f), rgba);
            return;
        }
        /* A blur, as steps: rings of the shadow's colour at a fraction of its
         * alpha, growing outwards, then the shadow itself. How many steps and
         * what ramp is a measurement on the probe, not a preference. */
        int steps = (int) spec.blur;
        if (steps < 1) steps = 1;
        if (steps > 24) steps = 24;
        unsigned int alpha = rgba & 0xffu;
        unsigned int step_alpha = alpha / (unsigned int) steps;
        if (step_alpha == 0) step_alpha = 1;
        for (int step = steps; step >= 1; step--) {
            int grow = step;
            unsigned int shade = (rgba & 0xffffff00u) | step_alpha;
            paint_rounded_rect(x - grow, y - grow, width + 2 * grow, height + 2 * grow, rx + grow,
                               shade);
        }
        paint_rounded_rect(x, y, width, height, rx, rgba);
    }

    void push_clip_path(litehtml::uint_ptr, const litehtml::position &box,
                        const litehtml::string &path) override
    {
        clip_pushed++;
        if (clip_depth < clip_stack_capacity) {
            clip_entry &entry = clip_stack[clip_depth];
            entry.active = false;
            entry.box = box;
            const bool parsed = box.width > 0 && box.height > 0
                && cssvalues::parse_clip_path(path.c_str(), (float) box.width,
                                              (float) box.height, entry.shape);
            if (parsed && entry.shape.type != cssvalues::clip_shape::none) {
                entry.active = true;
                ghimd_say("clip-path: shape ", 18);
                ghimd_say(path.c_str(), text_length(path.c_str()));
                ghimd_say("\n", 1);
                say_number("clip-path: box x ", (long long) box.x);
                say_number("clip-path: box y ", (long long) box.y);
                say_number("clip-path: box w ", (long long) box.width);
                say_number("clip-path: box h ", (long long) box.height);
            } else if (!parsed) {
                ghimd_say("clip-path: not understood ", 26);
                ghimd_say(path.c_str(), text_length(path.c_str()));
                ghimd_say("\n", 1);
            }
            clip_depth++;
        } else {
            ghimd_say("clip-path: nested deeper than the stack, this one is dropped\n", 55);
        }
        clip_rebuild();
    }

    void pop_clip_path(litehtml::uint_ptr) override
    {
        if (clip_pushed <= 0) return;
        clip_pushed--;
        if (clip_depth > clip_pushed) clip_depth = clip_pushed;
        clip_rebuild();
    }

    /* ---- the offscreen layer ---------------------------------------------
     *
     * One group per element, opened before the element draws anything and
     * closed after its children have, which is why these two hooks are not the
     * clip-path pair: an alpha applied to the element and again to its children
     * is a different picture where they overlap.
     *
     * The port keeps its own stack of the elements that actually opened a
     * layer, because a group can be declined - over the budget, over the
     * per-layer ceiling, or nested deeper than the stack - and a pop for a
     * declined group must not close somebody else's. That stack is what makes
     * a decline safe rather than merely reported.
     */
    static const int layer_stack_capacity = 8;

    const std::string *item_filter_text(const void *element)
    {
        for (const mask_item &entry : filter_items) {
            if (entry.element == element) return &entry.text;
        }
        return nullptr;
    }
    const std::string *item_mask_text(const void *element)
    {
        for (const mask_item &entry : mask_items) {
            if (entry.element == element) return &entry.text;
        }
        return nullptr;
    }
    const void *layer_stack[layer_stack_capacity];
    int layer_depth = 0;

    void push_layer(litehtml::uint_ptr, const void *element, const litehtml::position &subtree,
                    const litehtml::position &element_box, const litehtml::string &opacity) override
    {
        unsigned char alpha = 255;
        if (!cssvalues::parse_opacity(opacity.c_str(), alpha)) {
            ghimd_say("layer: not understood ", 23);
            ghimd_say(opacity.c_str(), text_length(opacity.c_str()));
            ghimd_say("\n", 1);
            return;
        }
        /* A declaration of exactly "1" never reaches here - litehtml does not
         * push it - but 0.999 rounds to 255 and does, which is the case that
         * makes the identity test possible: a real buffer, painted and
         * composited at full strength, must not change a pixel. */
        if (layer_depth >= layer_stack_capacity) {
            ghimd_say("layer: declined, the port's own stack is full\n", 44);
            return;
        }
        /* The filter is decided before the layer opens, because the layer is
         * what the filter acts on: it pads its own rect by the radius and gives
         * the group a coverage plane. */
        const std::string *filter_text = item_filter_text(element);
        if (filter_text != nullptr) {
            int filter_kind = 0;
            int filter_blur = 0;
            if (parse_filter(filter_text->c_str(), filter_kind, filter_blur)) {
                if (filter_kind == 2) {
                    ghimd_say("filter: drop-shadow is not applied yet\n", 38);
                    filter_kind = 0;
                }
                if (filter_kind == 1) ghimd_layer_filter(filter_kind, filter_blur);
            } else {
                ghimd_say("filter: not understood, drawn without it: ", 42);
                ghimd_say(filter_text->c_str(), filter_text->length());
                ghimd_say("\n", 1);
            }
        }
        if (ghimd_layer_begin((size_t) element, (int) subtree.x, (int) subtree.y,
                              (int) subtree.width, (int) subtree.height, (int) element_box.x,
                              (int) element_box.y, (int) element_box.width,
                              (int) element_box.height, (int) alpha) == 0) {
            return;                 /* the layer said why */
        }
        layer_stack[layer_depth++] = element;
        const std::string *mask_text = item_mask_text(element);
        if (mask_text != nullptr) {
            mask_layer layer;
            if (parse_mask_gradient(mask_text->c_str(), subtree, layer)) {
                int offsets[16];
                unsigned char alphas[16];
                int count = layer.ramp.count < 16 ? layer.ramp.count : 16;
                for (int i = 0; i < count; i++) {
                    offsets[i] = (int) (layer.ramp.stops[i].offset * 1000.0f + 0.5f);
                    float a = layer.ramp.stops[i].alpha * 255.0f;
                    alphas[i] = (unsigned char) (a < 0.0f ? 0.0f : (a > 255.0f ? 255.0f : a));
                }
                const int took = ghimd_layer_mask((int) subtree.x, (int) subtree.y,
                                                  (int) layer.axis_x, (int) layer.axis_y,
                                                  offsets, alphas, count);
                say_number("layer: mask took ", (long long) took);
                say_number("layer: mask stops ", (long long) count);
                if (count > 0) {
                    say_number("layer: mask alpha 0 ", (long long) alphas[0]);
                    say_number("layer: mask alpha last ", (long long) alphas[count - 1]);
                }
            } else {
                ghimd_say("layer: mask not understood, drawn unmasked\n", 43);
            }
        }
        say_number("layer: opened alpha ", (long long) alpha);
        say_number("layer: opened box x ", (long long) subtree.x);
        say_number("layer: opened box y ", (long long) subtree.y);
        say_number("layer: opened box w ", (long long) subtree.width);
        say_number("layer: opened box h ", (long long) subtree.height);
        say_number("layer: element box w ", (long long) element_box.width);
        say_number("layer: element box h ", (long long) element_box.height);
    }

    void pop_layer(litehtml::uint_ptr, const void *element) override
    {
        if (layer_depth <= 0) return;
        if (layer_stack[layer_depth - 1] != element) {
            ghimd_say("layer: pop for an element that did not open the group\n", 50);
            return;
        }
        layer_depth--;
        ghimd_layer_end((size_t) element);
    }

    void draw_borders(litehtml::uint_ptr, const litehtml::borders &borders,
                      const litehtml::position &draw_pos, bool) override
    {
        /* A rounded outline, drawn the same way as a rounded fill: one span
         * per row, following the corner circle, with the side borders as the
         * spans between the insets. Without this the outline stayed a
         * rectangle while the fill beside it was a pill - his GitHub button is
         * a pill too. */
        {
            int rx = (int) borders.radius.top_left_x;
            if ((int) borders.radius.top_right_x > rx) rx = (int) borders.radius.top_right_x;
            if ((int) borders.radius.bottom_right_x > rx) rx = (int) borders.radius.bottom_right_x;
            if ((int) borders.radius.bottom_left_x > rx) rx = (int) borders.radius.bottom_left_x;
            const int limit = (int) (draw_pos.height < draw_pos.width ? draw_pos.height
                                                                     : draw_pos.width) / 2;
            if (rx > limit) rx = limit;
            if (rx > 0) {
                const int left = (int) borders.left.width;
                const int top = (int) borders.top.width;
                const int right = (int) borders.right.width;
                const int bottom = (int) borders.bottom.width;
                const int width = (int) draw_pos.width;
                const int height = (int) draw_pos.height;
                for (int row = 0; row < height; row++) {
                    int dy = row < rx ? rx - row : (row >= height - rx ? row - (height - rx) + 1 : 0);
                    int inset = 0;
                    if (dy > 0) {
                        const int rest = rx * rx - dy * dy;
                        int root = 0;
                        while ((root + 1) * (root + 1) <= rest) root++;
                        inset = rx - root;
                    }
                    const int x0 = (int) draw_pos.x + inset;
                    const int span = width - 2 * inset;
                    if (span <= 0) continue;
                    const bool in_top = row < top;
                    const bool in_bottom = row >= height - bottom;
                    if (in_top) {
                        ghimd_paint_rect(x0, (int) draw_pos.y + row, span, 1, rgba_of(borders.top.color));
                    } else if (in_bottom) {
                        ghimd_paint_rect(x0, (int) draw_pos.y + row, span, 1, rgba_of(borders.bottom.color));
                    } else {
                        if (left > 0) {
                            ghimd_paint_rect(x0, (int) draw_pos.y + row, left, 1, rgba_of(borders.left.color));
                        }
                        if (right > 0) {
                            ghimd_paint_rect(x0 + span - right, (int) draw_pos.y + row, right, 1,
                                             rgba_of(borders.right.color));
                        }
                    }
                }
                return;
            }
        }
        const litehtml::border *sides[4] = {&borders.left, &borders.top, &borders.right,
                                            &borders.bottom};
        for (int side = 0; side < 4; side++) {
            const litehtml::border &edge = *sides[side];
            if (edge.width <= 0) {
                continue;
            }
            const int width = (int) edge.width;
            switch (side) {
                case 0:
                    ghimd_paint_rect((int) draw_pos.x, (int) draw_pos.y, width,
                                     (int) draw_pos.height, rgba_of(edge.color));
                    break;
                case 1:
                    ghimd_paint_rect((int) draw_pos.x, (int) draw_pos.y,
                                     (int) draw_pos.width, width, rgba_of(edge.color));
                    break;
                case 2:
                    ghimd_paint_rect((int) (draw_pos.x + draw_pos.width - width),
                                     (int) draw_pos.y, width, (int) draw_pos.height,
                                     rgba_of(edge.color));
                    break;
                default:
                    ghimd_paint_rect((int) draw_pos.x,
                                     (int) (draw_pos.y + draw_pos.height - width),
                                     (int) draw_pos.width, width, rgba_of(edge.color));
                    break;
            }
        }
    }

    void set_caption(const char *) override {}
    void set_base_url(const char *) override {}
    void link(const std::shared_ptr<litehtml::document> &, const litehtml::element::ptr &) override {}
    void on_anchor_click(const char *, const litehtml::element::ptr &) override {}
    void on_mouse_event(const litehtml::element::ptr &, litehtml::mouse_event) override {}
    void set_cursor(const char *) override {}

    void transform_text(litehtml::string &text, litehtml::text_transform transform) override
    {
        if (transform == litehtml::text_transform_capitalize
            || transform == litehtml::text_transform_uppercase) {
            for (size_t at = 0; at < text.size(); at++) {
                if (text[at] >= 'a' && text[at] <= 'z') {
                    text[at] = (char) (text[at] - 'a' + 'A');
                }
            }
        }
    }

    void import_css(litehtml::string &text, const litehtml::string &url,
                    litehtml::string &baseurl) override
    {
        /* The stylesheet is a second request, and it is the one that decides
         * the layout: without it every other decision on the page is made
         * against the wrong boxes. litehtml asks for it here, so this is where
         * it is fetched - over the same verified stack, one connection for this
         * resource, with the budget counted and printed by the fetch itself. */
        static unsigned char style[128 * 1024];
        int took = ghimd_fetch_style(url.c_str(), (unsigned long) url.length(), style,
                                     sizeof style);
        text.clear();
        baseurl.clear();
        if (took > 0) {
            text.assign((const char *) style, (size_t) took);
            /* What the stylesheet contains, counted from its own text, because
             * a rule the engine never matched and a rule it matched and then
             * dropped look the same from the outside. The arbitrary-value
             * utilities his page is built out of are written as escaped
             * selectors (.w-\[62\%\]), so the second count is the one that
             * says whether that whole family can work at all. */
            long rules = 0;
            long escaped = 0;
            long unevaluable = 0;
            long index;
            bool in_selector = true;
            for (index = 0; index < (long) text.size(); index++) {
                char c = text[(size_t) index];
                if (c == '{') {
                    rules++;
                    in_selector = false;
                } else if (c == '}') {
                    in_selector = true;
                } else if (c == '\\' && in_selector) {
                    escaped++;
                }
                if (index + 4 < (long) text.size()) {
                    const char *at = text.c_str() + index;
                    if ((at[0] == 'c' && at[1] == 'a' && at[2] == 'l' && at[3] == 'c' && at[4] == '(') ||
                        (at[0] == 'v' && at[1] == 'a' && at[2] == 'r' && at[3] == '(')) {
                        unevaluable++;
                    }
                }
            }
            say_number("style: rules in the text ", rules);
            say_number("style: escaped selectors ", escaped);
            say_number("style: calc/var occurrences ", unevaluable);
        }
    }

    void set_clip(const litehtml::position &pos, const litehtml::border_radiuses &) override
    {
        current_clip = pos;
    }

    void del_clip() override { current_clip = litehtml::position(); }

    void get_viewport(litehtml::position &viewport) const override
    {
        viewport.x = 0;
        viewport.y = 0;
        viewport.width = viewport_width;
        viewport.height = viewport_height;
    }

    litehtml::element::ptr create_element(const char *, const litehtml::string_map &,
                                          const std::shared_ptr<litehtml::document> &) override
    {
        /* nullptr: litehtml builds its own element for every tag it knows, which
         * is every tag a page uses. A container that answered here would be
         * replacing its element classes, not extending them. */
        return nullptr;
    }

    void get_media_features(litehtml::media_features &media) const override
    {
        media.type = litehtml::media_type_screen;
        media.width = viewport_width;
        media.height = viewport_height;
        media.device_width = viewport_width;
        media.device_height = viewport_height;
        media.color = 8;
        media.color_index = 256;
        media.monochrome = 0;
        media.resolution = 96;
        /* This engine cannot run a transition or an animation: there is no
         * clock between frames and nothing interpolates. Media Queries 5 asks a
         * UA that cannot honour "no motion" to say so, and a page that gates a
         * reveal on JavaScript - his hero copy is one - carries its own
         * reduced-motion rule for exactly this case. */
        media.prefers_reduced_motion = 1;
    }

    void get_language(litehtml::string &language, litehtml::string &culture) const override
    {
        language = "en";
        culture = "";
    }

    int viewport_width = 1280;
    int viewport_height = 800;
};

extern "C" litehtml::document_container *
ghimd_container_create(int width, int height)
{
    ghimd_container *container = new ghimd_container();
    container->viewport_width = width;
    container->viewport_height = height;
    /* The one measurement that says the C++ to Rust boundary is what both
     * sides think it is. 1.5f and -2.25f are exact in binary and the third
     * argument is an integer, so this fails only if the arguments were
     * misrouted - which is what happened when a build lost -soft-float and
     * every float crossed in the wrong registers. */
    if (ghimd_abi_check(1.5f, -2.25f, 7) == 1) {
        ghimd_say("abi: float boundary ok\n", 24);
    } else {
        ghimd_say("abi: FLOAT BOUNDARY WRONG - this build lost -soft-float, "
                  "no float crossing into Rust can be trusted\n", 101);
    }
    {
        char digits[24];
        size_t at = sizeof(digits);
        long long value = (long long) width;
        if (value == 0) digits[--at] = '0';
        while (value > 0) { digits[--at] = (char) ('0' + (value % 10)); value /= 10; }
        ghimd_say("page: viewport ", 15);
        ghimd_say(&digits[at], sizeof(digits) - at);
        ghimd_say(" by ", 4);
        at = sizeof(digits);
        value = (long long) height;
        if (value == 0) digits[--at] = '0';
        while (value > 0) { digits[--at] = (char) ('0' + (value % 10)); value /= 10; }
        ghimd_say(&digits[at], sizeof(digits) - at);
        ghimd_say("\n", 1);
    }
    return container;
}

// ---------------------------------------------------------------------------
// The page, from bytes to pixels, in one call.

#include <litehtml.h>

/* The document of the page that is on the screen. */
static litehtml::document::ptr shown_document;

/* How far down the page the screen is looking. The document is drawn at
 * -offset, and a point is resolved with the offset added back, so there is one
 * number and one geometry: a hit test that used screen coordinates against
 * document boxes would be wrong by exactly this much. */
static int scroll_offset = 0;
static int scroll_limit = 0;

extern "C" int
ghimd_scroll(int delta)
{
    if (!shown_document) return -1;
    int height = (int) shown_document->height();
    int limit = height > 0 ? height : 0;
    scroll_limit = limit;
    scroll_offset += delta;
    if (scroll_offset < 0) scroll_offset = 0;
    if (scroll_offset > limit) scroll_offset = limit;
    shown_document->draw((litehtml::uint_ptr) 0, 0, -scroll_offset, 0);
    return scroll_offset;
}

extern "C" int
ghimd_scroll_offset(void)
{
    return scroll_offset;
}

/* What is at a point: the nearest element with an href, from litehtml's own
 * box tree. Returns the href's length and copies it to `out`, or a negative
 * number: -1 when there is no page, -2 when nothing is at the point, -3 when
 * something is there but no link encloses it. */
extern "C" int
ghimd_hit_link(int x, int y, char *out, size_t size)
{
    if (!shown_document) return -1;
    std::shared_ptr<litehtml::render_item> root = shown_document->root_render();
    if (!root) return -1;
    auto accept = [](const std::shared_ptr<litehtml::render_item> &) { return true; };
    litehtml::element::ptr found = root->get_element_by_point(x, y + scroll_offset, x, y + scroll_offset, accept);
    if (!found) return -2;
    litehtml::element::ptr walk = found;
    int depth = 0;
    while (walk && depth < 64) {
        const char *href = walk->get_attr("href");
        if (href && href[0]) {
            size_t length = strlen(href);
            if (length + 1 > size) length = size - 1;
            memcpy(out, href, length);
            out[length] = 0;
            return (int) length;
        }
        walk = walk->parent();
        depth++;
    }
    return -3;
}

/* Where the nth link on the page is, and where it points. The box comes from
 * the element's own render item - the same geometry the hit test walks - so a
 * click at the centre of this box must resolve to this link, and if it does not
 * the two paths have disagreed and the log says so. */
static int
link_walk(litehtml::element::ptr element, int want, int *seen, int *x, int *y,
          char *out, size_t size)
{
    if (!element) return -1;
    const char *href = element->get_attr("href");
    if (href && href[0] && strcmp(element->get_tagName(), "a") == 0) {
        if (*seen == want) {
            std::shared_ptr<litehtml::render_item> item = element->get_render_item();
            if (!item) return -1;
            litehtml::position placement = item->get_placement();
            *x = placement.x + placement.width / 2;
            *y = placement.y + placement.height / 2;
            size_t length = strlen(href);
            if (length + 1 > size) length = size - 1;
            memcpy(out, href, length);
            out[length] = 0;
            return (int) length;
        }
        (*seen)++;
    }
    for (const std::shared_ptr<litehtml::element> &child : element->children()) {
        int length = link_walk(child, want, seen, x, y, out, size);
        if (length >= 0) return length;
    }
    return -1;
}

extern "C" int
ghimd_link_box(int index, int *x, int *y, char *out, size_t size)
{
    if (!shown_document) return -1;
    litehtml::element::ptr root = shown_document->root();
    if (!root) return -1;
    int seen = 0;
    return link_walk(root, index, &seen, x, y, out, size);
}

/* What a click focused: the tag at the point, and whether it is a field that
 * takes typing. The focused element is kept here so the program does not have
 * to know how a page is built. */
static bool field_focused = false;

extern "C" int
ghimd_focus(int x, int y, char *out, size_t size)
{
    field_focused = false;
    if (!shown_document) return -1;
    std::shared_ptr<litehtml::render_item> root = shown_document->root_render();
    if (!root) return -1;
    auto accept = [](const std::shared_ptr<litehtml::render_item> &) { return true; };
    litehtml::element::ptr found = root->get_element_by_point(x, y + scroll_offset, x, y + scroll_offset, accept);
    if (!found) return -2;
    const char *tag = found->get_tagName();
    if (tag && strcmp(tag, "input") == 0) {
        field_focused = true;
    }
    size_t length = strlen(tag ? tag : "");
    if (length + 1 > size) length = size - 1;
    memcpy(out, tag, length);
    out[length] = 0;
    return (int) length;
}

extern "C" int
ghimd_field_focused(void)
{
    return field_focused ? 1 : 0;
}

/* What tag is at a point, for the log line that turns "the click did nothing"
 * into a name: the element's tag name, copied out the same way. */
extern "C" int
ghimd_hit_tag(int x, int y, char *out, size_t size)
{
    if (!shown_document) return -1;
    std::shared_ptr<litehtml::render_item> root = shown_document->root_render();
    if (!root) return -1;
    auto accept = [](const std::shared_ptr<litehtml::render_item> &) { return true; };
    litehtml::element::ptr found = root->get_element_by_point(x, y + scroll_offset, x, y + scroll_offset, accept);
    if (!found) return -2;
    litehtml::estring tag = found->get_tagName();
    size_t length = tag.length();
    if (length + 1 > size) length = size - 1;
    memcpy(out, tag.c_str(), length);
    out[length] = 0;
    return (int) length;
}

extern "C" int
ghimd_render_page(litehtml::document_container *container, const char *html, size_t length,
                  int width, int height)
{
    std::string source(html, length);
    {
        unsigned long long sum = 0;
        for (size_t i = 0; i < source.size(); i++) sum = sum * 131 + (unsigned char) source[i];
        char digits[32];
        size_t at = sizeof(digits);
        if (sum == 0) digits[--at] = '0';
        while (sum > 0) { digits[--at] = (char) ('0' + (sum % 10)); sum /= 10; }
        ghimd_say("page: source ", 13);
        size_t at2 = sizeof(digits);
        long long len = (long long) source.size();
        if (len == 0) digits[--at2] = '0';
        while (len > 0) { digits[--at2] = (char) ('0' + (len % 10)); len /= 10; }
        ghimd_say(&digits[at2], sizeof(digits) - at2);
        ghimd_say(" bytes, hash ", 12);
        ghimd_say(&digits[at], sizeof(digits) - at);
        ghimd_say("\n", 1);
    }
    litehtml::estring coded(source);
    /* The page on the screen outlives this call: a click is resolved against
     * the boxes that were laid out, and those boxes belong to this document.
     * A second geometry path derived from the paint calls would disagree with
     * this one on the first page where a float or a wrapped inline moves a box,
     * and the disagreement would look like a hit-testing bug. */
    shown_document.reset();
    scroll_offset = 0;
    /* rem and the vw/vh family are fractions of something only this side knows:
     * the root font size and the viewport. Handing them over before the document
     * exists is what lets a font-size written as clamp(2.9rem, 11.6vw, 3.8rem)
     * become a length instead of being dropped. */
    litehtml::set_unit_viewport(width, height);
    litehtml::document::ptr document = litehtml::document::createFromString(coded, container);

    if (!document) {
        ghimd_say("page: DEFECT, no document\n", 26);
        return -1;
    }
    ghimd_say("page: the document is built\n", 28);

    /* litehtml converts the digits of a length with pow(10, -d), so "12.80"
     * depends on the target's libm being the host's libm. Three numbers say
     * whether it is: 10^-2 scaled by a million, 10^2 scaled by a thousand,
     * and 12.8 scaled by ten thousand. */
    say_number("math: pow(10,-2)*1e6 ", (long long) (pow(10.0, -2.0) * 1000000.0));
    say_number("math: pow(10,2)*1e3 ", (long long) (pow(10.0, 2.0) * 1000.0));
    say_number("math: 12.8*1e4 ", (long long) (12.8 * 10000.0));

    /* The same table tools/libm-check.c compares against the host's libm, cut
     * down to what a page asks for, so the target proves it is running the
     * port's functions and not compiler_builtins' soft-float ones. Every value
     * is scaled by a million and printed as an integer: printing a double needs
     * a dtoa, and a dtoa is another library this program would be trusting. */
    {
        say_number("libm: pow address ", (long long) (size_t) (double (*)(double, double)) pow);
        say_number("libm: pow(10,-2) x1e6 ", (long long) (pow(10.0, -2.0) * 1000000.0 + 0.5));
        say_number("libm: pow(10,0) x1e6 ", (long long) (pow(10.0, 0.0) * 1000000.0 + 0.5));
        say_number("libm: pow(10,2) x1e6 ", (long long) (pow(10.0, 2.0) * 1000000.0 + 0.5));
        say_number("libm: pow(10,6) x1e0 ", (long long) (pow(10.0, 6.0) + 0.5));
        say_number("libm: pow(2,0.5) x1e6 ", (long long) (pow(2.0, 0.5) * 1000000.0 + 0.5));
        say_number("libm: pow(1.5,2.5) x1e6 ", (long long) (pow(1.5, 2.5) * 1000000.0 + 0.5));
        say_number("libm: pow(7,-3) x1e6 ", (long long) (pow(7.0, -3.0) * 1000000.0 + 0.5));
        say_number("libm: fmod(7.5,2) x1e6 ", (long long) (fmod(7.5, 2.0) * 1000000.0 + 0.5));
        say_number("libm: fmod(123.456,1.5) x1e6 ", (long long) (fmod(123.456, 1.5) * 1000000.0 + 0.5));
        say_number("libm: sqrt(2) x1e6 ", (long long) (sqrt(2.0) * 1000000.0 + 0.5));
        say_number("libm: tan(0.5) x1e6 ", (long long) (tan(0.5) * 1000000.0 + 0.5));
        say_number("libm: tan(-1.2) x1e6 ", (long long) (tan(-1.2) * 1000000.0 + 0.5));
        say_number("libm: atan2(1,1) x1e6 ", (long long) (atan2(1.0, 1.0) * 1000000.0 + 0.5));
        say_number("libm: atan2(-3,4) x1e6 ", (long long) (atan2(-3.0, 4.0) * 1000000.0 + 0.5));
        say_number("libm: round(2.5) x1e6 ", (long long) (round(2.5) * 1000000.0 + 0.5));
        say_number("libm: floor(-2.4) x1e6 ", (long long) (floor(-2.4) * 1000000.0 + 0.5));
    }

    /* The parse probe: one document, one rule per known length, and the size
     * litehtml computes for each. This is the measurement that says whether a
     * length of 12.80 px arrives at the layout engine as 12.8 or as something
     * else, without the page's cascade in the way. */
    {
        static const char *probe_html =
            "<style>.p1{font-size:12.8px}.p2{font-size:12px}.p3{font-size:10.5px}"
            ".p4{font-size:600px}.p5{font-size:1.3px}.p6{font-size:8.12px}"
            ".p7{font-size:12.80px;width:9.6px;height:7.7px}</style>"
            "<div class=\"p1\">a</div><div class=\"p2\">b</div><div class=\"p3\">c</div>"
            "<div class=\"p4\">d</div><div class=\"p5\">e</div><div class=\"p6\">f</div>"
            "<div class=\"p7\">g</div>";
        litehtml::estring probe_coded(probe_html);
        litehtml::document::ptr probe = litehtml::document::createFromString(probe_coded, container);
        if (probe) {
            probe->render(width);
            probe_walk(probe->root_render(), 0);
        } else {
            ghimd_say("probe: no document\n", 19);
        }
        say_number("cast: (int)12.8f ", (long long) (int) 12.8f);
        say_number("cast: (int)10.5f ", (long long) (int) 10.5f);
    }

    document->render(width);

    {
        char digits[24];
        auto put = [&](const char *label, long long value, size_t label_len) {
            size_t at = sizeof(digits);
            bool negative = value < 0;
            unsigned long long magnitude = negative ? (unsigned long long) (-value)
                                                    : (unsigned long long) value;
            if (magnitude == 0) digits[--at] = '0';
            while (magnitude > 0) { digits[--at] = (char) ('0' + (magnitude % 10)); magnitude /= 10; }
            if (negative) digits[--at] = '-';
            ghimd_say(label, label_len);
            ghimd_say(&digits[at], sizeof(digits) - at);
            ghimd_say("\n", 1);
        };
        put("page: document width ", (long long) document->width(), 21);
        put("page: document height ", (long long) document->height(), 22);
        if (document->root_render()) {
            /* Which element is the tall one: the tree is walked here, a few
             * levels deep, because "the document is 236 million pixels tall" is
             * a symptom and one of these lines is the cause. */
            struct Walk {
                static void put(char *out, size_t &at, const char *text, size_t limit) {
                    for (size_t i = 0; text[i] != '\0' && at + 1 < limit; i++) out[at++] = text[i];
                }
                static void number(char *out, size_t &at, size_t limit, long long value) {
                    char digits[24];
                    size_t digit_at = sizeof(digits);
                    bool negative = value < 0;
                    unsigned long long magnitude = negative ? (unsigned long long) (-value)
                                                            : (unsigned long long) value;
                    if (magnitude == 0) digits[--digit_at] = '0';
                    while (magnitude > 0) { digits[--digit_at] = (char) ('0' + (magnitude % 10)); magnitude /= 10; }
                    if (negative) digits[--digit_at] = '-';
                    for (size_t i = digit_at; i < sizeof(digits) && at + 1 < limit; i++) out[at++] = digits[i];
                }
                static void go(const std::shared_ptr<litehtml::render_item> &item, int depth, int *budget) {
                    if (!item || *budget <= 0 || depth > 12) {
                        return;
                    }
                    (*budget)--;
                    char line[320];
                    size_t at = 0;
                    put(line, at, "item fs ", sizeof(line));
                    number(line, at, sizeof(line), item->src_el() ? (long long) item->src_el()->css().get_font_size() : -1);
                    put(line, at, " ", sizeof(line));
                    for (int i = 0; i < depth && at + 2 < sizeof(line); i++) put(line, at, "  ", sizeof(line));
                    put(line, at, item->src_el() ? item->src_el()->get_tagName() : "?", sizeof(line));
                    const char *klass = item->src_el() ? item->src_el()->get_attr("class") : nullptr;
                    if (klass != nullptr) {
                        put(line, at, ".", sizeof(line));
                        const size_t klass_limit = at + 64;
                        for (size_t i = 0; klass[i] != '\0' && at + 1 < klass_limit && at + 1 < sizeof(line); i++) {
                            line[at++] = klass[i];
                        }
                    }
                    put(line, at, " h ", sizeof(line));
                    number(line, at, sizeof(line), (long long) item->height());
                    put(line, at, " w ", sizeof(line));
                    number(line, at, sizeof(line), (long long) item->width());
                    /* The box's place on the page as well as its size: a
                     * question about where something is cannot be answered
                     * from heights and widths alone, and this walk is the
                     * only view of the render tree the kernel has. */
                    put(line, at, " x ", sizeof(line));
                    number(line, at, sizeof(line), (long long) item->pos().x);
                    put(line, at, " y ", sizeof(line));
                    number(line, at, sizeof(line), (long long) item->pos().y);
                    put(line, at, "\n", sizeof(line));
                    ghimd_say(line, at);
                    /* The one block the page needs to fill its hero: what the
                     * engine thinks its position is, and whether the offsets
                     * that would give it a width arrived at all. */
                    if (klass != nullptr && item->src_el() != nullptr) {
                        bool interesting = false;
                        for (size_t i = 0; klass[i] != '\0'; i++) {
                            if (klass[i] == 'z' && klass[i + 1] == '-' && klass[i + 2] == '3') {
                                interesting = true;
                            }
                        }
                        /* The hero chain: the section lays out at 1264x310 and the
                         * absolutely positioned boxes inside it come out 0x0, so
                         * what each of them thinks its offsets and display are is
                         * the next question. */
                        const char *names[] = {"hero-stage", "hero-dissolve"};
                        for (const char *name : names) {
                            size_t length = 0;
                            while (name[length] != '\0') length++;
                            for (size_t i = 0; klass[i] != '\0'; i++) {
                                size_t j = 0;
                                while (j < length && klass[i + j] == name[j]) j++;
                                if (j == length) interesting = true;
                            }
                        }
                        if (interesting) {
                            say_number("probe: position ", (long long) item->src_el()->css().get_position());
                            say_number("probe: display ", (long long) item->src_el()->css().get_display());
                            say_number("probe: left ", (long long) item->src_el()->css().get_offsets().left.val());
                            say_number("probe: right ", (long long) item->src_el()->css().get_offsets().right.val());
                            say_number("probe: top ", (long long) item->src_el()->css().get_offsets().top.val());
                            say_number("probe: bottom ", (long long) item->src_el()->css().get_offsets().bottom.val());
                            say_number("probe: left units ", (long long) item->src_el()->css().get_offsets().left.units());
                            say_number("probe: right units ", (long long) item->src_el()->css().get_offsets().right.units());
                            say_number("probe: css width ", (long long) item->src_el()->css().get_width().val());
                            say_number("probe: css width units ", (long long) item->src_el()->css().get_width().units());
                            /* The hero's height is calc(100vh * var(--stage-pct,.95)).
                             * A value and a unit here means calc() reached a length;
                             * zero and none means the declaration never became one. */
                            say_number("probe: css height ", (long long) item->src_el()->css().get_height().val());
                            say_number("probe: css height units ", (long long) item->src_el()->css().get_height().units());

                        }
                    }
                    for (const auto &child : item->children()) {
                        go(child, depth + 1, budget);
                    }
                }
            };
            int budget = 3000;
            Walk::go(document->root_render(), 0, &budget);
            put("page: root render width ", (long long) document->root_render()->width(), 24);
            put("page: root render height ", (long long) document->root_render()->height(), 25);
            put("page: root render count ", (long long) document->root_render()->children().size(), 24);
        } else {
            ghimd_say("page: no root render item\n", 27);
        }
    }

    // The height after layout and before the paint: if the two numbers differ,
    // the paint is what moves it, and that is a different bug from a layout that
    // computes it wrong.
    {
        char digits[24];
        size_t at = sizeof(digits);
        long long value = (long long) document->height();
        bool negative = value < 0;
        unsigned long long magnitude = negative ? (unsigned long long) (-value) : (unsigned long long) value;
        if (magnitude == 0) digits[--at] = '0';
        while (magnitude > 0) { digits[--at] = (char) ('0' + (magnitude % 10)); magnitude /= 10; }
        if (negative) digits[--at] = '-';
        ghimd_say("page: height after layout ", 26);
        ghimd_say(&digits[at], sizeof(digits) - at);
        ghimd_say("\n", 1);
    }
    ghimd_say("page: it is laid out\n", 22);
    /* Which side of the comparison is wrong, and whether the rules arrive at
     * all. Each selector prints its own parsed parts beside the number of
     * elements it matched; the at-rule report then prints what the stylesheet
     * parser kept, because a rule the engine never received and a rule it
     * matched and dropped look identical from outside. */
    {
        auto say_text = [](const char *text) {
            size_t n = 0;
            while (text[n] != '\0') n++;
            ghimd_say(text, n);
        };
        const char *probes[] = {".w-\\[62\\%\\]", ".xl\\:w-\\[70\\%\\]", ".hero-stage"};
        for (const char *text : probes) {
            litehtml::css_selector parsed;
            bool ok = parsed.parse(text, litehtml::no_quirks_mode);
            ghimd_say("selector: ", 10);
            say_text(text);
            say_number(" parsed ", (long long) ok);
            say_number(" tag ", (long long) parsed.m_right.m_tag);
            say_number(" attrs ", (long long) parsed.m_right.m_attrs.size());
            for (const litehtml::css_attribute_selector &attribute : parsed.m_right.m_attrs) {
                const litehtml::string &name = litehtml::_s(attribute.name);
                say_number(" type ", (long long) attribute.type);
                say_number(" name id ", (long long) attribute.name);
                ghimd_say(" name [", 7);
                ghimd_say(name.c_str(), name.size());
                ghimd_say("]", 1);
            }
            say_number(" media ", (long long) parsed.is_media_valid());
            litehtml::elements_list matched = document->root()->select_all(text);
            say_number(" matched ", (long long) matched.size());
        }
        litehtml::elements_list heroes = document->root()->select_all(".hero-stage");
        if (!heroes.empty()) {
            const char *klass = heroes.front()->get_attr("class", "");
            ghimd_say("element: class [", 16);
            size_t klass_len = 0;
            while (klass[klass_len] != '\0' && klass_len < 400) klass_len++;
            ghimd_say(klass, klass_len);
            ghimd_say("]\n", 2);
            /* The element holds one interned id per whitespace-separated token
             * of that attribute; interning each token here gives the same ids,
             * so the comparison is between real values. */
            size_t at = 0;
            int tokens = 0;
            ghimd_say("element: token ids ", 20);
            while (klass[at] != '\0' && tokens < 64) {
                while (klass[at] == ' ' || klass[at] == '\t' || klass[at] == '\n' || klass[at] == '\r') at++;
                if (klass[at] == '\0') break;
                size_t begin = at;
                while (klass[at] != '\0' && klass[at] != ' ' && klass[at] != '\t' && klass[at] != '\n' && klass[at] != '\r') at++;
                litehtml::string token(klass + begin, at - begin);
                say_number(" ", (long long) litehtml::_id(token));
                tokens++;
            }
        }
        say_number("at-rules: rules parsed ", (long long) litehtml::g_at_rule_report.rules_parsed);
        say_number("at-rules: invalid selectors ", (long long) litehtml::g_at_rule_report.rules_invalid_selector);
        say_number("at-rules: layer blocks ", (long long) litehtml::g_at_rule_report.layer_blocks);
        say_number("at-rules: layer statements ", (long long) litehtml::g_at_rule_report.layer_statements);
        say_number("at-rules: rules inside layers ", (long long) litehtml::g_at_rule_report.layer_rules);
        say_number("at-rules: supports answered true ", (long long) litehtml::g_at_rule_report.supports_true);
        say_number("at-rules: supports answered false ", (long long) litehtml::g_at_rule_report.supports_false);
        for (const litehtml::string &condition : litehtml::g_at_rule_report.supports_false_conditions) {
            ghimd_say("at-rules: answered false [", 26);
            ghimd_say(condition.c_str(), condition.size());
            ghimd_say("]\n", 2);
        }
    }
    {
        int boxes = 0;
        report_viewport_height = height;
        report_layout(document->root_render(), 0, &boxes);
        say_number("layout: boxes reported ", (long long) boxes);
    }

    /* Masks are read from the DOM after layout and before the paint: the boxes
     * only exist once the page is laid out, and the paint is what needs them. */
    mask_layer_count = 0;
    collect_masks(document->root_render(), 0, 0);
    say_number("mask: wrappers folded ", (long long) mask_layer_count);

    document->draw((litehtml::uint_ptr) 0, 0, 0, 0);
    ghimd_say("page: it is painted\n", 21);
    shown_document = document;

    return (int) document->height();
}
