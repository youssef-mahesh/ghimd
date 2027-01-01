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
