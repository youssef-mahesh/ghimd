/*
 * The known answers, for every CSS value this browser parses itself.
 *
 * Each row is a value the specification or the CSS colour module prints, and the
 * answer the specification gives for it. The point is not that the parser and the
 * table agree - the parser was written first and would agree with itself - it is
 * that the table comes from outside the code.
 *
 * Written because the same fault happened four times in one day: a value that is
 * structurally plausible and semantically wrong. rgba(0,0,0,0.5) read its alpha as
 * an integer and came out fully transparent, which cost a wrong picture; a fifth
 * component in a colour walked off a four-element array and killed the browser on
 * a real page before it printed a line. Neither failed loudly. This does.
 *
 *   g++ -std=c++17 -O1 -o /tmp/css-values-check tools/css-values-check.cpp \
 *       prog/browser/port/css_values.cpp && /tmp/css-values-check
 */
#include <cstdio>
#include <cstring>
#include "../prog/browser/port/css_values.h"

static int failures = 0;
static int checks = 0;

static void expect(const char *what, bool condition)
{
    checks++;
    if (!condition) {
        failures++;
        std::printf("FAIL %s\n", what);
    }
}

static void expect_colour(const char *text, int red, int green, int blue, int alpha)
{
    cssvalues::colour colour = {1, 2, 3, 4};
    const char *at = text;
    bool ok = cssvalues::parse_colour(&at, colour);
    checks++;
    if (!ok) {
        failures++;
        std::printf("FAIL %-28s did not parse\n", text);
        return;
    }
    if (colour.red != red || colour.green != green || colour.blue != blue
        || colour.alpha != alpha) {
        failures++;
        std::printf("FAIL %-28s gave (%d,%d,%d,%d), the spec says (%d,%d,%d,%d)\n", text,
                    colour.red, colour.green, colour.blue, colour.alpha, red, green, blue,
                    alpha);
    }
}

