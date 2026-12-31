/*
 * The four libc functions Lexbor and litehtml call, written for a machine with
 * no libc.
 *
 * They are here rather than in Rust because a C compiler is free to emit calls
 * to memcpy and memset for a struct assignment, and a Rust implementation of
 * those would have to be `extern "C"` anyway. `ceil` and `floorf` are what
 * Lexbor's double-to-string and its Unicode tables ask for; both are written
 * out rather than linked from a maths library this program does not have.
 */

#include <stddef.h>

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

double
ceil(double value)
{
    double whole = (double) (long long) value;
    if (value > 0.0 && value != whole) {
        whole += 1.0;
    }
    return whole;
}

float
floorf(float value)
{
    float whole = (float) (long long) value;
    if (value < 0.0f && value != whole) {
        whole -= 1.0f;
    }
    return whole;
}
