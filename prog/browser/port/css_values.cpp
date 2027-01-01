#include "css_values.h"

#include <math.h>

namespace cssvalues {

bool is_space(char c)
{
    return c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\f';
}

const char *find_text(const char *hay, const char *needle)
{
    if (needle[0] == '\0') return hay;
    for (const char *at = hay; *at != '\0'; at++) {
        const char *a = at;
        const char *b = needle;
        while (*a != '\0' && *b != '\0' && *a == *b) { a++; b++; }
        if (*b == '\0') return at;
    }
    return nullptr;
}

int read_number(const char **at)
{
    int value = 0;
    int digits = 0;
    while (**at >= '0' && **at <= '9') {
        /* A number longer than nine digits is not a length; stopping is better
         * than wrapping into a negative offset somewhere far away. */
        if (digits < 9) value = value * 10 + (**at - '0');
        digits++;
        (*at)++;
    }
    return value;
}

bool parse_colour(const char **at, colour &out)
{
    const char *p = *at;
    while (is_space(*p)) p++;
    if (*p == '#') {
        p++;
        unsigned int value = 0;
        int digits = 0;
        while (digits < 8) {
            char c = *p;
            unsigned int nibble;
            if (c >= '0' && c <= '9') nibble = (unsigned int) (c - '0');
            else if (c >= 'a' && c <= 'f') nibble = (unsigned int) (c - 'a' + 10);
            else if (c >= 'A' && c <= 'F') nibble = (unsigned int) (c - 'A' + 10);
            else break;
            value = value * 16 + nibble;
            digits++;
            p++;
        }
        if (digits == 3) {
            unsigned int r = (value >> 8) & 0xf, g = (value >> 4) & 0xf, b = value & 0xf;
            out.red = (unsigned char) (r * 17);
            out.green = (unsigned char) (g * 17);
            out.blue = (unsigned char) (b * 17);
            out.alpha = 255;
        } else if (digits == 4) {
            /* #RGBA, which CSS Color 4 defines and this refused until the table of
             * known answers asked it for the spec's own example. */
            unsigned int r = (value >> 12) & 0xf, g = (value >> 8) & 0xf;
            unsigned int b = (value >> 4) & 0xf, a = value & 0xf;
            out.red = (unsigned char) (r * 17);
            out.green = (unsigned char) (g * 17);
            out.blue = (unsigned char) (b * 17);
            out.alpha = (unsigned char) (a * 17);
        } else if (digits == 6 || digits == 8) {
            unsigned int r = (value >> (digits == 8 ? 24 : 16)) & 0xff;
            unsigned int g = (value >> (digits == 8 ? 16 : 8)) & 0xff;
            unsigned int b = (value >> (digits == 8 ? 8 : 0)) & 0xff;
            unsigned int a = digits == 8 ? (value & 0xff) : 255;
            out.red = (unsigned char) r;
            out.green = (unsigned char) g;
            out.blue = (unsigned char) b;
            out.alpha = (unsigned char) a;
        } else {
            return false;
        }
        *at = p;
        return true;
    }
    if (find_text(p, "transparent") == p) {
        out.red = 0; out.green = 0; out.blue = 0; out.alpha = 0;
        *at = p + 11;
        return true;
    }
    if (find_text(p, "rgb") == p) {
        while (*p != '(' && *p != '\0') p++;
        if (*p == '\0') return false;
        p++;
        /* Four components at most, and the count stops there: the version of this
         * that kept counting wrote past the array and killed the browser on a
         * real page. */
        int channel[4] = {0, 0, 0, 255};
        int count = 0;
        while (*p != '\0' && *p != ')') {
            while (is_space(*p) || *p == ',') p++;
            if (*p == ')' || *p == '\0') break;
            int whole = read_number(&p);
            float fraction = 0.0f;
            if (*p == '.') {
                p++;
                float scale = 0.1f;
                int places = 0;
                while (*p >= '0' && *p <= '9' && places < 6) {
                    fraction += (float) (*p - '0') * scale;
                    scale *= 0.1f;
                    p++;
                    places++;
                }
            }
            float value = (float) whole + fraction;
            if (*p == '%') {
                value = value * 255.0f / 100.0f;
                p++;
            }
            if (count == 3) {
                int alpha = (int) (value * 255.0f + 0.5f);
                channel[3] = alpha < 0 ? 0 : (alpha > 255 ? 255 : alpha);
            } else if (count < 3) {
                int component = (int) (value + 0.5f);
                channel[count] = component < 0 ? 0 : (component > 255 ? 255 : component);
            }
            if (count < 4) count++;
        }
        while (*p != ')' && *p != '\0') p++;
        if (*p == ')') p++;
        if (count < 1) return false;
        out.red = (unsigned char) channel[0];
        out.green = (unsigned char) channel[1];
        out.blue = (unsigned char) channel[2];
        out.alpha = (unsigned char) (count >= 4 ? channel[3] : 255);
        *at = p;
        return true;
    }
    if (find_text(p, "black") == p) {
        out.red = 0; out.green = 0; out.blue = 0; out.alpha = 255;
        *at = p + 5;
        return true;
    }
    if (find_text(p, "white") == p) {
        out.red = 255; out.green = 255; out.blue = 255; out.alpha = 255;
        *at = p + 5;
        return true;
    }
    return false;
}

bool parse_shadow(const char *text, shadow &out)
{
    out.offset_x = 0.0f;
    out.offset_y = 0.0f;
    out.blur = 0.0f;
    out.spread = 0.0f;
    out.tint.red = 0; out.tint.green = 0; out.tint.blue = 0; out.tint.alpha = 255;
    out.inset = false;
    const char *at = text;
    float lengths[4];
    int length_count = 0;
    bool have_colour = false;
    while (*at != '\0' && *at != ',') {
        while (is_space(*at)) at++;
        if (*at == '\0' || *at == ',') break;
        if (find_text(at, "inset") == at) {
            out.inset = true;
            at += 5;
            continue;
        }
        if (find_text(at, "rgba") == at || find_text(at, "rgb") == at || *at == '#'
            || find_text(at, "transparent") == at || find_text(at, "black") == at
            || find_text(at, "white") == at) {
            colour tint;
            if (parse_colour(&at, tint)) {
                out.tint = tint;
                have_colour = true;
                continue;
            }
        }
        if ((*at >= '0' && *at <= '9') || *at == '-' || *at == '.') {
            float sign = 1.0f;
            if (*at == '-') { sign = -1.0f; at++; }
            int whole = read_number(&at);
            float fraction = 0.0f;
            if (*at == '.') {
                at++;
                float scale = 0.1f;
                int places = 0;
                while (*at >= '0' && *at <= '9' && places < 6) {
                    fraction += (float) (*at - '0') * scale;
                    scale *= 0.1f;
                    at++;
                    places++;
                }
            }
            while ((*at >= 'a' && *at <= 'z') || *at == '%') at++;
            if (length_count < 4) lengths[length_count++] = sign * ((float) whole + fraction);
            continue;
        }
        at++;
    }
    if (!have_colour || length_count < 2) return false;
    out.offset_x = lengths[0];
    out.offset_y = lengths[1];
    if (length_count >= 3) out.blur = lengths[2];
    if (length_count >= 4) out.spread = lengths[3];
    if (out.blur < 0.0f) out.blur = 0.0f;
    return true;
}


/* ---- clip-path -----------------------------------------------------------
 *
 * Everything below is arithmetic on a box, which is why it lives here and not
 * in the container: the shapes are the specification's, the arithmetic is the
 * specification's, and a host test can check both in a second.
 *
 * The shape language is CSS Masking 1's basic shapes. What is refused is as
 * deliberate as what is parsed:
 *   - a length in any unit but px or a percentage (em, vw, calc()), because
 *     there is nothing here to resolve them against and a length read as
 *     pixels would be a silent lie;
 *   - `circle()` and `ellipse()` with no radius, whose default is
 *     closest-side and depends on the box in a way this version does not
 *     compute;
 *   - inset() with a slash (elliptical corners) and with more than one corner
 *     radius.
 * Each refusal reaches the serial line as "clip-path: not understood", and the
 * element is drawn unclipped, which is visible rather than subtle.
 */

namespace {

struct length_value {
    float value;
    bool percent;
};

/* A number with an optional fraction and an optional unit. */
bool read_length(const char **at, length_value &out)
{
    const char *p = *at;
    while (is_space(*p)) p++;
    float sign = 1.0f;
    if (*p == '-') { sign = -1.0f; p++; }
    else if (*p == '+') p++;
    if (!((*p >= '0' && *p <= '9') || *p == '.')) return false;
    int whole = read_number(&p);
    float fraction = 0.0f;
    if (*p == '.') {
        p++;
        float scale = 0.1f;
        int places = 0;
        while (*p >= '0' && *p <= '9' && places < 6) {
            fraction += (float) (*p - '0') * scale;
            scale *= 0.1f;
            p++;
            places++;
        }
    }
    out.value = sign * ((float) whole + fraction);
    out.percent = false;
    if (*p == '%') {
        out.percent = true;
        p++;
    } else if (*p == 'p' && p[1] == 'x') {
        p += 2;
    } else if ((*p >= 'a' && *p <= 'z') || *p == '(') {
        return false;   /* a unit this cannot resolve, or calc() */
    }
    *at = p;
    return true;
}

float resolve(const length_value &value, float basis)
{
    return value.percent ? value.value * basis / 100.0f : value.value;
}

void skip_spaces_and_commas(const char **at)
{
    while (is_space(**at) || **at == ',') (*at)++;
}

bool at_keyword(const char *at, const char *word)
{
    const char *found = find_text(at, word);
    if (found != at) return false;
    const char *after = at;
    while (*word != '\0') { after++; word++; }
    return !(*after >= 'a' && *after <= 'z') && !(*after >= 'A' && *after <= 'Z');
}

}  // namespace

bool parse_opacity(const char *text, unsigned char &out)
{
    length_value value;
    const char *at = text;
    if (!read_length(&at, value)) return false;
    while (is_space(*at)) at++;
    if (*at != '\0') return false;
    float alpha = value.percent ? value.value * 255.0f / 100.0f : value.value * 255.0f;
    if (alpha <= 0.0f) {
        out = 0;
        return true;
    }
    if (alpha >= 255.0f) {
        out = 255;
        return true;
    }
    out = (unsigned char) (alpha + 0.5f);
    return true;
}

bool parse_clip_path(const char *text, float box_width, float box_height, clip_shape &out)
{
    out.type = clip_shape::none;
    out.inset_top = 0.0f;
    out.inset_right = 0.0f;
    out.inset_bottom = 0.0f;
    out.inset_left = 0.0f;
    out.corner = 0.0f;
    out.centre_x = box_width / 2.0f;
    out.centre_y = box_height / 2.0f;
    out.radius_x = 0.0f;
    out.radius_y = 0.0f;
    out.point_count = 0;

    const char *at = text;
    while (is_space(*at)) at++;
    if (*at == '\0') return false;

    if (at_keyword(at, "none")) {
        const char *after = at + 4;
        while (is_space(*after)) after++;
        if (*after != '\0') return false;
        out.type = clip_shape::none;
        return true;
    }

    if (find_text(at, "inset(") == at) {
        at += 6;
        length_value sides[4];
        int count = 0;
        while (count < 4) {
            skip_spaces_and_commas(&at);
            if (*at == ')' || *at == '\0' || at_keyword(at, "round")) break;
            if (!read_length(&at, sides[count])) return false;
            count++;
        }
        if (count < 1) return false;
        /* The shorthand's own rules: one value is all four sides, two are
         * vertical and horizontal, three are top, horizontal and bottom. */
        length_value top = sides[0];
        length_value right = count > 1 ? sides[1] : sides[0];
        length_value bottom = count > 2 ? sides[2] : sides[0];
        length_value left = count > 3 ? sides[3] : (count > 1 ? sides[1] : sides[0]);
        skip_spaces_and_commas(&at);
        if (at_keyword(at, "round")) {
            at += 5;
            skip_spaces_and_commas(&at);
            length_value radius;
            if (!read_length(&at, radius)) return false;
            /* A slash means elliptical corners, which this does not compute;
             * a second length means per-corner radii, same answer. */
            skip_spaces_and_commas(&at);
            if (*at == '/' || (*at >= '0' && *at <= '9') || *at == '.') return false;
            out.corner = resolve(radius, box_width < box_height ? box_width : box_height);
        }
        while (is_space(*at)) at++;
        if (*at != ')') return false;
        out.inset_top = resolve(top, box_height);
        out.inset_right = resolve(right, box_width);
        out.inset_bottom = resolve(bottom, box_height);
        out.inset_left = resolve(left, box_width);
        out.type = clip_shape::inset;
        return true;
    }

    if (find_text(at, "circle(") == at) {
        at += 7;
        length_value radius;
        skip_spaces_and_commas(&at);
        if (!read_length(&at, radius)) return false;
        /* CSS Masking 1: a circle's percentage radius is against
         * sqrt(width^2 + height^2) / sqrt(2), which is what makes 50% the
         * circle that fits the box. */
        float diagonal = sqrtf((box_width * box_width + box_height * box_height) / 2.0f);
        out.radius_x = resolve(radius, diagonal);
        out.radius_y = out.radius_x;
        skip_spaces_and_commas(&at);
        if (at_keyword(at, "at")) {
            at += 2;
            length_value x, y;
            skip_spaces_and_commas(&at);
            if (!read_length(&at, x)) return false;
            skip_spaces_and_commas(&at);
            if (!read_length(&at, y)) return false;
            out.centre_x = resolve(x, box_width);
            out.centre_y = resolve(y, box_height);
        }
        while (is_space(*at)) at++;
        if (*at != ')') return false;
        if (out.radius_x <= 0.0f) return false;
        out.type = clip_shape::circle;
        return true;
    }

    if (find_text(at, "ellipse(") == at) {
        at += 8;
        length_value rx, ry;
        skip_spaces_and_commas(&at);
        if (!read_length(&at, rx)) return false;
        skip_spaces_and_commas(&at);
        if (!read_length(&at, ry)) return false;
        out.radius_x = resolve(rx, box_width);
        out.radius_y = resolve(ry, box_height);
        skip_spaces_and_commas(&at);
        if (at_keyword(at, "at")) {
            at += 2;
            length_value x, y;
            skip_spaces_and_commas(&at);
            if (!read_length(&at, x)) return false;
            skip_spaces_and_commas(&at);
            if (!read_length(&at, y)) return false;
            out.centre_x = resolve(x, box_width);
            out.centre_y = resolve(y, box_height);
        }
        while (is_space(*at)) at++;
        if (*at != ')') return false;
        if (out.radius_x <= 0.0f || out.radius_y <= 0.0f) return false;
        out.type = clip_shape::ellipse;
        return true;
    }

    if (find_text(at, "polygon(") == at) {
        at += 8;
        skip_spaces_and_commas(&at);
        /* The optional fill rule. Both rules select the same region for a
         * polygon that does not cross itself, and this draws a polygon that
         * does not cross itself either way. */
        if (at_keyword(at, "nonzero")) {
            at += 7;
            skip_spaces_and_commas(&at);
        } else if (at_keyword(at, "evenodd")) {
            at += 7;
            skip_spaces_and_commas(&at);
        }
        int points = 0;
        while (true) {
            skip_spaces_and_commas(&at);
            if (*at == ')' || *at == '\0') break;
            if (points >= clip_shape::max_points) return false;
            length_value x, y;
            if (!read_length(&at, x)) return false;
            skip_spaces_and_commas(&at);
            if (!read_length(&at, y)) return false;
            out.points[points * 2] = resolve(x, box_width);
            out.points[points * 2 + 1] = resolve(y, box_height);
            points++;
        }
        while (is_space(*at)) at++;
        if (*at != ')') return false;
        if (points < 3) return false;
        out.point_count = points;
        out.type = clip_shape::polygon;
        return true;
    }

    return false;
}

int clip_path_row(const clip_shape &shape, int box_x, int box_y, float box_width,
                  float box_height, int y, int *run_from, int *run_to)
{
    if (shape.type == clip_shape::none) return 0;
    float centre = (float) y + 0.5f;
    float from = 0.0f, to = 0.0f;

    if (shape.type == clip_shape::inset) {
        float top = (float) box_y + shape.inset_top;
        float bottom = (float) box_y + box_height - shape.inset_bottom;
        float left = (float) box_x + shape.inset_left;
        float right = (float) box_x + box_width - shape.inset_right;
        if (right <= left || centre < top || centre >= bottom) return 0;
        from = left;
        to = right;
        float radius = shape.corner;
        float half_width = (right - left) / 2.0f;
        float half_height = (bottom - top) / 2.0f;
        if (radius > half_width) radius = half_width;
        if (radius > half_height) radius = half_height;
        if (radius > 0.0f) {
            float dy = 0.0f;
            if (centre < top + radius) dy = (top + radius) - centre;
            else if (centre > bottom - radius) dy = centre - (bottom - radius);
            if (dy > 0.0f && dy < radius) {
                float shrink = radius - sqrtf(radius * radius - dy * dy);
                from += shrink;
                to -= shrink;
            }
        }
    } else if (shape.type == clip_shape::circle || shape.type == clip_shape::ellipse) {
        float cx = (float) box_x + shape.centre_x;
        float cy = (float) box_y + shape.centre_y;
        float dy = centre - cy;
        float rx = shape.radius_x;
        float ry = shape.radius_y;
        float t = dy / ry;
        if (t <= -1.0f || t >= 1.0f) return 0;
        float dx = rx * sqrtf(1.0f - t * t);
        from = cx - dx;
        to = cx + dx;
    } else if (shape.type == clip_shape::polygon) {
        /* A scanline at the row's centre, crossings sorted and paired. */
        float crossings[clip_shape::max_points];
        int count = 0;
        int n = shape.point_count;
        for (int i = 0; i < n; i++) {
            float ax = (float) box_x + shape.points[i * 2];
            float ay = (float) box_y + shape.points[i * 2 + 1];
            int j = (i + 1) % n;
            float bx = (float) box_x + shape.points[j * 2];
            float by = (float) box_y + shape.points[j * 2 + 1];
            if ((ay <= centre) == (by <= centre)) continue;
            float at = (centre - ay) / (by - ay);
            if (count < clip_shape::max_points) {
                crossings[count++] = ax + (bx - ax) * at;
            }
        }
        if (count < 2) return 0;
        for (int i = 1; i < count; i++) {
            float value = crossings[i];
            int j = i - 1;
            while (j >= 0 && crossings[j] > value) {
                crossings[j + 1] = crossings[j];
                j--;
            }
            crossings[j + 1] = value;
        }
        int runs = count / 2;
        if (runs > max_runs) runs = max_runs;
        for (int i = 0; i < runs; i++) {
            run_from[i] = (int) floorf(crossings[i * 2]);
            run_to[i] = (int) ceilf(crossings[i * 2 + 1]);
        }
        return runs;
    } else {
        return 0;
    }

    if (to <= from) return 0;
    run_from[0] = (int) floorf(from);
    run_to[0] = (int) ceilf(to);
    return 1;
}

}  // namespace cssvalues
