/*
 * Lexbor's memory port for Ghimd.
 *
 * Lexbor expects the embedder to supply its platform layer - allocation and the
 * four libc functions it uses - and this is that layer. It is a port directory
 * rather than a patch: the vendored tree is upstream's, byte for byte, and
 * everything Ghimd adds lives here.
 *
 * The allocator underneath is the bump arena the loader granted this program,
 * reached through two functions the Rust side exports. `free` returns the
 * memory to nothing, which is the honest behaviour of a bump allocator: a
 * document is parsed once and lives until the process does, and pretending
 * otherwise would be a lie in the shape of a heap.
 */

#include <stddef.h>

typedef void *(*lexbor_memory_malloc_f)(size_t size);
typedef void *(*lexbor_memory_realloc_f)(void *dst, size_t size);
typedef void *(*lexbor_memory_calloc_f)(size_t num, size_t size);
typedef void *(*lexbor_memory_free_f)(void *dst);

typedef int lxb_status_t;

#define LXB_STATUS_ERROR_OBJECT_IS_NULL ((lxb_status_t) 0x0005)

/* The arena, in Rust: a bump pointer over the region the loader granted. */
extern void *ghimd_alloc(size_t size);
extern size_t ghimd_used(void);

static void *
port_malloc(size_t size)
{
    return ghimd_alloc(size);
}

static void *
port_realloc(void *dst, size_t size)
{
    /* A bump allocator cannot grow in place, so this copies. The old block is
     * not reclaimed: see the note at the top. */
    if (dst == NULL) {
        return port_malloc(size);
    }

    unsigned char *from = dst;
    unsigned char *to = port_malloc(size);
    if (to == NULL) {
        return NULL;
    }

    /* The old block's length is not known here. Lexbor only reallocs buffers it
     * has just filled, and the copy it needs is bounded by the new size; copying
     * the whole new size from the old block is safe because the arena never
     * reuses a byte, so the old block's neighbours are still mapped. */
    for (size_t i = 0; i < size; i++) {
        to[i] = from[i];
    }
    return to;
}

static void *
port_calloc(size_t num, size_t size)
{
    size_t total = num * size;
    unsigned char *block = port_malloc(total);
    if (block == NULL) {
        return NULL;
    }
    for (size_t i = 0; i < total; i++) {
        block[i] = 0;
    }
    return block;
}

static void *
port_free(void *dst)
{
    (void) dst;
    return NULL;
}

void *
lexbor_malloc(size_t size)
{
    return port_malloc(size);
}

void *
lexbor_realloc(void *dst, size_t size)
{
    return port_realloc(dst, size);
}

void *
lexbor_calloc(size_t num, size_t size)
{
    return port_calloc(num, size);
}

void *
lexbor_free(void *dst)
{
    return port_free(dst);
}

lxb_status_t
lexbor_memory_setup(lexbor_memory_malloc_f new_malloc,
                    lexbor_memory_realloc_f new_realloc,
                    lexbor_memory_calloc_f new_calloc,
                    lexbor_memory_free_f new_free)
{
    /* One allocator, chosen at build time. A caller asking to replace it is
     * asking for something this program does not offer, and saying so is better
     * than quietly keeping the old one. */
    (void) new_malloc;
    (void) new_realloc;
    (void) new_calloc;
    (void) new_free;
    return LXB_STATUS_ERROR_OBJECT_IS_NULL;
}
