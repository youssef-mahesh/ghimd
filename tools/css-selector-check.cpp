/*
 * Known answers for the two CSS forms his page is built out of and this engine
 * is not: an escaped selector, and calc() with a custom property.
 *
 * The point of a host test here is the same as for the colour values: the fault
 * these are looking for is structurally plausible and silently wrong, and a boot
 * costs a minute and shows a blank frame.
 *
 * The first question is only "what does the tokenizer make of an escaped
 * selector". The answers are printed, not asserted, until the engine's own
 * behaviour is known: a test that asserts today's behaviour would only freeze
 * the bug.
 */
#include <cstdio>
#include <cstring>
#include "litehtml.h"
#include "css_tokenizer.h"

using namespace litehtml;

static void show(const char *text)
{
    std::printf("== %s\n", text);
    css_tokenizer tokenizer(text);
    css_token_vector tokens = tokenizer.tokenize();
    for (const css_token &token : tokens) {
        if (token.type == _EOF) continue;
        std::printf("   type %2d  str [%s]\n", (int) token.type, token.str.c_str());
    }
}

int main()
{
    /* The class his hero carries is `w-[62%]`; the stylesheet writes the rule as
     * `.w-\[62\%\]`. If the tokenizer unescapes, the ident is `w-[62%]` and the
     * matcher is the next suspect; if it does not, this is the fault. */
    show(".w-\\[62\\%\\]{width:62%}");
    /* The responsive variant: the colon is escaped too. */
    show(".xl\\:w-\\[70\\%\\]{width:70%}");
    /* A plain class, for contrast. */
    show(".hero-stage{height:100px}");
    return 0;
}
