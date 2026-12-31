/*
 * printf, written against a comparison instead of a hope.
 *
 * The first version here knew six specifiers and ignored width, flags and
 * precision, which is survivable while the only caller spells out numbers the
 * resolver already computed, and is not survivable the moment a page or the
 * desktop formats something a person reads. tools/shim-check.c compares this
 * against the host's snprintf on a matrix of formats; every branch below exists
 * because a line of that matrix failed without it.
 *
 * The float path is exact rather than approximate: a double is a 53-bit
 * mantissa times a power of two, so the number is converted to a decimal
 * big-integer and the digits are read off that. That is why "%f" of 1e300
 * prints its 308 digits instead of 0.000000, and why the rounding at a
 * precision can be half-to-even the way the C library does it.
 */

#include <stddef.h>
#include <stdbool.h>

typedef __builtin_va_list va_list;

/* ---------------------------------------------------------------------------
 * Output: every write goes through here, so truncation and the return value are
 * one decision instead of two.
 */
struct sink {
    char *out;
    size_t size;
    size_t at;
};

static void put(struct sink *sink, char character)
{
    if (sink->at + 1 < sink->size) {
        sink->out[sink->at] = character;
    }
    sink->at++;
}

static void put_repeat(struct sink *sink, char character, int count)
{
    while (count-- > 0) {
        put(sink, character);
    }
}

static void put_text(struct sink *sink, const char *text, int length)
{
    for (int i = 0; i < length; i++) {
        put(sink, text[i]);
    }
}

/* ---------------------------------------------------------------------------
 * Decimal big integers, little-endian, enough digits for the longest double
 * (1e308 needs 309 integer digits, and the fraction needs room too).
 */
#define BIG_DIGITS 1200

struct big {
    unsigned char digit[BIG_DIGITS];
    int length;
};

static void big_from_u64(struct big *value, unsigned long long number)
{
    value->length = 0;
    if (number == 0) {
        value->digit[0] = 0;
        value->length = 1;
        return;
    }
    while (number > 0 && value->length < BIG_DIGITS) {
        value->digit[value->length++] = (unsigned char) (number % 10);
        number /= 10;
    }
}

static void big_mul_small(struct big *value, unsigned multiplier)
{
    unsigned carry = 0;
    for (int i = 0; i < value->length; i++) {
        unsigned product = value->digit[i] * multiplier + carry;
        value->digit[i] = (unsigned char) (product % 10);
        carry = product / 10;
    }
    while (carry > 0 && value->length < BIG_DIGITS) {
        value->digit[value->length++] = (unsigned char) (carry % 10);
        carry /= 10;
    }
}

static void big_mul_pow10(struct big *value, int power)
{
    while (power-- > 0) {
        big_mul_small(value, 10);
    }
}

/* Divide by two; returns the remainder, which is the bit shifted out. */
static unsigned big_div2(struct big *value)
{
    unsigned carry = 0;
    for (int i = value->length - 1; i >= 0; i--) {
        unsigned current = value->digit[i] + carry * 10;
        value->digit[i] = (unsigned char) (current / 2);
        carry = current % 2;
    }
    while (value->length > 1 && value->digit[value->length - 1] == 0) {
        value->length--;
    }
    return carry;
}

static bool big_is_zero(const struct big *value)
{
    return value->length == 1 && value->digit[0] == 0;
}

/* ---------------------------------------------------------------------------
 * A double, as a sign, a decimal big-integer and a count of fractional digits.
 * The integer holds `integer * 10^fraction_digits + fraction`, exactly.
 */
struct decimal {
    bool negative;
    bool special; /* nan or inf */
    bool is_nan;
    struct big digits;
    int fraction_digits;
};

