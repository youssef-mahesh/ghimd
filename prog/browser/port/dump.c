/*
 * Walking the tree Lexbor built, in C.
 *
 * The walk lives here rather than in Rust because the node structure is
 * Lexbor's and its accessors are static inline in its headers: a Rust copy of
 * that struct is a copy that goes wrong the day upstream adds a field, and this
 * program's job is to prove the parser, not to guess a layout. One callback
 * hands the text back to Rust, which prints it.
 */

#include <stddef.h>
#include <lexbor/html/html.h>
#include <lexbor/dom/interfaces/node.h>
#include <lexbor/dom/interfaces/element.h>

typedef void (*ghimd_out_f)(const char *text, size_t length);

static void
out_text(ghimd_out_f out, const char *text, size_t length)
{
    out(text, length);
}

static void
out_str(ghimd_out_f out, const char *text)
{
    size_t length = 0;
    while (text[length] != '\0') {
        length++;
    }
    out(text, length);
}

static void
out_u64(ghimd_out_f out, size_t value)
{
    char digits[20];
    size_t at = sizeof(digits);

    if (value == 0) {
        out("0", 1);
        return;
    }

    while (value > 0) {
        digits[--at] = (char) ('0' + (value % 10));
        value /= 10;
    }

    out(&digits[at], sizeof(digits) - at);
}

static void
out_indent(ghimd_out_f out, size_t depth)
{
    for (size_t i = 0; i < depth; i++) {
        out_str(out, "  ");
    }
}

static const char *
node_type_name(lxb_dom_node_type_t type)
{
    switch (type) {
        case LXB_DOM_NODE_TYPE_ELEMENT: return "element";
        case LXB_DOM_NODE_TYPE_TEXT: return "text";
        case LXB_DOM_NODE_TYPE_COMMENT: return "comment";
        case LXB_DOM_NODE_TYPE_DOCUMENT: return "document";
        case LXB_DOM_NODE_TYPE_DOCUMENT_TYPE: return "doctype";
        case LXB_DOM_NODE_TYPE_DOCUMENT_FRAGMENT: return "fragment";
        default: return "other";
    }
}

static void
walk(lxb_dom_node_t *node, size_t depth, ghimd_out_f out, size_t *count)
{
    for (; node != NULL; node = node->next) {
        (*count)++;

        out_indent(out, depth);
        out_str(out, node_type_name(node->type));

        if (node->type == LXB_DOM_NODE_TYPE_ELEMENT) {
            size_t length = 0;
            const lxb_char_t *name = lxb_dom_element_local_name((lxb_dom_element_t *) node, &length);
            out_str(out, " <");
            if (name != NULL) {
                out_text(out, (const char *) name, length);
            }
            out_str(out, ">");
        } else if (node->type == LXB_DOM_NODE_TYPE_TEXT) {
            /* The first 24 bytes of the text, so a dump says whether the parser
             * put the words in the right node without printing a whole page. */
            size_t length = 0;
            const lxb_char_t *text = lxb_dom_node_text_content(node, &length);
            size_t shown = length < 24 ? length : 24;
            out_str(out, " \"");
            if (text != NULL) {
                out_text(out, (const char *) text, shown);
            }
            if (length > shown) {
                out_str(out, "...");
            }
            out_str(out, "\"");
        }

        out_str(out, "\n");

        if (node->first_child != NULL) {
            walk(node->first_child, depth + 1, out, count);
        }
    }
}

/* What the Rust side calls: parse nothing here, just report the tree. */
void
ghimd_dump_dom(lxb_dom_node_t *root, ghimd_out_f out, size_t *count)
{
    *count = 0;
    walk(root, 0, out, count);
}

/* The document's own node. Lexbor reaches it through a static inline, which
 * has no symbol to link against, so the call is made here where the header is. */
lxb_dom_node_t *
ghimd_document_root(lxb_html_document_t *document)
{
    return lxb_dom_interface_node(document);
}

/* And the parser itself, so the Rust side needs two symbols and not six. */
lxb_html_document_t *
ghimd_parse_html(const char *html, size_t length)
{
    lxb_html_document_t *document = lxb_html_document_create();
    if (document == NULL) {
        return NULL;
    }

    if (lxb_html_document_parse(document, (const lxb_char_t *) html, length) != LXB_STATUS_OK) {
        lxb_html_document_destroy(document);
        return NULL;
    }

    return document;
}
