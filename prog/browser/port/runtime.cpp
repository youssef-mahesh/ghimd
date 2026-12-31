/*
 * The C++ runtime this target does not have.
 *
 * litehtml is C++ and allocates with new and std::make_shared, so a program
 * that links it needs operator new and operator delete even with exceptions and
 * RTTI switched off. Both go to the same bump arena as everything else here.
 * `__cxa_pure_virtual` is what a pure virtual call lands on: there is nowhere to
 * unwind to, so it says so and stops rather than running off an address.
 */

#include <stddef.h>

extern "C" void *ghimd_alloc(size_t size);
extern "C" void ghimd_say(const char *text, size_t length);

void *
operator new(size_t size)
{
    void *block = ghimd_alloc(size);
    if (block == NULL) {
        ghimd_say("browser: DEFECT, operator new found no memory\n", 45);
        for (;;) {
        }
    }
    return block;
}

void *
operator new[](size_t size)
{
    return operator new(size);
}

void
operator delete(void *block) noexcept
{
    /* The arena is a bump: a block is not returned, because nothing behind it
     * can be. litehtml's document lives as long as the page does. */
    (void) block;
}

void
operator delete[](void *block) noexcept
{
    operator delete(block);
}

void
operator delete(void *block, size_t) noexcept
{
    (void) block;
}

void
operator delete[](void *block, size_t) noexcept
{
    (void) block;
}

extern "C" void
__cxa_pure_virtual(void)
{
    ghimd_say("browser: DEFECT, a pure virtual function was called\n", 50);
    for (;;) {
    }
}