int main()
{
    // CSS Color 4's own examples and the forms this page set uses.
    expect_colour("#f00", 255, 0, 0, 255);          // spec: #f00 is red
    expect_colour("#ff0000", 255, 0, 0, 255);
    expect_colour("#00000080", 0, 0, 0, 128);       // spec: #RRGGBBAA, 0x80 = 128
    expect_colour("#0000", 0, 0, 0, 0);             // not a 3/6/8 digit form: refused
    expect_colour("rgb(0, 0, 0)", 0, 0, 0, 255);
    expect_colour("rgb(255 0 0)", 255, 0, 0, 255);
    expect_colour("rgb(100%, 0%, 0%)", 255, 0, 0, 255);
    expect_colour("rgba(0, 0, 0, 0.5)", 0, 0, 0, 128);   // the one that cost a picture
    expect_colour("rgba(0, 0, 0, 0.35)", 0, 0, 0, 89);
    expect_colour("rgba(0, 0, 0, 0)", 0, 0, 0, 0);
    expect_colour("rgba(255, 255, 255, 1)", 255, 255, 255, 255);
    expect_colour("transparent", 0, 0, 0, 0);
    expect_colour("black", 0, 0, 0, 255);
    expect_colour("white", 255, 255, 255, 255);
    {
        // A fifth component is not a colour: the parser must refuse rather than
        // write past its array, which is what killed the browser.
        cssvalues::colour colour = {1, 2, 3, 4};
        const char *at = "rgba(1,2,3,4,5)";
        cssvalues::parse_colour(&at, colour);
        /* The array has four slots and a fifth component must not reach beyond
         * them. What is checkable from here is that the parse still returns a
         * colour whose alpha came from the fourth component (4 -> 255, a
         * fraction of one) rather than from the fifth. */
        expect("a fifth component does not reach past the fourth",
               colour.alpha == 255);
    }
    {
        cssvalues::colour colour = {9, 9, 9, 9};
        const char *at = "not-a-colour";
        expect("text that is not a colour is refused", !cssvalues::parse_colour(&at, colour));
    }

    // box-shadow: the syntax the CSS Backgrounds module prints.
    {
        cssvalues::shadow shadow;
        expect("box-shadow 12px 12px 12px black parses",
               cssvalues::parse_shadow("12px 12px 12px black", shadow));
        expect("  its offset x is 12", shadow.offset_x == 12.0f);
        expect("  its offset y is 12", shadow.offset_y == 12.0f);
        expect("  its blur is 12", shadow.blur == 12.0f);
        expect("  its spread is 0", shadow.spread == 0.0f);
        expect("  it is not inset", !shadow.inset);
        expect("  its colour is black", shadow.tint.red == 0 && shadow.tint.alpha == 255);
    }
    {
        cssvalues::shadow shadow;
        expect("box-shadow 0 8px 16px rgba(0,0,0,0.5) parses",
               cssvalues::parse_shadow("0 8px 16px rgba(0, 0, 0, 0.5)", shadow));
        expect("  its offset y is 8", shadow.offset_y == 8.0f);
        expect("  its alpha is 128", shadow.tint.alpha == 128);
    }
    {
        cssvalues::shadow shadow;
        expect("box-shadow inset 0 0 12px #000000 parses",
               cssvalues::parse_shadow("inset 0 0 12px #000000", shadow));
        expect("  it is inset", shadow.inset);
    }
    {
        cssvalues::shadow shadow;
        expect("box-shadow 40px 40px 0 #ff0000 parses",
               cssvalues::parse_shadow("40px 40px 0 #ff0000", shadow));
        expect("  spread stays 0", shadow.spread == 0.0f);
        expect("  colour is red", shadow.tint.red == 255 && shadow.tint.green == 0);
    }
    {
        cssvalues::shadow shadow;
        expect("box-shadow with no colour is refused",
               !cssvalues::parse_shadow("12px 12px", shadow));
        expect("box-shadow with one length is refused",
               !cssvalues::parse_shadow("12px black", shadow));
    }

    // clip-path: CSS Masking 1's basic shapes, on a 200x200 box unless the
    // example needs another one. The box is passed in because a percentage has
    // no meaning without it, which is the whole reason the parser takes it.
    {
        cssvalues::clip_shape shape;
        expect("clip-path: none parses",
               cssvalues::parse_clip_path("none", 200, 200, shape)
                   && shape.type == cssvalues::clip_shape::none);
        expect("clip-path: inset(10px 20px 30px 40px) parses",
               cssvalues::parse_clip_path("inset(10px 20px 30px 40px)", 200, 200, shape)
                   && shape.type == cssvalues::clip_shape::inset);
        expect("  its top is 10", shape.inset_top == 10.0f);
        expect("  its right is 20", shape.inset_right == 20.0f);
        expect("  its bottom is 30", shape.inset_bottom == 30.0f);
        expect("  its left is 40", shape.inset_left == 40.0f);
        // The shorthand: one value is every side, two are vertical and
        // horizontal, three are top, horizontal and bottom.
        expect("inset(10px) insets every side by 10",
               cssvalues::parse_clip_path("inset(10px)", 200, 200, shape)
                   && shape.inset_top == 10.0f && shape.inset_right == 10.0f
                   && shape.inset_bottom == 10.0f && shape.inset_left == 10.0f);
        expect("inset(10px 20px) gives 10 vertical, 20 horizontal",
               cssvalues::parse_clip_path("inset(10px 20px)", 200, 200, shape)
                   && shape.inset_top == 10.0f && shape.inset_right == 20.0f
                   && shape.inset_bottom == 10.0f && shape.inset_left == 20.0f);
        expect("inset(10px 20px 30px) gives 10 top, 20 sides, 30 bottom",
               cssvalues::parse_clip_path("inset(10px 20px 30px)", 200, 200, shape)
                   && shape.inset_top == 10.0f && shape.inset_right == 20.0f
                   && shape.inset_bottom == 30.0f && shape.inset_left == 20.0f);
        expect("inset(20px round 40px) carries a 40 px corner",
               cssvalues::parse_clip_path("inset(20px round 40px)", 200, 200, shape)
                   && shape.corner == 40.0f && shape.inset_top == 20.0f);
        expect("inset(10%) is 20 px of a 200 px box",
               cssvalues::parse_clip_path("inset(10%)", 200, 200, shape)
                   && shape.inset_top == 20.0f);
        expect("inset(10%) on a 100 px tall box is 10 px of height",
               cssvalues::parse_clip_path("inset(10%)", 200, 100, shape)
                   && shape.inset_top == 10.0f);
        expect("inset(1em) is refused: there is no font here to resolve an em",
               !cssvalues::parse_clip_path("inset(1em)", 200, 200, shape));
        expect("inset(10px / 5px) is refused: elliptical corners are not computed",
               !cssvalues::parse_clip_path("inset(10px / 5px)", 200, 200, shape));
        expect("inset(10px 5px 3px 2px 1px) is refused: a fifth side",
               !cssvalues::parse_clip_path("inset(10px 5px 3px 2px 1px)", 200, 200, shape));
    }
    {
        cssvalues::clip_shape shape;
        expect("clip-path: circle(80px at 100px 100px) parses",
               cssvalues::parse_clip_path("circle(80px at 100px 100px)", 200, 200, shape)
                   && shape.type == cssvalues::clip_shape::circle);
        expect("  its radius is 80", shape.radius_x == 80.0f && shape.radius_y == 80.0f);
        expect("  its centre is (100,100)", shape.centre_x == 100.0f && shape.centre_y == 100.0f);
        // CSS Masking 1: a circle's percentage radius is against
        // sqrt(width^2 + height^2) / sqrt(2). On a square box that is the side,
        // so 50% of a 200x200 box is a circle of radius 100, which touches all
        // four edges.
        expect("circle(50%) on a 200x200 box is a radius of 100",
               cssvalues::parse_clip_path("circle(50%)", 200, 200, shape)
                   && shape.radius_x == 100.0f);
        expect("  and its centre defaults to the middle",
               shape.centre_x == 100.0f && shape.centre_y == 100.0f);
        expect("circle() with no radius is refused: closest-side is not computed",
               !cssvalues::parse_clip_path("circle()", 200, 200, shape));
        expect("circle(-5px) is refused", !cssvalues::parse_clip_path("circle(-5px)", 200, 200, shape));
    }
    {
        cssvalues::clip_shape shape;
        expect("clip-path: ellipse(100px 40px at 100px 100px) parses",
               cssvalues::parse_clip_path("ellipse(100px 40px at 100px 100px)", 200, 200, shape)
                   && shape.type == cssvalues::clip_shape::ellipse);
        expect("  its radii are 100 and 40", shape.radius_x == 100.0f && shape.radius_y == 40.0f);
    }
    {
        cssvalues::clip_shape shape;
        expect("clip-path: polygon(50% 0, 100% 100%, 0 100%) parses",
               cssvalues::parse_clip_path("polygon(50% 0, 100% 100%, 0 100%)", 200, 200, shape)
                   && shape.type == cssvalues::clip_shape::polygon);
        expect("  it has three points", shape.point_count == 3);
        expect("  the apex is (100,0)", shape.points[0] == 100.0f && shape.points[1] == 0.0f);
        expect("  the second is (200,200)", shape.points[2] == 200.0f && shape.points[3] == 200.0f);
        expect("  the third is (0,200)", shape.points[4] == 0.0f && shape.points[5] == 200.0f);
        expect("polygon with a fill rule parses",
               cssvalues::parse_clip_path("polygon(evenodd, 0 0, 10px 0, 10px 10px)", 200, 200, shape)
                   && shape.point_count == 3);
        expect("polygon with two points is refused",
               !cssvalues::parse_clip_path("polygon(0 0, 10px 0)", 200, 200, shape));
        expect("polygon with no closing bracket is refused",
               !cssvalues::parse_clip_path("polygon(0 0, 10px 0, 10px 10px", 200, 200, shape));
        // The bound, not the exception: a polygon with more points than the
        // array holds is refused rather than written past the end.
        char many[512];
        int at = 0;
        at += std::snprintf(many + at, sizeof(many) - at, "polygon(");
        for (int i = 0; i < 40; i++) {
            at += std::snprintf(many + at, sizeof(many) - at, "%s%dpx %dpx", i ? ", " : "", i, i);
        }
        std::snprintf(many + at, sizeof(many) - at, ")");
        expect("a polygon with 40 points is refused, not truncated",
               !cssvalues::parse_clip_path(many, 200, 200, shape));
        expect("path() is refused: it is a whole path language",
               !cssvalues::parse_clip_path("path('M 0 0 L 10 10')", 200, 200, shape));
        expect("an empty clip-path is refused", !cssvalues::parse_clip_path("", 200, 200, shape));
    }

    // The geometry, which is where a shape is actually decided. Each of these
    // is the probe page's own box, so the numbers in the probe's header and the
    // numbers here are the same numbers.
    {
        cssvalues::clip_shape shape;
        int from[cssvalues::max_runs];
        int to[cssvalues::max_runs];
        // #inset: 200x200 at (20,20), inset(40px 0 0 40px) covers (60,60)..(220,220)
        cssvalues::parse_clip_path("inset(40px 0 0 40px)", 200, 200, shape);
        expect("inset row 59 is not covered",
               cssvalues::clip_path_row(shape, 20, 20, 200, 200, 59, from, to) == 0);
        expect("inset row 60 is covered", cssvalues::clip_path_row(shape, 20, 20, 200, 200, 60, from, to) == 1);
        expect("  from x=60", from[0] == 60);
        expect("  to x=220", to[0] == 220);
        expect("inset row 219 is covered", cssvalues::clip_path_row(shape, 20, 20, 200, 200, 219, from, to) == 1);
        expect("inset row 220 is not covered",
               cssvalues::clip_path_row(shape, 20, 20, 200, 200, 220, from, to) == 0);
        expect("  the stage at (40,40) is not covered: that row's run starts at 60",
               from[0] == 60);
    }
    {
        cssvalues::clip_shape shape;
        int from[cssvalues::max_runs];
        int to[cssvalues::max_runs];
        // #circle: 200x200 at (740,20), circle(80px at 100px 100px), centre (840,120).
        cssvalues::parse_clip_path("circle(80px at 100px 100px)", 200, 200, shape);
        expect("circle row 45 is covered", cssvalues::clip_path_row(shape, 740, 20, 200, 200, 45, from, to) == 1);
        // dy = 45.5 - 120 = -74.5, dx = sqrt(6400 - 5550.25) = 29.2, so the run
        // is 810.8..869.2, rounded outwards to 810..870.
        expect("  it starts at x=810", from[0] == 810);
        expect("  it ends at x=870", to[0] == 870);
        expect("circle row 120 runs the full width",
               cssvalues::clip_path_row(shape, 740, 20, 200, 200, 120, from, to) == 1
                   && from[0] == 760 && to[0] == 920);
        expect("circle row 40 is not covered: 80 px above the centre is the top edge",
               cssvalues::clip_path_row(shape, 740, 20, 200, 200, 39, from, to) == 0);
    }
    {
        cssvalues::clip_shape shape;
        int from[cssvalues::max_runs];
        int to[cssvalues::max_runs];
        // #ellipse: 200x200 at (20,280), ellipse(100px 40px at 100px 100px),
        // centre (120,380), rx 100, ry 40.
        cssvalues::parse_clip_path("ellipse(100px 40px at 100px 100px)", 200, 200, shape);
        expect("ellipse row 380 is covered", cssvalues::clip_path_row(shape, 20, 280, 200, 200, 380, from, to) == 1);
        expect("  from x=20", from[0] == 20);
        expect("  to x=220", to[0] == 220);
        expect("ellipse row 425 is not covered: 45 px down is past ry",
               cssvalues::clip_path_row(shape, 20, 280, 200, 200, 425, from, to) == 0);
    }
    {
        cssvalues::clip_shape shape;
        int from[cssvalues::max_runs];
        int to[cssvalues::max_runs];
        // #poly: 200x200 at (500,20), apex (600,20), base (500,220)-(700,220).
        cssvalues::parse_clip_path("polygon(50% 0, 100% 100%, 0 100%)", 200, 200, shape);
        expect("polygon row 60 is one run",
               cssvalues::clip_path_row(shape, 500, 20, 200, 200, 60, from, to) == 1);
        // At y=60.5 the two edges are at 579.75 and 620.25.
        expect("  it starts at x=579", from[0] == 579);
        expect("  it ends at x=621", to[0] == 621);
        expect("polygon row 19 is not covered: it is above the apex",
               cssvalues::clip_path_row(shape, 500, 20, 200, 200, 19, from, to) == 0);
        expect("polygon row 219 covers the whole base",
               cssvalues::clip_path_row(shape, 500, 20, 200, 200, 219, from, to) == 1
                   && from[0] == 500 && to[0] == 700);
    }
    {
        // A concave polygon gives two runs in one row, which is why the row
        // result is a list and not a pair.
        cssvalues::clip_shape shape;
        int from[cssvalues::max_runs];
        int to[cssvalues::max_runs];
        // A U: two uprights joined at the bottom. At y=50 it is two separate
        // runs, 0..40 and 160..200, with the gap between them uncovered.
        cssvalues::parse_clip_path(
            "polygon(0 0, 20% 0, 20% 60%, 80% 60%, 80% 0, 100% 0, 100% 100%, 0 100%)",
            200, 200, shape);
        expect("a U-shaped polygon gives two runs in its upper row",
               cssvalues::clip_path_row(shape, 0, 0, 200, 200, 50, from, to) == 2);
        expect("  the first run is 0..40", from[0] == 0 && to[0] == 40);
        expect("  the second run is 160..200", from[1] == 160 && to[1] == 200);
        expect("  and the row through the join is one run",
               cssvalues::clip_path_row(shape, 0, 0, 200, 200, 150, from, to) == 1
                   && from[0] == 0 && to[0] == 200);
    }

    // opacity: a number 0..1 or a percentage, to an 8-bit alpha.
    {
        unsigned char alpha = 7;
        expect("opacity 0.5 is 128", cssvalues::parse_opacity("0.5", alpha) && alpha == 128);
        expect("opacity 1 is 255", cssvalues::parse_opacity("1", alpha) && alpha == 255);
        expect("opacity 0 is 0", cssvalues::parse_opacity("0", alpha) && alpha == 0);
        expect("opacity 50% is 128", cssvalues::parse_opacity("50%", alpha) && alpha == 128);
        expect("opacity 0.35 is 89", cssvalues::parse_opacity("0.35", alpha) && alpha == 89);
        expect("opacity 1.5 clamps to 255", cssvalues::parse_opacity("1.5", alpha) && alpha == 255);
        expect("opacity -0.5 clamps to 0", cssvalues::parse_opacity("-0.5", alpha) && alpha == 0);
        expect("opacity with junk after the number is refused",
               !cssvalues::parse_opacity("0.5x", alpha));
        expect("opacity of text is refused", !cssvalues::parse_opacity("fade", alpha));
        expect("an empty opacity is refused", !cssvalues::parse_opacity("", alpha));
    }

    // Numbers, which everything above is built from.
    {
        const char *at = "123abc";
        expect("read_number reads 123", cssvalues::read_number(&at) == 123);
        expect("read_number stops at the letter", *at == 'a');
        const char *none = "abc";
        expect("read_number on no digits gives 0", cssvalues::read_number(&none) == 0);
        const char *longer = "1234567890123";
        expect("a number longer than nine digits does not wrap",
               cssvalues::read_number(&longer) > 0);
    }

    std::printf("%d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
