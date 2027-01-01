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

/* ---- clip-path -----------------------------------------------------------
 *
 * The shapes this browser can clip to. A shape is resolved to pixels when it is
 * parsed, because a percentage has no meaning without the box it is a
 * percentage of: what comes out is measured from the element's border box.
 *
 * The geometry is here rather than in the container for the same reason the
 * colours are: a row of a circle or a polygon is arithmetic, and arithmetic can
 * be checked against the specification's own examples on the host in a second,
 * instead of against a boot that takes a minute and shows a blank frame when it
 * is wrong.
 */
struct clip_shape {
    enum kind_t { none, inset, circle, ellipse, polygon } type;
    /* inset(): the four insets and, if it has one, a corner radius. */
    float inset_top;
    float inset_right;
    float inset_bottom;
    float inset_left;
    float corner;
    /* circle() and ellipse(): a centre and two radii. A circle sets both. */
    float centre_x;
    float centre_y;
    float radius_x;
    float radius_y;
    /* polygon(): points in order, x and y interleaved. */
    static const int max_points = 32;
    float points[max_points * 2];
    int point_count;
};

/* How many separate runs of a row one shape may produce. A convex shape gives
 * one; a polygon that doubles back can give more, and a shape that gives more
 * than this has its extra runs dropped rather than wrapped or merged. */
const int max_runs = 4;

/* `opacity`: a number 0..1 or a percentage, to an 8-bit alpha. A value outside
 * the range is clamped, which is what CSS says; text that is not a number at all
 * is refused rather than read as 1, because a fade silently drawn at full
 * strength is the failure this parser is here to prevent. */
bool parse_opacity(const char *text, unsigned char &out);

/* `none`, or one of inset(), circle(), ellipse(), polygon(). A percentage is
 * taken against the box: x against its width, y against its height. Refuses
 * rather than guessing: an unknown shape, a missing argument, a length in a
 * unit that cannot be resolved here (em, vw, calc()). */
bool parse_clip_path(const char *text, float box_width, float box_height, clip_shape &out);

/* The runs of x that row `y` of the shape covers, in absolute pixels, with the
 * shape's box at (box_x, box_y). Returns the number of runs written, 0 when the
 * row is outside the shape. A row is half-open - row y covers y..y+1 and its
 * centre is what the geometry is sampled at - and the runs are rounded outwards,
 * so a covered pixel is never dropped to rounding. */
int clip_path_row(const clip_shape &shape, int box_x, int box_y, float box_width,
                  float box_height, int y, int *run_from, int *run_to);

}  // namespace cssvalues

#endif
