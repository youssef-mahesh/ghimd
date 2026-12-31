/* Compare the port's libc against the host's, at workloads at least as big as
 * the ones the page puts on them.
 *
 * A function we provide instead of a library one is only as good as the
 * comparison that says so. Four of these were wrong in one day: pow returned
 * its base, to_string lost its fraction, qsort mis-ordered, and the red-black
 * tree under std::map broke. tools/libm-check.c compares the maths; this
 * compares the rest of port/shim.c - the mem and str families, the formatter,
 * and the sort - against glibc on the same inputs.
 *
 * Build and run (host, not the target):
 *   gcc -O2 -o /tmp/shim-check tools/shim-check.c && /tmp/shim-check
 *
 * The port's functions are renamed before the file is included, so both
 * implementations are in the same program and every call can be made twice.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

#define memcpy sh_memcpy
#define memmove sh_memmove
#define memset sh_memset
#define memcmp sh_memcmp
#define memchr sh_memchr
#define strncmp sh_strncmp
#define strlen sh_strlen
#define vsnprintf sh_vsnprintf
#define snprintf sh_snprintf
#define __snprintf_chk sh___snprintf_chk
#define malloc sh_malloc
#define calloc sh_calloc
#define free sh_free
#define realloc sh_realloc
#define strcpy sh_strcpy
#define strcmp sh_strcmp
#define lower sh_lower
#define strcasecmp sh_strcasecmp
#define build_ctype sh_build_ctype
#define __ctype_b_loc sh___ctype_b_loc
#define __vsnprintf_chk sh___vsnprintf_chk
#define strncasecmp sh_strncasecmp
#define __ctype_tolower_loc sh___ctype_tolower_loc
#define __printf_chk sh___printf_chk
#define nearbyint sh_nearbyint
#define __memcpy_chk sh___memcpy_chk
#define __memset_chk sh___memset_chk
#define qsort sh_qsort
#define abs sh_abs

#include "../prog/browser/port/shim.c"
/* printf is its own file now: it is large enough to be worth one, and the
 * comparison below is the reason it exists. */
#include "../prog/browser/port/format.c"

#undef memcpy
#undef memmove
#undef memset
#undef memcmp
#undef memchr
#undef strncmp
#undef strlen
#undef vsnprintf
#undef snprintf
#undef malloc
#undef calloc
#undef free
#undef realloc
#undef strcpy
#undef strcmp
#undef strcasecmp
#undef strncasecmp
#undef qsort
#undef abs

/* The port allocates out of the kernel's arena; the comparison allocates out
 * of the host's heap, because the question here is the interface, not the
 * arena. */
void *ghimd_alloc(size_t size) { return malloc(size); }

static int failures;
static int checks;

static void fail(const char *what, long a, long b)
{
    failures++;
    if (failures < 25) {
        printf("FAIL %s: ours %ld host %ld\n", what, a, b);
    }
}

/* xorshift, so a failing case is reproducible from the seed printed at the end */
static uint32_t state = 0x2545f491u;
static uint32_t next_random(void)
{
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;
    return state;
}

static void compare_memory(void)
{
    static unsigned char a[8192], b[8192], c[8192], d[8192];
    for (int round = 0; round < 400; round++) {
        size_t size = next_random() % sizeof(a);
        for (size_t i = 0; i < sizeof(a); i++) {
            a[i] = (unsigned char) next_random();
            b[i] = (unsigned char) next_random();
        }
        /* memcpy, then compare with the host's on the same bytes */
        memcpy(c, a, size);
        memcpy(d, a, size);
        checks++;
        if (memcmp(c, d, size) != 0) fail("memcpy bytes", round, 0);
        checks++;
        if (sh_memcpy(c, a, size) != c) fail("memcpy returns dst", round, 0);

        /* memmove, including the overlapping cases that separate it from memcpy */
        size_t offset = next_random() % 64;
        if (offset < size) {
            memcpy(c, a, size);
            memcpy(d, a, size);
            memmove(c + offset, c, size - offset);
            sh_memmove(d + offset, d, size - offset);
            checks++;
            if (memcmp(c, d, size) != 0) fail("memmove overlap forward", (long) offset, 0);
            memcpy(c, a, size);
            memcpy(d, a, size);
            memmove(c, c + offset, size - offset);
            sh_memmove(d, d + offset, size - offset);
            checks++;
            if (memcmp(c, d, size) != 0) fail("memmove overlap backward", (long) offset, 0);
        }

        /* memset and memcmp over every byte value */
        int value = (int) (next_random() & 0xff);
        memset(c, value, size);
        sh_memset(d, value, size);
        checks++;
        if (memcmp(c, d, size) != 0) fail("memset", value, 0);

        int host_order = memcmp(a, b, size);
        int our_order = sh_memcmp(a, b, size);
        checks++;
        if ((host_order < 0) != (our_order < 0) || (host_order > 0) != (our_order > 0)) {
            fail("memcmp sign", host_order, our_order);
        }

        if (size > 0) {
            unsigned char needle = a[next_random() % size];
            const unsigned char *found_host = memchr(a, needle, size);
            const unsigned char *found_ours = sh_memchr(a, needle, size);
            checks++;
            if ((found_host == NULL) != (found_ours == NULL)
                || (found_host != NULL && found_host - a != found_ours - a)) {
                fail("memchr position", found_host ? (long) (found_host - a) : -1,
                     found_ours ? (long) (found_ours - a) : -1);
            }
        }
    }
}