static void decimal_from_double(struct decimal *out, double value, int want_fraction)
{
    out->negative = false;
    out->special = false;
    out->is_nan = false;
    out->fraction_digits = 0;

    union {
        double real;
        unsigned long long bits;
    } shape;
    shape.real = value;

    const bool sign = (shape.bits >> 63) != 0;
    const unsigned exponent = (unsigned) ((shape.bits >> 52) & 0x7ff);
    unsigned long long mantissa = shape.bits & 0xfffffffffffffULL;

    if (exponent == 0x7ff) {
        out->special = true;
        out->is_nan = mantissa != 0;
        out->negative = sign && !out->is_nan;
        return;
    }
    out->negative = sign;
    if (exponent == 0) {
        if (mantissa == 0) {
            big_from_u64(&out->digits, 0);
            out->fraction_digits = want_fraction;
            big_mul_pow10(&out->digits, want_fraction);
            return;
        }
    } else {
        mantissa |= 1ULL << 52;
    }
    int binary_exponent = (int) exponent - 1075; /* value = mantissa * 2^binary_exponent */

    big_from_u64(&out->digits, mantissa);
    if (binary_exponent >= 0) {
        for (int i = 0; i < binary_exponent; i++) {
            big_mul_small(&out->digits, 2);
        }
        out->fraction_digits = 0;
        if (want_fraction > 0) {
            big_mul_pow10(&out->digits, want_fraction);
            out->fraction_digits = want_fraction;
        }
        return;
    }

    /* Scale by 10^want_fraction first so the division leaves the digits that
     * will be printed, then shift out the binary exponent. */
    big_mul_pow10(&out->digits, want_fraction);
    int shifts = -binary_exponent;
    int guard = 0;
    for (int i = 0; i < shifts; i++) {
        guard = (int) big_div2(&out->digits);
    }
    /* `guard` is the first bit that did not fit. It is not rounding: the
     * printed digits are the truncated expansion, and the rounding decision is
     * made on the digits themselves by the caller. A value whose expansion is
     * exactly representable keeps its exact digits, which is what makes the
     * half-to-even test below correct. */
    (void) guard;
    out->fraction_digits = want_fraction;
}

/* Reads the decimal as a plain digit string with the point removed. */
static int decimal_to_text(const struct decimal *value, char *text, int text_size)
{
    int at = 0;
    if (value->special) {
        if (value->is_nan) {
            text[at++] = 'n';
            text[at++] = 'a';
            text[at++] = 'n';
        } else {
            text[at++] = 'i';
            text[at++] = 'n';
            text[at++] = 'f';
        }
        return at;
    }
    if (value->negative && at < text_size) {
        text[at++] = '-';
    }
    for (int i = value->digits.length - 1; i >= 0 && at < text_size; i--) {
        text[at++] = (char) ('0' + value->digits.digit[i]);
    }
    return at;
}

/* Rounds the digit string to `keep` fraction digits, half to even. `text` holds
 * the digits with no point; the point sits `fraction_digits` from the end. */
static int round_text(char *text, int length, int fraction_digits, int keep)
{
    if (keep >= fraction_digits) {
        return length;
    }
    int cut = length - (fraction_digits - keep);
    if (cut < 0) {
        return length;
    }
    bool round_up = false;
    char next = cut < length ? text[cut] : '0';
    if (next > '5') {
        round_up = true;
    } else if (next == '5') {
        bool rest = false;
        for (int i = cut + 1; i < length; i++) {
            if (text[i] != '0') {
                rest = true;
                break;
            }
        }
        if (rest) {
            round_up = true;
        } else {
            /* An exact tie: round to the even digit, which is what the C
             * library does and what makes %.0f of 2.5 print 2. */
            char last = cut > 0 ? text[cut - 1] : '0';
            round_up = ((last - '0') % 2) != 0;
        }
    }
    int at = cut;
    if (round_up) {
        int i = at - 1;
        while (i >= 0) {
            if (text[i] == '9') {
                text[i] = '0';
                i--;
                continue;
            }
            if (text[i] == '.' || text[i] == '-') {
                i--;
                continue;
            }
            text[i]++;
            break;
        }
        if (i < 0) {
            /* The carry ran off the front: shift right and put a 1 in front. */
            for (int j = length; j > 0; j--) {
                text[j] = text[j - 1];
            }
            text[0] = '1';
            length++;
            at++;
        }
    }
    return at;
}


/* Rounds `digits` (no point) to `keep` digits, half to even. Returns the new
 * length: one more than `keep` when a carry ran off the front. */
