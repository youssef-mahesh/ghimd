/*
 * The four libc functions Lexbor and litehtml call, written for a machine with
 * no libc.
 *
 * They are here rather than in Rust because a C compiler is free to emit calls
 * to memcpy and memset for a struct assignment, and a Rust implementation of
 * those would have to be `extern "C"` anyway. The maths functions live in
 * `libm.c` beside this file, where they are compared against the host's libm;
 * `nearbyint` stays here because it arrived with the flex layout and is only
 * ever rounding a ratio to a thousandth.
 */

#include <stddef.h>
#include <stdbool.h>

void *
memcpy(void *dst, const void *src, size_t count)
{
    unsigned char *to = dst;
    const unsigned char *from = src;
    for (size_t i = 0; i < count; i++) {
        to[i] = from[i];
    }
    return dst;
}

void *
memmove(void *dst, const void *src, size_t count)
{
    unsigned char *to = dst;
    const unsigned char *from = src;
    if (to < from) {
        for (size_t i = 0; i < count; i++) {
            to[i] = from[i];
        }
    } else {
        for (size_t i = count; i > 0; i--) {
            to[i - 1] = from[i - 1];
        }
    }
    return dst;
}

void *
memset(void *dst, int value, size_t count)
{
    unsigned char *to = dst;
    for (size_t i = 0; i < count; i++) {
        to[i] = (unsigned char) value;
    }
    return dst;
}

int
memcmp(const void *left, const void *right, size_t count)
{
    const unsigned char *a = left;
    const unsigned char *b = right;
    for (size_t i = 0; i < count; i++) {
        if (a[i] != b[i]) {
            return (int) a[i] - (int) b[i];
        }
    }
    return 0;
}

void *
memchr(const void *block, int value, size_t count)
{
    const unsigned char *bytes = block;
    for (size_t i = 0; i < count; i++) {
        if (bytes[i] == (unsigned char) value) {
            return (void *) &bytes[i];
        }
    }
    return NULL;
}

int
strncmp(const char *left, const char *right, size_t count)
{
    for (size_t i = 0; i < count; i++) {
        if (left[i] != right[i]) {
            return (int) (unsigned char) left[i] - (int) (unsigned char) right[i];
        }
        if (left[i] == '\0') {
            return 0;
        }
    }
    return 0;
}

size_t
strlen(const char *text)
{
    size_t length = 0;
    while (text[length] != '\0') {
        length++;
    }
    return length;
}

/* printf, as far as this system needs it: %s, %d, %u, %zu, %c and %%. A string
 * that is formatted here is a number being spelled out, and a format this
 * function does not know says so rather than printing nothing. */