static void compare_strings(void)
{
    static char left[512], right[512];
    const char *alphabet = "abcABC 019_-";
    for (int round = 0; round < 3000; round++) {
        size_t left_length = next_random() % 64;
        size_t right_length = next_random() % 64;
        for (size_t i = 0; i < left_length; i++) {
            left[i] = alphabet[next_random() % 13];
        }
        left[left_length] = '\0';
        /* Half the rounds make the right string a prefix of the left, which is
         * where a strncmp that ignores the count shows up. */
        if (round & 1) {
            for (size_t i = 0; i < right_length; i++) {
                right[i] = alphabet[next_random() % 13];
            }
        } else {
            size_t share = right_length < left_length ? right_length : left_length;
            for (size_t i = 0; i < share; i++) right[i] = left[i];
            for (size_t i = share; i < right_length; i++) right[i] = alphabet[next_random() % 13];
        }
        right[right_length] = '\0';
        size_t count = next_random() % 72;

        checks++;
        if (strlen(left) != (size_t) sh_strlen(left)) fail("strlen", (long) strlen(left), (long) sh_strlen(left));

        int host_cmp = strcmp(left, right);
        int our_cmp = sh_strcmp(left, right);
        checks++;
        if ((host_cmp < 0) != (our_cmp < 0) || (host_cmp > 0) != (our_cmp > 0)) {
            fail("strcmp sign", host_cmp, our_cmp);
        }

        host_cmp = strncmp(left, right, count);
        our_cmp = sh_strncmp(left, right, count);
        checks++;
        if ((host_cmp < 0) != (our_cmp < 0) || (host_cmp > 0) != (our_cmp > 0)) {
            fail("strncmp sign", host_cmp, our_cmp);
        }

        host_cmp = strcasecmp(left, right);
        our_cmp = sh_strcasecmp(left, right);
        checks++;
        if ((host_cmp < 0) != (our_cmp < 0) || (host_cmp > 0) != (our_cmp > 0)) {
            fail("strcasecmp sign", host_cmp, our_cmp);
        }

        host_cmp = strncasecmp(left, right, count);
        our_cmp = sh_strncasecmp(left, right, count);
        checks++;
        if ((host_cmp < 0) != (our_cmp < 0) || (host_cmp > 0) != (our_cmp > 0)) {
            fail("strncasecmp sign", host_cmp, our_cmp);
        }

        char copy_host[512], copy_ours[512];
        strcpy(copy_host, left);
        sh_strcpy(copy_ours, left);
        checks++;
        if (strcmp(copy_host, copy_ours) != 0) fail("strcpy", round, 0);
    }
}

static int compare_ints(const void *left, const void *right)
{
    int a = *(const int *) left;
    int b = *(const int *) right;
    return (a > b) - (a < b);
}

static void compare_sort(void)
{
    enum { COUNT = 2000 };
    static int ours[COUNT], theirs[COUNT];
    for (int round = 0; round < 60; round++) {
        for (int i = 0; i < COUNT; i++) {
            ours[i] = theirs[i] = (int) (next_random() % 5000) - 2500;
        }
        qsort(theirs, COUNT, sizeof(int), compare_ints);
        sh_qsort(ours, COUNT, sizeof(int), compare_ints);
        checks++;
        for (int i = 0; i < COUNT; i++) {
            if (ours[i] != theirs[i]) {
                fail("qsort order", i, ours[i] - theirs[i]);
                break;
            }
        }
        /* Already-sorted and reverse-sorted inputs: the cases a median-of-three
         * quicksort with a bad pivot gets wrong, or gets slow on. */
        for (int i = 0; i < COUNT; i++) ours[i] = theirs[i] = i;
        if (round & 1) {
            for (int i = 0; i < COUNT; i++) ours[i] = theirs[i] = COUNT - i;
        }
        qsort(theirs, COUNT, sizeof(int), compare_ints);
        sh_qsort(ours, COUNT, sizeof(int), compare_ints);
        checks++;
        for (int i = 0; i < COUNT; i++) {
            if (ours[i] != theirs[i]) { fail("qsort sorted input", i, ours[i] - theirs[i]); break; }
        }
    }
}