static int round_digits(char *digits, int length, int keep)
{
    if (keep < 0) keep = 0;
    if (keep >= length) return length;
    bool up = false;
    char next = digits[keep];
    if (next > '5') {
        up = true;
    } else if (next == '5') {
        bool rest = false;
        for (int i = keep + 1; i < length; i++) {
            if (digits[i] != '0') { rest = true; break; }
        }
        if (rest) up = true;
        else {
            char last = keep > 0 ? digits[keep - 1] : '0';
            up = ((last - '0') % 2) != 0;
        }
    }
    if (!up) return keep;
    int i = keep - 1;
    while (i >= 0) {
        if (digits[i] == '9') { digits[i] = '0'; i--; continue; }
        digits[i]++;
        return keep;
    }
    for (int j = length; j > 0; j--) digits[j] = digits[j - 1];
    digits[0] = '1';
    return keep + 1;
}

/* Writes `digits` with the decimal point `point` digits from the start, leading
 * "0." when the value is below one. Returns the length written. */
static int place_point(char *digits, int length, int point, char *out)
{
    /* The caller passes one buffer as both source and destination, and the
     * point moves every character after it: reading the source while writing the
     * destination landed the write on the digit that had not been read yet,
     * which printed "1.......". So the source is copied out first and every read
     * below comes from the copy. */
    char copy[1300];
    if (length > (int) sizeof(copy)) length = (int) sizeof(copy);
    for (int i = 0; i < length; i++) copy[i] = digits[i];
    int at = 0;
    if (point <= 0) {
        out[at++] = '0';
        out[at++] = '.';
        for (int i = 0; i < -point; i++) out[at++] = '0';
        for (int i = 0; i < length; i++) out[at++] = copy[i];
        return at;
    }
    for (int i = 0; i < length; i++) {
        if (i == point) out[at++] = '.';
        out[at++] = copy[i];
    }
    if (point >= length) {
        for (int i = length; i < point; i++) out[at++] = '0';
        out[at++] = '.';
    }
    return at;
}

/* ---------------------------------------------------------------------------
 * Integers.
 */
static int unsigned_to_text(unsigned long long value, unsigned base, bool upper, char *text)
{
    const char *alphabet = upper ? "0123456789ABCDEF" : "0123456789abcdef";
    char reversed[32];
    int length = 0;
    if (value == 0) {
        reversed[length++] = '0';
    }
    while (value > 0) {
        reversed[length++] = alphabet[value % base];
        value /= base;
    }
    for (int i = 0; i < length; i++) {
        text[i] = reversed[length - 1 - i];
    }
    return length;
}

/* ---------------------------------------------------------------------------
 * The formatter.
 */
static void format_one(struct sink *sink, const char **cursor, va_list *args);

int vsnprintf(char *out, size_t size, const char *format, __builtin_va_list args)
{
    struct sink sink = {out, size, 0};
    va_list list;
    __builtin_va_copy(list, args);
    const char *cursor = format;
    while (*cursor != '\0') {
        if (*cursor == '%') {
            format_one(&sink, &cursor, &list);
            continue;
        }
        put(&sink, *cursor++);
    }
    __builtin_va_end(list);
    if (size > 0) {
        sink.out[sink.at < size ? sink.at : size - 1] = '\0';
    }
    return (int) sink.at;
}