int
vsnprintf(char *out, size_t size, const char *format, __builtin_va_list args)
{
    size_t at = 0;
    const char *cursor = format;

    while (*cursor != '\0') {
        if (*cursor != '%') {
            if (at + 1 < size) {
                out[at] = *cursor;
            }
            at++;
            cursor++;
            continue;
        }

        cursor++;
        char spec[8];
        size_t spec_at = 0;
        while (*cursor != '\0' && spec_at + 1 < sizeof(spec)) {
            spec[spec_at++] = *cursor;
            if (*cursor == 's' || *cursor == 'd' || *cursor == 'u' || *cursor == 'c'
                || *cursor == '%' || *cursor == 'x' || *cursor == 'X' || *cursor == 'f') {
                cursor++;
                break;
            }
            cursor++;
        }
        spec[spec_at] = '\0';

        const char *text = NULL;
        char digits[24];
        size_t length = 0;

        if (spec[spec_at - 1] == '%') {
            digits[0] = '%';
            text = digits;
            length = 1;
        } else if (spec[spec_at - 1] == 's') {
            text = __builtin_va_arg(args, const char *);
            if (text == NULL) {
                text = "(null)";
            }
            while (text[length] != '\0') {
                length++;
            }
        } else if (spec[spec_at - 1] == 'c') {
            digits[0] = (char) __builtin_va_arg(args, int);
            text = digits;
            length = 1;
        } else if (spec[spec_at - 1] == 'f') {
            /* A float, six decimals, which is what printf does and what
             * libstdc++'s std::to_string(float) asks for. Without it the
             * specifier fell through to the integer branch, read a double as an
             * int and printed the same garbage for every length: litehtml's
             * font cache keys on a hash that contains two of these, so every
             * font size collapsed onto the first font and a 66 px heading
             * painted at 16. */
            double value = __builtin_va_arg(args, double);
            bool negative = value < 0;
            if (negative) {
                value = -value;
            }
            unsigned long long whole = (unsigned long long) value;
            unsigned long long fraction =
                (unsigned long long) ((value - (double) whole) * 1000000.0 + 0.5);
            if (fraction >= 1000000ULL) {
                whole += 1;
                fraction -= 1000000ULL;
            }
            size_t at_digit = sizeof(digits);
            for (int place = 0; place < 6; place++) {
                digits[--at_digit] = (char) ('0' + (fraction % 10));
                fraction /= 10;
            }
            digits[--at_digit] = '.';
            if (whole == 0) {
                digits[--at_digit] = '0';
            }
            while (whole > 0) {
                digits[--at_digit] = (char) ('0' + (whole % 10));
                whole /= 10;
            }
            if (negative) {
                digits[--at_digit] = '-';
            }
            text = &digits[at_digit];
            length = sizeof(digits) - at_digit;
        } else if (spec[spec_at - 1] == 'x' || spec[spec_at - 1] == 'X') {
            /* Hex, with a zero-padded width: %02X is how a colour is spelled. */
            unsigned long long magnitude =
                (unsigned long long) __builtin_va_arg(args, unsigned int);
            const char *alphabet = (spec[spec_at - 1] == 'X')
                                       ? "0123456789ABCDEF" : "0123456789abcdef";
            size_t width = 0;
            for (size_t at_spec = 0; at_spec + 1 < spec_at; at_spec++) {
                if (spec[at_spec] >= '0' && spec[at_spec] <= '9') {
                    width = width * 10 + (size_t) (spec[at_spec] - '0');
                }
            }
            size_t at_digit = sizeof(digits);
            if (magnitude == 0) {
                digits[--at_digit] = '0';
            }
            while (magnitude > 0) {
                digits[--at_digit] = alphabet[magnitude % 16];
                magnitude /= 16;
            }
            while (sizeof(digits) - at_digit < width) {
                digits[--at_digit] = '0';
            }
            text = &digits[at_digit];
            length = sizeof(digits) - at_digit;
        } else {
            long long value;
            if (spec[spec_at - 1] == 'u') {
                value = (long long) __builtin_va_arg(args, unsigned long long);
            } else if (spec[spec_at - 2] == 'z') {
                value = (long long) __builtin_va_arg(args, size_t);
            } else {
                value = (long long) __builtin_va_arg(args, int);
            }
            bool negative = value < 0;
            unsigned long long magnitude = negative ? (unsigned long long) (-value)
                                                    : (unsigned long long) value;
            size_t at_digit = sizeof(digits);
            if (magnitude == 0) {
                digits[--at_digit] = '0';
            }
            while (magnitude > 0) {
                digits[--at_digit] = (char) ('0' + (magnitude % 10));
                magnitude /= 10;
            }
            if (negative) {
                digits[--at_digit] = '-';
            }
            text = &digits[at_digit];
            length = sizeof(digits) - at_digit;
        }

        for (size_t i = 0; i < length; i++) {
            if (at + 1 < size) {
                out[at] = text[i];
            }
            at++;
        }
    }

    if (size > 0) {
        out[at < size ? at : size - 1] = '\0';
    }
    return (int) at;
}

int
snprintf(char *out, size_t size, const char *format, ...)
{
    __builtin_va_list args;
    __builtin_va_start(args, format);
    int written = vsnprintf(out, size, format, args);
    __builtin_va_end(args);
    return written;
}

int
__snprintf_chk(char *out, size_t size, int flag, size_t object_size,
               const char *format, ...)
{
    (void) flag;
    (void) object_size;
    __builtin_va_list args;
    __builtin_va_start(args, format);
    int written = vsnprintf(out, size, format, args);
    __builtin_va_end(args);
    return written;
}

/* ---------------------------------------------------------------------------
 * The rest of libc, as gumbo asks for it. Gumbo is C and old, so its idea of a
 * platform is the 1990s one: strcmp, malloc, and the ctype table.
 */

