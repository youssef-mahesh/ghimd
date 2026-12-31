/* The image's own math functions.
 *
 * Why they exist: the target's libm symbols come from Rust's compiler_builtins
 * (libm_math), which is compiled for x86_64-unknown-none with the target's
 * default soft-float ABI: it reads its f64 arguments out of the integer
 * registers and returns in rax. GCC compiles this port with the ordinary SysV
 * ABI, where the same arguments arrive in xmm0/xmm1 and the result is read from
 * xmm0. The disassembly of the pow in the image has no xmm instruction in its
 * 800 bytes, so a call from C++ returned whatever the caller had left in xmm0 -
 * the base. That is how pow(10, y) came back as 10 for every y, and how every
 * length in litehtml's stylesheet arrived ten times too big: 12.8px became
 * 920px, and the page laid out 227 million pixels tall.
 *
 * So the functions litehtml calls are implemented here, in C, compiled with the
 * ABI the callers use. pow is exact for integer exponents (by squaring, which
 * is the only case CSS needs: pow(10, -d) and pow(10, t*e) in
 * css_tokenizer::convert_string_to_number); the fractional case goes through
 * log2 and exp2 below. sqrt is the hardware instruction. Nothing here calls
 * itself through a library name.
 *
 * Every function here is compared against the host's libm by
 * tools/libm-check.c over a table larger than the page's own workload, because
 * a shim that is only tested by itself is tested by nothing.
 */

typedef unsigned long long u64;

static double bits_to_double(u64 bits)
{
    union { u64 u; double d; } v;
    v.u = bits;
    return v.d;
}

static u64 double_to_bits(double x)
{
    union { u64 u; double d; } v;
    v.d = x;
    return v.u;
}

#define D_INF bits_to_double(0x7ff0000000000000ULL)
#define D_NAN bits_to_double(0x7ff8000000000000ULL)

static int is_nan_d(double x) { return x != x; }
static int is_inf_d(double x) { return x == D_INF || x == -D_INF; }

static double abs_d(double x) { return x < 0.0 ? -x : x; }

/* |x| >= 2^52 means every double that large is already an integer, and NaN
 * compares false against both bounds, so it passes through unchanged. */
static double trunc_d(double x)
{
    if (!(x > -4503599627370496.0) || !(x < 4503599627370496.0)) {
        return x;
    }
    return (double) (long long) x;
}

double sqrt(double x)
{
    double result;
    __asm__ volatile ("sqrtsd %1, %0" : "=x" (result) : "x" (x));
    return result;
}

float sqrtf(float x)
{
    float result;
    __asm__ volatile ("sqrtss %1, %0" : "=x" (result) : "x" (x));
    return result;
}

double floor(double x)
{
    double t = trunc_d(x);
    return t > x ? t - 1.0 : t;
}

float floorf(float x)
{
    float t = (float) trunc_d((double) x);
    return t > x ? t - 1.0f : t;
}

double ceil(double x)
{
    double t = trunc_d(x);
    return t < x ? t + 1.0 : t;
}

float ceilf(float x)
{
    float t = (float) trunc_d((double) x);
    return t < x ? t + 1.0f : t;
}

double trunc(double x)
{
    return trunc_d(x);
}

float truncf(float x)
{
    return (float) trunc_d((double) x);
}

double round(double x)
{
    double t = trunc_d(x);
    double d = x - t;
    if (d >= 0.5) {
        t += 1.0;
    } else if (d <= -0.5) {
        t -= 1.0;
    }
    return t;
}

float roundf(float x)
{
    return (float) round((double) x);
}

double fabs(double x)
{
    return abs_d(x);
}

float fabsf(float x)
{
    return x < 0.0f ? -x : x;
}

/* The remainder of x / y, computed by subtracting exact powers of two: every
 * step is exact in binary floating point, so the result is the true remainder
 * and not an approximation of it. */
double fmod(double x, double y)
{
    if (y == 0.0 || is_nan_d(x) || is_nan_d(y) || is_inf_d(x)) {
        return D_NAN;
    }
    if (is_inf_d(y)) {
        return x;
    }
    double ax = abs_d(x);
    double ay = abs_d(y);
    if (ax < ay) {
        return x;
    }
    double r = ax;
    while (r >= ay) {
        double p = ay;
        while (p <= r * 0.5) {
            p += p;
        }
        r -= p;
    }
    return x < 0.0 ? -r : r;
}

float fmodf(float x, float y)
{
    return (float) fmod((double) x, (double) y);
}

/* log2 of a positive double: split into exponent and mantissa, then the atanh
 * series for the mantissa, which converges in a few dozen terms for the range
 * the mantissa is folded into. */
static double log2_d(double x)
{
    u64 bits = double_to_bits(x);
    int e = (int) ((bits >> 52) & 0x7ffULL) - 1023;
    double m = bits_to_double((bits & 0x000fffffffffffffULL) | 0x3ff0000000000000ULL);
    if (m > 1.4142135623730951) {
        m *= 0.5;
        e += 1;
    }
    double t = (m - 1.0) / (m + 1.0);
    double t2 = t * t;
    double sum = 0.0;
    double term = t;
    for (int k = 1; k < 60; k += 2) {
        sum += term / (double) k;
        term *= t2;
    }
    return (double) e + 2.0 * sum / 0.6931471805599453;
}

