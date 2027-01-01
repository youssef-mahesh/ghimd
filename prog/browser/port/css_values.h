/*
 * The CSS values this browser parses itself, in one place and free of litehtml,
 * so that a host test can check them against the specification's own examples.
 *
 * They live outside container.cpp for one reason: a parser that walks off the end
 * of its array killed the browser before it printed a line, and a fault that only
 * exists at run time needs a test that runs in a second rather than a boot that
 * takes a minute and shows nothing. tools/css-values-check.cpp is that test.
 */
#ifndef GHIMD_CSS_VALUES_H
#define GHIMD_CSS_VALUES_H

namespace cssvalues {

struct colour {
    unsigned char red;
    unsigned char green;
    unsigned char blue;
    unsigned char alpha;
};

struct shadow {
    float offset_x;
    float offset_y;
    float blur;
    float spread;
    colour tint;
    bool inset;
};

bool is_space(char c);
const char *find_text(const char *hay, const char *needle);
/* Reads a run of digits; returns 0 and leaves the pointer alone when there are
 * none. Never reads past the terminator. */
int read_number(const char **at);

/* #rgb, #rrggbb, #rrggbbaa, rgb(), rgba(), transparent, black, white. The fourth
 * component of rgb()/rgba() is a fraction (0.35) or a percentage, and the whole
 * thing refuses rather than guessing when it does not recognise the text. */
bool parse_colour(const char **at, colour &out);

/* `[inset] x y [blur] [spread] colour`, the colour anywhere. One shadow. */
bool parse_shadow(const char *text, shadow &out);

}  // namespace cssvalues

#endif