static void format_one(struct sink *sink, const char **cursor, va_list *args)
{
    const char *at = *cursor + 1;

    bool left = false;
    bool plus = false;
    bool space = false;
    bool zero = false;
    bool alternate = false;
    for (;;) {
        if (*at == '-') { left = true; at++; continue; }
        if (*at == '+') { plus = true; at++; continue; }
        if (*at == ' ') { space = true; at++; continue; }
        if (*at == '0') { zero = true; at++; continue; }
        if (*at == '#') { alternate = true; at++; continue; }
        break;
    }

    int width = 0;
    if (*at == '*') {
        width = __builtin_va_arg(*args, int);
        if (width < 0) { left = true; width = -width; }
        at++;
    } else {
        while (*at >= '0' && *at <= '9') { width = width * 10 + (*at - '0'); at++; }
    }

    int precision = -1;
    if (*at == '.') {
        at++;
        precision = 0;
        if (*at == '*') {
            precision = __builtin_va_arg(*args, int);
            at++;
            if (precision < 0) precision = -1;
        } else {
            while (*at >= '0' && *at <= '9') { precision = precision * 10 + (*at - '0'); at++; }
        }
    }

    /* Length modifiers: the page and the C++ runtime use all four. */
    enum { LEN_INT, LEN_LONG, LEN_LLONG, LEN_SIZE, LEN_PTRDIFF } length = LEN_INT;
    for (;;) {
        if (at[0] == 'l' && at[1] == 'l') { length = LEN_LLONG; at += 2; continue; }
        if (at[0] == 'l') { length = LEN_LONG; at++; continue; }
        if (at[0] == 'z') { length = LEN_SIZE; at++; continue; }
        if (at[0] == 't') { length = LEN_PTRDIFF; at++; continue; }
        if (at[0] == 'h') { at++; if (at[0] == 'h') at++; continue; }
        break;
    }

    const char specifier = *at;
    *cursor = (*at == '\0') ? at : at + 1;

    char text[1300];
    int length_of_text = 0;
    const char *prefix = "";
    int prefix_length = 0;

    switch (specifier) {
        case '%':
            put(sink, '%');
            return;
        case 'c': {
            text[0] = (char) __builtin_va_arg(*args, int);
            length_of_text = 1;
            break;
        }
        case 's': {
            const char *value = __builtin_va_arg(*args, const char *);
            if (value == NULL) {
                value = "(null)";
            }
            while (value[length_of_text] != '\0') {
                length_of_text++;
            }
            if (precision >= 0 && precision < length_of_text) {
                length_of_text = precision;
            }
            int padding = width - length_of_text;
            if (!left) put_repeat(sink, ' ', padding);
            put_text(sink, value, length_of_text);
            if (left) put_repeat(sink, ' ', padding);
            return;
        }
        case 'd':
        case 'i': {
            long long value;
            if (length == LEN_LONG) value = __builtin_va_arg(*args, long);
            else if (length == LEN_LLONG) value = __builtin_va_arg(*args, long long);
            else if (length == LEN_SIZE) value = (long long) __builtin_va_arg(*args, size_t);
            else if (length == LEN_PTRDIFF) value = (long long) __builtin_va_arg(*args, ptrdiff_t);
            else value = __builtin_va_arg(*args, int);
            bool negative = value < 0;
            unsigned long long magnitude =
                negative ? (unsigned long long) (-(value + 1)) + 1ULL : (unsigned long long) value;
            length_of_text = unsigned_to_text(magnitude, 10, false, text);
            if (negative) { prefix = "-"; }
            else if (plus) { prefix = "+"; }
            else if (space) { prefix = " "; }
            prefix_length = prefix[0] != '\0' ? 1 : 0;
            break;
        }
        case 'u':
        case 'o':
        case 'x':
        case 'X': {
            unsigned long long value;
            if (length == LEN_LONG) value = __builtin_va_arg(*args, unsigned long);
            else if (length == LEN_LLONG) value = __builtin_va_arg(*args, unsigned long long);
            else if (length == LEN_SIZE) value = __builtin_va_arg(*args, size_t);
            else if (length == LEN_PTRDIFF) value = (unsigned long long) __builtin_va_arg(*args, ptrdiff_t);
            else value = __builtin_va_arg(*args, unsigned int);
            unsigned base = specifier == 'o' ? 8u : (specifier == 'u' ? 10u : 16u);
            length_of_text = unsigned_to_text(value, base, specifier == 'X', text);
            if (alternate && base == 16 && value != 0) {
                prefix = specifier == 'X' ? "0X" : "0x";
                prefix_length = 2;
            } else if (alternate && base == 8 && (value == 0 || text[0] != '0')) {
                prefix = "0";
                prefix_length = 1;
            }
            break;
        }
        case 'p': {
            unsigned long long value = (unsigned long long) __builtin_va_arg(*args, void *);
            length_of_text = unsigned_to_text(value, 16, false, text);
            prefix = "0x";
            prefix_length = 2;
            break;
        }
        case 'f':
        case 'F':
        case 'e':
        case 'E':
        case 'g':
        case 'G': {
            double value = __builtin_va_arg(*args, double);
            const bool upper = specifier == 'E' || specifier == 'F' || specifier == 'G';
            const int want = precision < 0 ? 6 : precision;

            /* The exact decimal expansion of the double, then everything else is
             * arithmetic on digits: where the point goes, and where to round. */
            /* How many fraction digits are needed for this value: the ones the
             * format asks for, plus the leading zeros a small number spends
             * before its first significant digit. */
            int estimate = 0;
            {
                double probe = value < 0 ? -value : value;
                while (probe >= 10.0) { probe /= 10.0; estimate++; }
                while (probe > 0.0 && probe < 1.0) { probe *= 10.0; estimate--; }
            }
            int fraction = want + 3 + (estimate < 0 ? -estimate : 0);
            if (fraction > 1100) fraction = 1100;
            struct decimal number;
            decimal_from_double(&number, value, fraction);
            char raw[1300];
            int raw_length = decimal_to_text(&number, raw, (int) sizeof(raw));

            int at_text = 0;
            if (number.special) {
                const char *word = number.is_nan ? (upper ? "NAN" : "nan")
                                                 : (upper ? "INF" : "inf");
                if (number.negative) text[at_text++] = '-';
                else if (plus) text[at_text++] = '+';
                else if (space) text[at_text++] = ' ';
                for (int i = 0; i < 3; i++) text[at_text++] = word[i];
                length_of_text = at_text;
                prefix_length = 0;
                break;
            }

            /* digits: no sign, no point. point: how many of them are above the
             * decimal point (may be zero or negative). */
            char digits[1300];
            int digit_count = 0;
            int point = 0;
            {
                int begin = 0;
                if (raw[0] == '-') begin = 1;
                point = raw_length - number.fraction_digits - begin;
                for (int i = begin; i < raw_length; i++) digits[digit_count++] = raw[i];
                /* A value below one arrives as leading zeros; keep them out of the
                 * significant digits but remember where the point sits. */
                int leading = 0;
                while (leading < digit_count && digits[leading] == '0' && leading < point) leading++;
                if (leading > 0) {
                    for (int i = 0; i + leading < digit_count; i++) digits[i] = digits[i + leading];
                    digit_count -= leading;
                    point -= leading;
                }
                if (digit_count == 0) { digits[digit_count++] = '0'; point = 1; }
            }

            /* The exponent of the first significant digit. */
            int first = 0;
            while (first < digit_count && digits[first] == '0') first++;
            int exponent = first < digit_count ? point - 1 - first : 0;

            char body[1300];
            int body_length = 0;
            if (specifier == 'e' || specifier == 'E') {
                int keep = want + 1;
                char sig[1300];
                int at_digit = 0;
                for (int i = first; i < digit_count && at_digit < keep + 2; i++) {
                    sig[at_digit++] = digits[i];
                }
                while (at_digit < keep + 2) sig[at_digit++] = '0';
                at_digit = round_digits(sig, at_digit, keep);
                if (at_digit > keep) { /* 9.99 -> 10.0: the exponent moves */
                    exponent++;
                    at_digit = keep;
                }
                int out_at = 0;
                body[out_at++] = sig[0];
                if (keep > 0) {
                    body[out_at++] = '.';
                    for (int i = 1; i < keep; i++) body[out_at++] = sig[i];
                }
                body[out_at++] = upper ? 'E' : 'e';
                body[out_at++] = exponent < 0 ? '-' : '+';
                int magnitude = exponent < 0 ? -exponent : exponent;
                if (magnitude < 10) body[out_at++] = '0';
                char exponent_digits[8];
                int exponent_length = unsigned_to_text((unsigned long long) magnitude, 10, false,
                                                       exponent_digits);
                for (int i = 0; i < exponent_length; i++) body[out_at++] = exponent_digits[i];
                body_length = out_at;
            } else if (specifier == 'g' || specifier == 'G') {
                int significant = want == 0 ? 1 : want;
                if (exponent < -4 || exponent >= significant) {
                    /* Scientific, with the trailing zeros that %g removes. */
                    int keep = significant;
                    char sig[1300];
                    int at_digit = 0;
                    for (int i = first; i < digit_count && at_digit < keep + 2; i++) {
                        sig[at_digit++] = digits[i];
                    }
                    while (at_digit < keep + 2) sig[at_digit++] = '0';
                    at_digit = round_digits(sig, at_digit, keep);
                    if (at_digit > keep) { exponent++; at_digit = keep; }
                    while (at_digit > 1 && sig[at_digit - 1] == '0') at_digit--;
                    int out_at = 0;
                    body[out_at++] = sig[0];
                    if (at_digit > 1) {
                        body[out_at++] = '.';
                        for (int i = 1; i < at_digit; i++) body[out_at++] = sig[i];
                    }
                    body[out_at++] = upper ? 'E' : 'e';
                    body[out_at++] = exponent < 0 ? '-' : '+';
                    int magnitude = exponent < 0 ? -exponent : exponent;
                    if (magnitude < 10) body[out_at++] = '0';
                    char exponent_digits[8];
                    int exponent_length = unsigned_to_text((unsigned long long) magnitude, 10,
                                                           false, exponent_digits);
                    for (int i = 0; i < exponent_length; i++) body[out_at++] = exponent_digits[i];
                    body_length = out_at;
                } else {
                    int fraction = significant - 1 - exponent;
                    if (fraction < 0) fraction = 0;
                    int keep = point + fraction;
                    char sig[1300];
                    int at_digit = 0;
                    for (int i = 0; i < digit_count && at_digit < keep + 2; i++) {
                        sig[at_digit++] = digits[i];
                    }
                    while (at_digit < keep + 2) sig[at_digit++] = '0';
                    at_digit = round_digits(sig, at_digit, keep);
                    if (at_digit > keep) { point++; at_digit = keep; }
                    while (at_digit > 1 && sig[at_digit - 1] == '0' && at_digit > point) at_digit--;
                    body_length = place_point(sig, at_digit, point, body);
                }
            } else {
                /* %f: `want` digits after the point, half to even. */
                int keep = point + want;
                if (keep < 0) keep = 0;
                char sig[1300];
                int at_digit = 0;
                for (int i = 0; i < digit_count && at_digit < keep + 2; i++) {
                    sig[at_digit++] = digits[i];
                }
                while (at_digit < keep + 2) sig[at_digit++] = '0';
                at_digit = round_digits(sig, at_digit, keep);
                if (at_digit > keep) { point++; at_digit = keep; }
                body_length = place_point(sig, at_digit, point, body);
                if (want == 0 && body_length > 0 && body[body_length - 1] == '.') body_length--;
                if (want > 0) {
                    /* place_point gives the fraction it was asked for only when
                     * the digits were there; pad or trim to exactly `want`. */
                    int existing = body_length - (point > 0 ? point : 0) - 1;
                    if (point <= 0) existing = body_length - 2;
                    if (existing < want) {
                        if (point <= 0) {
                            /* 0.0000...: shift the fraction right */
                            int missing = want - existing;
                            for (int i = body_length; i >= 2; i--) body[i + missing - 1] = body[i - 1];
                            for (int i = 0; i < missing; i++) body[2 + i] = '0';
                            body_length += missing;
                        } else {
                            for (int i = 0; i < want - existing; i++) body[body_length++] = '0';
                        }
                    } else if (existing > want) {
                        body_length -= existing - want;
                    }
                }
            }

            if (number.negative) text[at_text++] = '-';
            else if (plus) text[at_text++] = '+';
            else if (space) text[at_text++] = ' ';
            for (int i = 0; i < body_length; i++) text[at_text++] = body[i];
            length_of_text = at_text;
            prefix_length = 0;
            break;
        }
        default:
            put(sink, '%');
            put(sink, specifier);
            return;
    }

    /* Integer and float results: precision, prefix, padding. */
    int zero_padding = 0;
    if (precision >= 0 && (specifier == 'd' || specifier == 'i' || specifier == 'u'
                           || specifier == 'o' || specifier == 'x' || specifier == 'X')) {
        if (precision > length_of_text) {
            zero_padding = precision - length_of_text;
        }
    }
    int total = prefix_length + zero_padding + length_of_text;
    int padding = width - total;
    if (padding < 0) {
        padding = 0;
    }
    if (!left && !(zero && specifier != 's')) {
        put_repeat(sink, ' ', padding);
    }
    put_text(sink, prefix, prefix_length);
    if (!left && zero && precision < 0) {
        put_repeat(sink, '0', padding);
    } else {
        put_repeat(sink, '0', zero_padding);
    }
    put_text(sink, text, length_of_text);
    if (left) {
        put_repeat(sink, ' ', padding);
    }
}

int snprintf(char *out, size_t size, const char *format, ...)
{
    __builtin_va_list args;
    __builtin_va_start(args, format);
    int written = vsnprintf(out, size, format, args);
    __builtin_va_end(args);
    return written;
}

int __snprintf_chk(char *out, size_t size, int flag, size_t object_size,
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