extern void *ghimd_alloc(size_t size);

void *
malloc(size_t size)
{
    return ghimd_alloc(size);
}

void *
calloc(size_t num, size_t size)
{
    return ghimd_alloc(num * size);
}

void
free(void *block)
{
    (void) block;
}

void *
realloc(void *block, size_t size)
{
    (void) block;
    (void) size;
    return NULL;
}

char *
strcpy(char *to, const char *from)
{
    size_t at = 0;
    while (from[at] != '\0') {
        to[at] = from[at];
        at++;
    }
    to[at] = '\0';
    return to;
}

int
strcmp(const char *left, const char *right)
{
    size_t at = 0;
    while (left[at] != '\0' && left[at] == right[at]) {
        at++;
    }
    return (int) (unsigned char) left[at] - (int) (unsigned char) right[at];
}

static int
lower(int c)
{
    return (c >= 'A' && c <= 'Z') ? c + ('a' - 'A') : c;
}

int
strcasecmp(const char *left, const char *right)
{
    size_t at = 0;
    for (;;) {
        const int a = lower((unsigned char) left[at]);
        const int b = lower((unsigned char) right[at]);
        if (a != b) {
            return a - b;
        }
        if (a == 0) {
            return 0;
        }
        at++;
    }
}

/* The ctype table, in glibc's shape: 384 unsigned shorts, indexed from -128, so
 * a caller that does table[c + 128] finds ASCII where it expects it. The bits
 * are glibc's: upper 0, lower 1, alpha 2, digit 3, xdigit 4, space 5, print 6,
 * graph 7, blank 8, cntrl 9, punct 10, alnum 11. */
static unsigned short ctype_table[384];
static unsigned short *ctype_pointer = &ctype_table[128];
static int ctype_ready = 0;

static void
build_ctype(void)
{
    /* glibc's encoding, not a plain bit per class: _ISbit(bit) is
     * (bit < 8 ? (1 << bit) << 8 : (1 << bit) >> 8), so upper is 0x0100 and
     * blank is 0x0001. Getting this wrong is not a cosmetic bug - isalpha() and
     * isdigit() then answer no for letters and digits, and a CSS tokeniser that
     * cannot see a digit reads a number as an identifier. The first version of
     * this table used the plain bits and a stylesheet that says "13px" came out
     * of the parser as a font of 12800. */
    const unsigned short upper = 0x0100;
    const unsigned short lower_bit = 0x0200;
    const unsigned short alpha = 0x0400;
    const unsigned short digit = 0x0800;
    const unsigned short xdigit = 0x1000;
    const unsigned short space = 0x2000;
    const unsigned short print = 0x4000;
    const unsigned short graph = 0x8000;
    const unsigned short blank = 0x0001;
    const unsigned short cntrl = 0x0002;
    const unsigned short punct = 0x0004;
    const unsigned short alnum = 0x0008;

    for (int c = 0; c < 128; c++) {
        unsigned short bits = 0;
        if (c >= 'A' && c <= 'Z') {
            bits |= upper | alpha | alnum | xdigit | print | graph;
        } else if (c >= 'a' && c <= 'z') {
            bits |= lower_bit | alpha | alnum | xdigit | print | graph;
        } else if (c >= '0' && c <= '9') {
            bits |= digit | alnum | xdigit | print | graph;
        } else if (c == ' ') {
            bits |= space | blank | print;
        } else if (c == '\t') {
            bits |= space | blank | cntrl;
        } else if (c == '\n' || c == '\v' || c == '\f' || c == '\r') {
            bits |= space | cntrl;
        } else if (c < 32 || c == 127) {
            bits |= cntrl;
        } else {
            bits |= punct | print | graph;
        }
        ctype_table[c + 128] = bits;
    }
    ctype_ready = 1;
}

const unsigned short **
__ctype_b_loc(void)
{
    if (!ctype_ready) {
        build_ctype();
    }
    return (const unsigned short **) &ctype_pointer;
}

int
__vsnprintf_chk(char *out, size_t size, int flag, size_t object_size, const char *format,
                __builtin_va_list args)
{
    (void) flag;
    (void) object_size;
    return vsnprintf(out, size, format, args);
}

