#include "css_values.h"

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

}  // namespace cssvalues
