/* The image path: WebP bytes in, RGBA pixels out.
 *
 * His site serves WebP and nothing else - the portrait and the background are
 * .webp - so a photograph on the page needs a decoder rather than a blit. The
 * decoder is libwebp 1.4.0 (BSD-3, vendor/libwebp/COPYING), decoder side only,
 * compiled by build.rs with the rest of the vendored C.
 *
 * The decode is Into a buffer this program owns: WebPDecodeRGBA would allocate
 * one through the C library, and the allocator here is a bump arena whose
 * lifetime is the frame. Asking libwebp for the size first and handing it the
 * memory keeps one allocator in the picture.
 */

#include <stddef.h>

#include <webp/decode.h>

extern void *ghimd_alloc(size_t size);
extern void ghimd_say(const char *text, size_t length);

int ghimd_decode_webp(const unsigned char *bytes, size_t length,
                      unsigned char **pixels, int *width, int *height)
{
    int w = 0;
    int h = 0;
    if (bytes == 0 || length == 0) {
        return -1;
    }
    if (!WebPGetInfo(bytes, length, &w, &h) || w <= 0 || h <= 0) {
        return -2;
    }
    const size_t stride = (size_t) w * 4;
    unsigned char *rgba = (unsigned char *) ghimd_alloc(stride * (size_t) h);
    if (rgba == 0) {
        return -3;
    }
    if (WebPDecodeRGBAInto(bytes, length, rgba, stride * (size_t) h, stride) == 0) {
        return -4;
    }
    *pixels = rgba;
    *width = w;
    *height = h;
    return 0;
}

/* A decode that says what it found, so "the image drew" is a number and not a
 * hope: the size, a checksum over every byte of the result, and the first
 * pixel. A decoder that returns a buffer of zeros passes "not null" and fails
 * the checksum, which is the test that matters. */
void ghimd_image_probe(const unsigned char *bytes, size_t length)
{
    static const char hex[] = "0123456789ABCDEF";
    unsigned char *pixels = 0;
    int width = 0;
    int height = 0;
    int status = ghimd_decode_webp(bytes, length, &pixels, &width, &height);

    char line[160];
    size_t at = 0;
    const char *label = "image: decode ";
    for (size_t i = 0; label[i] != '\0' && at < sizeof(line) - 1; i++) line[at++] = label[i];
    if (status != 0) {
        const char *failed = "failed, status ";
        for (size_t i = 0; failed[i] != '\0' && at < sizeof(line) - 1; i++) line[at++] = failed[i];
        if (status < 0) { line[at++] = '-'; status = -status; }
        char digits[12];
        size_t digit_at = sizeof(digits);
        if (status == 0) digits[--digit_at] = '0';
        while (status > 0) { digits[--digit_at] = (char) ('0' + (status % 10)); status /= 10; }
        for (size_t i = digit_at; i < sizeof(digits) && at < sizeof(line) - 1; i++) line[at++] = digits[i];
        line[at++] = '\n';
        ghimd_say(line, at);
        return;
    }

    unsigned long long sum = 0;
    size_t count = (size_t) width * (size_t) height * 4;
    for (size_t i = 0; i < count; i++) {
        sum = sum * 131 + pixels[i];
    }

    const char *ok = "ok ";
    for (size_t i = 0; ok[i] != '\0' && at < sizeof(line) - 1; i++) line[at++] = ok[i];
    char digits[24];
    size_t digit_at = sizeof(digits);
    unsigned long long value = (unsigned long long) width;
    if (value == 0) digits[--digit_at] = '0';
    while (value > 0) { digits[--digit_at] = (char) ('0' + (value % 10)); value /= 10; }
    for (size_t i = digit_at; i < sizeof(digits) && at < sizeof(line) - 1; i++) line[at++] = digits[i];
    if (at < sizeof(line) - 1) line[at++] = 'x';
    digit_at = sizeof(digits);
    value = (unsigned long long) height;
    if (value == 0) digits[--digit_at] = '0';
    while (value > 0) { digits[--digit_at] = (char) ('0' + (value % 10)); value /= 10; }
    for (size_t i = digit_at; i < sizeof(digits) && at < sizeof(line) - 1; i++) line[at++] = digits[i];
    const char *mid = " checksum ";
    for (size_t i = 0; mid[i] != '\0' && at < sizeof(line) - 1; i++) line[at++] = mid[i];
    digit_at = sizeof(digits);
    value = sum;
    if (value == 0) digits[--digit_at] = '0';
    while (value > 0) { digits[--digit_at] = (char) ('0' + (value % 10)); value /= 10; }
    for (size_t i = digit_at; i < sizeof(digits) && at < sizeof(line) - 1; i++) line[at++] = digits[i];
    const char *tail = " first ";
    for (size_t i = 0; tail[i] != '\0' && at < sizeof(line) - 1; i++) line[at++] = tail[i];
    for (int channel = 0; channel < 4 && at + 2 < sizeof(line); channel++) {
        line[at++] = hex[(pixels[channel] >> 4) & 0xf];
        line[at++] = hex[pixels[channel] & 0xf];
    }
    line[at++] = '\n';
    ghimd_say(line, at);
}