/* 2^y, with y split into an integer and a fraction small enough for the
 * exponential series. */
static double exp2_d(double y)
{
    if (is_nan_d(y)) {
        return D_NAN;
    }
    if (y > 1024.0) {
        return D_INF;
    }
    if (y < -1075.0) {
        return 0.0;
    }
    double n = trunc_d(y < 0.0 ? y - 0.5 : y + 0.5);
    double f = y - n;
    double z = f * 0.6931471805599453;
    double sum = 1.0;
    double term = 1.0;
    for (int k = 1; k < 30; k++) {
        term *= z / (double) k;
        sum += term;
    }
    int i = (int) n;
    /* Scale in two halves so that neither step overflows on the way. */
    int first = i / 2;
    int second = i - first;
    sum *= bits_to_double(((u64) (first + 1023)) << 52);
    sum *= bits_to_double(((u64) (second + 1023)) << 52);
    return sum;
}

double pow(double x, double y)
{
    if (y == 0.0) {
        return 1.0;
    }
    if (is_nan_d(x) || is_nan_d(y)) {
        return D_NAN;
    }
    if (x == 1.0) {
        return 1.0;
    }
    if (x == 0.0) {
        return y > 0.0 ? 0.0 : D_INF;
    }
    /* The case CSS needs: an integer exponent, by repeated squaring, which is
     * exact for every 10^n a stylesheet can write. */
    if (y == trunc_d(y) && y >= -4096.0 && y <= 4096.0) {
        long long n = (long long) y;
        int negative = n < 0;
        u64 m = negative ? (u64) (-n) : (u64) n;
        double base = x;
        double acc = 1.0;
        while (m != 0) {
            if (m & 1ULL) {
                acc *= base;
            }
            base *= base;
            m >>= 1;
        }
        return negative ? 1.0 / acc : acc;
    }
    if (x < 0.0) {
        return D_NAN;
    }
    return exp2_d(y * log2_d(x));
}

float powf(float x, float y)
{
    return (float) pow((double) x, (double) y);
}

static double sin_d(double x)
{
    double x2 = x * x;
    double term = x;
    double sum = x;
    for (int k = 1; k < 24; k++) {
        term *= -x2 / (double) ((2 * k) * (2 * k + 1));
        sum += term;
    }
    return sum;
}

static double cos_d(double x)
{
    double x2 = x * x;
    double term = 1.0;
    double sum = 1.0;
    for (int k = 1; k < 24; k++) {
        term *= -x2 / (double) ((2 * k - 1) * (2 * k));
        sum += term;
    }
    return sum;
}

/* Reduce to [-pi/4, pi/4] and use the series there: enough for the angles a
 * stylesheet carries, and compared against the host's tan over a table. */
double tan(double x)
{
    if (is_nan_d(x) || is_inf_d(x)) {
        return D_NAN;
    }
    const double half_pi_hi = 1.5707963267948966;
    const double half_pi_lo = 6.123233995736766e-17;
    double n = trunc_d(x / half_pi_hi + (x < 0.0 ? -0.5 : 0.5));
    double r = (x - n * half_pi_hi) - n * half_pi_lo;
    int quadrant = (int) (n - 4.0 * trunc_d(n / 4.0));
    if (quadrant < 0) {
        quadrant += 4;
    }
    if (quadrant == 1 || quadrant == 3) {
        return -cos_d(r) / sin_d(r);
    }
    return sin_d(r) / cos_d(r);
}

static double atan_d(double x)
{
    int negative = x < 0.0;
    if (negative) {
        x = -x;
    }
    int inverted = 0;
    if (x > 1.0) {
        x = 1.0 / x;
        inverted = 1;
    }
    /* atan(x) = 2 atan(x / (1 + sqrt(1 + x^2))): halving until the series is
     * short enough to be accurate in double. */
    int halvings = 0;
    while (x > 0.25) {
        x = x / (1.0 + sqrt(1.0 + x * x));
        halvings++;
    }
    double x2 = x * x;
    double term = x;
    double sum = 0.0;
    for (int k = 1; k < 40; k += 2) {
        sum += term / (double) k;
        term *= -x2;
    }
    for (int i = 0; i < halvings; i++) {
        sum *= 2.0;
    }
    if (inverted) {
        sum = 1.5707963267948966 - sum;
    }
    return negative ? -sum : sum;
}

double atan(double x)
{
    return atan_d(x);
}

double atan2(double y, double x)
{
    const double pi = 3.141592653589793;
    if (is_nan_d(x) || is_nan_d(y)) {
        return D_NAN;
    }
    if (x > 0.0) {
        return atan_d(y / x);
    }
    if (x < 0.0) {
        return y >= 0.0 ? atan_d(y / x) + pi : atan_d(y / x) - pi;
    }
    if (y > 0.0) {
        return pi * 0.5;
    }
    if (y < 0.0) {
        return -pi * 0.5;
    }
    return 0.0;
}