static void compare_format(void)
{
    /* One case per vararg shape: a format is compared with the argument types it
     * actually reads, because handing every format four arguments of mixed types
     * tests the harness rather than the formatter. */
    struct int_case { const char *format; long value; };
    struct real_case { const char *format; double value; };
    struct text_case { const char *format; const char *value; };
    struct long_case { const char *format; long value; };
    const struct long_case longs[] = {
        {"%ld", -1234567890123L}, {"%lu", 1234567890123UL}, {"%lx", 0x123456789abcdefL},
    };
    const struct int_case ints[] = {
        {"%d", 0}, {"%d", -2147483647 - 1}, {"%d", 2147483647}, {"%5d", 42},
        {"%-5d|", 42}, {"%05d", 42}, {"%+d", 42}, {"%x", 255}, {"%X", 3735928559u},
        {"%08x", 255}, {"%o", 8}, {"%#o", 8}, {"%u", 4294967295u}, {"%%", 0},
    };
    const struct real_case reals[] = {
        {"%f", 0.0}, {"%f", -0.0}, {"%f", 1.5}, {"%f", -1234.5678}, {"%.2f", 3.14159},
        {"%.0f", 2.5}, {"%10.3f", 2.5}, {"%e", 12345.678}, {"%g", 0.000123456},
        {"%g", 123456789.0}, {"%f", 1e-9}, {"%f", 1e300},
    };
    const struct text_case texts[] = {
        {"%s", "hello"}, {"%.3s", "hello"}, {"%8s|", "hi"}, {"%-8s|", "hi"}, {"%s", ""},
    };

    for (size_t i = 0; i < sizeof(ints) / sizeof(ints[0]); i++) {
        char host[256], ours[256];
        int host_length = snprintf(host, sizeof(host), ints[i].format, (int) ints[i].value);
        int our_length = sh_snprintf(ours, sizeof(ours), ints[i].format, (int) ints[i].value);
        checks++;
        if (strcmp(host, ours) != 0) {
            printf("FAIL format %s: ours [%s] host [%s]\n", ints[i].format, ours, host);
            failures++;
        }
        checks++;
        if (host_length != our_length) {
            printf("FAIL format %s length: ours %d host %d\n", ints[i].format, our_length,
                   host_length);
            failures++;
        }
    }
    for (size_t i = 0; i < sizeof(longs) / sizeof(longs[0]); i++) {
        char host[256], ours[256];
        int host_length = snprintf(host, sizeof(host), longs[i].format, longs[i].value);
        int our_length = sh_snprintf(ours, sizeof(ours), longs[i].format, longs[i].value);
        checks++;
        if (strcmp(host, ours) != 0) {
            printf("FAIL format %s: ours [%s] host [%s]\n", longs[i].format, ours, host);
            failures++;
        }
        checks++;
        if (host_length != our_length) {
            printf("FAIL format %s length: ours %d host %d\n", longs[i].format, our_length,
                   host_length);
            failures++;
        }
    }
    for (size_t i = 0; i < sizeof(reals) / sizeof(reals[0]); i++) {
        char host[256], ours[256];
        int host_length = snprintf(host, sizeof(host), reals[i].format, reals[i].value);
        int our_length = sh_snprintf(ours, sizeof(ours), reals[i].format, reals[i].value);
        checks++;
        if (strcmp(host, ours) != 0) {
            printf("FAIL format %s: ours [%s] host [%s]\n", reals[i].format, ours, host);
            failures++;
        }
        checks++;
        if (host_length != our_length) {
            printf("FAIL format %s length: ours %d host %d\n", reals[i].format, our_length,
                   host_length);
            failures++;
        }
    }
    for (size_t i = 0; i < sizeof(texts) / sizeof(texts[0]); i++) {
        char host[256], ours[256];
        int host_length = snprintf(host, sizeof(host), texts[i].format, texts[i].value);
        int our_length = sh_snprintf(ours, sizeof(ours), texts[i].format, texts[i].value);
        checks++;
        if (strcmp(host, ours) != 0) {
            printf("FAIL format %s: ours [%s] host [%s]\n", texts[i].format, ours, host);
            failures++;
        }
        checks++;
        if (host_length != our_length) {
            printf("FAIL format %s length: ours %d host %d\n", texts[i].format, our_length,
                   host_length);
            failures++;
        }
    }
    /* A buffer too small: both truncate and both return the length the whole
     * string wanted. */
    {
        char host_small[6], ours_small[6];
        int host_wanted = snprintf(host_small, sizeof(host_small), "%f", 1234.5678);
        int our_wanted = sh_snprintf(ours_small, sizeof(ours_small), "%f", 1234.5678);
        checks++;
        if (strcmp(host_small, ours_small) != 0 || host_wanted != our_wanted) {
            printf("FAIL truncation: ours [%s]/%d host [%s]/%d\n", ours_small, our_wanted,
                   host_small, host_wanted);
            failures++;
        }
    }
}

int main(void)
{
    compare_memory();
    compare_strings();
    compare_sort();
    compare_format();
    printf("shim-check: %d checks, %d failures (seed 0x2545f491)\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