int
strncasecmp(const char *left, const char *right, size_t count)
{
    for (size_t at = 0; at < count; at++) {
        const int a = lower((unsigned char) left[at]);
        const int b = lower((unsigned char) right[at]);
        if (a != b) {
            return a - b;
        }
        if (a == 0) {
            return 0;
        }
    }
    return 0;
}

static const unsigned short tolower_table[384] = {
    [128 + 'A'] = 'a', [128 + 'B'] = 'b', [128 + 'C'] = 'c', [128 + 'D'] = 'd',
    [128 + 'E'] = 'e', [128 + 'F'] = 'f', [128 + 'G'] = 'g', [128 + 'H'] = 'h',
    [128 + 'I'] = 'i', [128 + 'J'] = 'j', [128 + 'K'] = 'k', [128 + 'L'] = 'l',
    [128 + 'M'] = 'm', [128 + 'N'] = 'n', [128 + 'O'] = 'o', [128 + 'P'] = 'p',
    [128 + 'Q'] = 'q', [128 + 'R'] = 'r', [128 + 'S'] = 's', [128 + 'T'] = 't',
    [128 + 'U'] = 'u', [128 + 'V'] = 'v', [128 + 'W'] = 'w', [128 + 'X'] = 'x',
    [128 + 'Y'] = 'y', [128 + 'Z'] = 'z',
};

const unsigned short **
__ctype_tolower_loc(void)
{
    static const unsigned short *pointer = &tolower_table[128];
    return &pointer;
}

int
__printf_chk(int flag, const char *format, ...)
{
    /* There is nowhere for a printf to go on this machine, so a format string
     * that reaches here says so instead of printing into the void. */
    (void) flag;
    (void) format;
    return 0;
}

double
nearbyint(double value)
{
    /* Round half to even, which is what the C standard asks for and what the
     * only caller (a length being turned into a pixel count) expects. */
    const double floor_value = (double) (long long) value;
    const double fraction = value - floor_value;
    if (fraction > 0.5) {
        return floor_value + 1.0;
    }
    if (fraction < -0.5) {
        return floor_value - 1.0;
    }
    if (fraction == 0.5 || fraction == -0.5) {
        const long long whole = (long long) floor_value;
        return (whole % 2 == 0) ? floor_value : floor_value + (fraction > 0 ? 1.0 : -1.0);
    }
    return floor_value;
}

/* The fortified variants: the vendored C is compiled against the host's glibc
 * headers, which rewrite memcpy into __memcpy_chk when the compiler was built
 * with _FORTIFY_SOURCE. The check is a length comparison this program's
 * callers already satisfy; there is no way to fail it here, so it is a memcpy
 * with the extra argument dropped. */
void *
__memcpy_chk(void *dst, const void *src, size_t count, size_t dst_size)
{
    (void) dst_size;
    return memcpy(dst, src, count);
}

void *
__memset_chk(void *dst, int value, size_t count, size_t dst_size)
{
    (void) dst_size;
    return memset(dst, value, count);
}

/* Shell sort: libwebp's palette code sorts a few hundred entries and asks for
 * qsort. Shell sort is O(n log^2 n) with no allocation and no recursion, which
 * is what a freestanding sort should be. */
void
qsort(void *base, size_t count, size_t size, int (*compare)(const void *, const void *))
{
    unsigned char *bytes = (unsigned char *) base;
    size_t gap = count / 2;
    while (gap > 0) {
        for (size_t i = gap; i < count; i++) {
            size_t j = i;
            while (j >= gap) {
                unsigned char *a = bytes + (j - gap) * size;
                unsigned char *b = bytes + j * size;
                if (compare(a, b) <= 0) {
                    break;
                }
                for (size_t k = 0; k < size; k++) {
                    unsigned char temporary = a[k];
                    a[k] = b[k];
                    b[k] = temporary;
                }
                j -= gap;
            }
        }
        gap /= 2;
    }
}

int
abs(int value)
{
    return value < 0 ? -value : value;
}

int
isspace(int c)
{
    return c == ' ' || c == '\t' || c == '\n' || c == '\v' || c == '\f' || c == '\r';
}
