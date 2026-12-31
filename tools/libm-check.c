/* Compare the port's math functions against the host's libm.
 *
 * The port's libm exists because the image's libm symbols come from Rust's
 * compiler_builtins with a soft-float ABI that does not match the C++ callers,
 * so every f64 argument arrived in the wrong register and pow(10, y) returned
 * the base. A function we provide instead of a library one is only as good as
 * the comparison that says so, and the comparison has to be at least as big as
 * the workload the page puts on it: the page writes dozens of lengths and a
 * handful of gradients, and this table is a few hundred cases.
 *
 * Build and run (host, not the target):
 *   gcc -O2 -o /tmp/libm-check tools/libm-check.c -lm && /tmp/libm-check
 */

#define pow     lh_pow
#define powf    lh_powf
#define sqrt    lh_sqrt
#define sqrtf   lh_sqrtf
#define fmod    lh_fmod
#define fmodf   lh_fmodf
#define floor   lh_floor
#define floorf  lh_floorf
#define ceil    lh_ceil
#define ceilf   lh_ceilf
#define trunc   lh_trunc
#define truncf  lh_truncf
#define round   lh_round
#define roundf  lh_roundf
#define fabs    lh_fabs
#define fabsf   lh_fabsf
#define tan     lh_tan
#define atan    lh_atan
#define atan2   lh_atan2

#include "../prog/browser/port/libm.c"

#undef pow
#undef powf
#undef sqrt
#undef sqrtf
#undef fmod
#undef fmodf
#undef floor
#undef floorf
#undef ceil
#undef ceilf
#undef trunc
#undef truncf
#undef round
#undef roundf
#undef fabs
#undef fabsf
#undef tan
#undef atan
#undef atan2

#include <math.h>
#include <stdio.h>

static int cases = 0;
static int failures = 0;
static double worst_relative = 0.0;

static void compare(const char *what, double got, double want)
{
    cases++;
    double scale = fabs(want) > 1.0 ? fabs(want) : 1.0;
    double relative = fabs(got - want) / scale;
    if (relative > worst_relative) {
        worst_relative = relative;
    }
    if (!(relative <= 1e-12)) {
        failures++;
        printf("FAIL %-28s ours %.17g libm %.17g (relative %.3g)\n", what, got, want, relative);
    }
}

static void exact(const char *what, double got, double want)
{
    cases++;
    if (got != want) {
        failures++;
        printf("FAIL %-28s ours %.17g libm %.17g (exact)\n", what, got, want);
    }
}

int main(void)
{
    char name[64];

    /* Every 10^n a stylesheet writes, plus the reciprocal direction the CSS
     * tokenizer takes for a fractional part. */
    for (int n = -12; n <= 12; n++) {
        snprintf(name, sizeof(name), "pow(10,%d)", n);
        compare(name, lh_pow(10.0, (double) n), pow(10.0, (double) n));
    }
    for (int n = -16; n <= 16; n++) {
        snprintf(name, sizeof(name), "pow(2,%d)", n);
        compare(name, lh_pow(2.0, (double) n), pow(2.0, (double) n));
    }
    for (int k = -12; k <= 12; k++) {
        double y = (double) k / 4.0;
        snprintf(name, sizeof(name), "pow(2,%.2f)", y);
        compare(name, lh_pow(2.0, y), pow(2.0, y));
        snprintf(name, sizeof(name), "pow(10,%.2f)", y);
        compare(name, lh_pow(10.0, y), pow(10.0, y));
    }
    compare("pow(1.5,2.5)", lh_pow(1.5, 2.5), pow(1.5, 2.5));
    compare("pow(7,-3)", lh_pow(7.0, -3.0), pow(7.0, -3.0));
    compare("pow(0.5,-2)", lh_pow(0.5, -2.0), pow(0.5, -2.0));
    compare("pow(1.02,365)", lh_pow(1.02, 365.0), pow(1.02, 365.0));
    compare("pow(0.37,1.7)", lh_pow(0.37, 1.7), pow(0.37, 1.7));

    /* The lengths and colours a page actually asks for. */
    for (int i = 1; i <= 40; i++) {
        double x = (double) i * 0.37;
        snprintf(name, sizeof(name), "fmod(%.4f,2.5)", x);
        compare(name, lh_fmod(x, 2.5), fmod(x, 2.5));
        snprintf(name, sizeof(name), "fmod(%.4f,360)", x * 40.0);
        compare(name, lh_fmod(x * 40.0, 360.0), fmod(x * 40.0, 360.0));
    }
    compare("fmod(7.5,2)", lh_fmod(7.5, 2.0), fmod(7.5, 2.0));
    compare("fmod(-7.5,2)", lh_fmod(-7.5, 2.0), fmod(-7.5, 2.0));
    compare("fmod(1e6,7)", lh_fmod(1e6, 7.0), fmod(1e6, 7.0));
    compare("fmod(0.3,0.1)", lh_fmod(0.3, 0.1), fmod(0.3, 0.1));

    for (int i = 1; i <= 20; i++) {
        double x = (double) i * 0.73;
        snprintf(name, sizeof(name), "sqrt(%.3f)", x);
        compare(name, lh_sqrt(x), sqrt(x));
    }
    compare("sqrt(2)", lh_sqrt(2.0), sqrt(2.0));
    compare("sqrt(1e-8)", lh_sqrt(1e-8), sqrt(1e-8));
    compare("sqrt(1e12)", lh_sqrt(1e12), sqrt(1e12));

    /* Gradient geometry: tan of the slope angle, atan2 back to degrees. */
    for (int i = -18; i <= 18; i++) {
        double x = (double) i * 0.1;
        snprintf(name, sizeof(name), "tan(%.2f)", x);
        compare(name, lh_tan(x), tan(x));
    }
    for (int i = -8; i <= 8; i++) {
        double y = (double) i * 0.5;
        double x = 1.0 + (double) i * 0.25;
        snprintf(name, sizeof(name), "atan2(%.2f,%.2f)", y, x);
        compare(name, lh_atan2(y, x), atan2(y, x));
    }
    compare("atan2(1,1)", lh_atan2(1.0, 1.0), atan2(1.0, 1.0));
    compare("atan2(1,-1)", lh_atan2(1.0, -1.0), atan2(1.0, -1.0));
    compare("atan2(-1,-1)", lh_atan2(-1.0, -1.0), atan2(-1.0, -1.0));
    compare("atan2(0,-1)", lh_atan2(0.0, -1.0), atan2(0.0, -1.0));

    /* Rounding: exact, not approximate. */
    static const double rounding[] = { 2.5, -2.5, 2.4, -2.4, 0.5, -0.5, 1.4999, -1.5001,
                                       12.0, -12.0, 1e15 + 0.5, 0.9999999, -0.0000001 };
    for (unsigned i = 0; i < sizeof(rounding) / sizeof(rounding[0]); i++) {
        double x = rounding[i];
        snprintf(name, sizeof(name), "round(%.7f)", x);
        exact(name, lh_round(x), round(x));
        snprintf(name, sizeof(name), "floor(%.7f)", x);
        exact(name, lh_floor(x), floor(x));
        snprintf(name, sizeof(name), "ceil(%.7f)", x);
        exact(name, lh_ceil(x), ceil(x));
        snprintf(name, sizeof(name), "trunc(%.7f)", x);
        exact(name, lh_trunc(x), trunc(x));
    }

    printf("%d cases, %d failures, worst relative error %.3g\n", cases, failures, worst_relative);
    return failures == 0 ? 0 : 1;
}
