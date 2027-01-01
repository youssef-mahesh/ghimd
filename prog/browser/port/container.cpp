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

extern "C" {
void ghimd_say(const char *text, size_t length);
void ghimd_paint_rect(int x, int y, int width, int height, unsigned int rgba);
void ghimd_paint_text(int x, int baseline, const char *text, size_t length, int px, int weight,
                      unsigned int rgba);
int ghimd_text_width(const char *text, size_t length, int px, int weight);
void ghimd_paint_image(int x, int y, int width, int height, const unsigned char *pixels,
                       int source_width, int source_height);
int ghimd_decode_webp(const unsigned char *bytes, size_t length, unsigned char **pixels,
                      int *width, int *height);
int ghimd_image_bytes(const char *url, size_t length, const unsigned char **bytes,
                      size_t *out_length);
}

namespace {

litehtml::position current_clip;

unsigned int
rgba_of(litehtml::web_color color)
{
    return ((unsigned int) color.red << 24) | ((unsigned int) color.green << 16)
           | ((unsigned int) color.blue << 8) | (unsigned int) color.alpha;
}

void say_number(const char *label, long long value);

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
            metrics->height = px * 4 / 3;
            metrics->ascent = px;
            metrics->descent = px / 3;
            metrics->x_height = px / 2;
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
            if (seen < 40) {
                seen++;
                say_number("paint: text px ", (long long) px);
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
        ghimd_paint_image((int) layer.border_box.x, (int) layer.border_box.y,
                          (int) layer.border_box.width, (int) layer.border_box.height,
                          entry->pixels, entry->width, entry->height);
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
        /* The page arrives as one file with its stylesheet inside it, because
         * there is no fetch here yet. */
        (void) url;
        text.clear();
        baseurl.clear();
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
                        if (interesting) {
                            say_number("probe: position ", (long long) item->src_el()->css().get_position());
                            say_number("probe: display ", (long long) item->src_el()->css().get_display());
                            say_number("probe: left ", (long long) item->src_el()->css().get_offsets().left.val());
                            say_number("probe: right ", (long long) item->src_el()->css().get_offsets().right.val());
                            say_number("probe: css width ", (long long) item->src_el()->css().get_width().val());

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

    document->draw((litehtml::uint_ptr) 0, 0, 0, 0);
    ghimd_say("page: it is painted\n", 21);

    return (int) document->height();
}
