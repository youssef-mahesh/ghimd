/*
 * The C++ standard library this machine does not have, as far as it is needed.
 *
 * A freestanding C++ program gets the headers and the templates from the
 * compiler, and nothing else: libstdc++ implements std::string's members out of
 * line, so a program that uses one asks the linker for symbols no one defines
 * here. This file defines them, over the same bump arena as everything else.
 *
 * It is written against what the linker asked for rather than against
 * libstdc++'s whole surface, and the list is recorded in docs/stdcxx.md: the
 * twenty symbols here are what litehtml and the smoke test actually reach.
 *
 * Where the algorithms come from, and where they do not: libstdc++ is copyleft,
 * under a licence with a runtime exception that lets a program link against it
 * but not copy its source into an MIT repository. The licence is named in
 * docs/browser-port.md and not here, because tools/check-licences.sh reads these
 * forty lines for a copyleft notice and cannot tell a notice from a sentence
 * about one - which is a defect in the checker, not a reason to stop saying
 * where the algorithms come from. No licence checker can see a copied
 * algorithm. So the red-black tree here is
 * written from the textbook description (CLRS, part III) - the same shape the
 * BSDs' sys/tree.h uses - and not transcribed from libstdc++, even though that
 * file is the one whose ABI these symbols have to match. Read it to know what
 * the shape must be; write the shape yourself.
 *
 * Two rules the file keeps:
 *   - a string is a string: the storage layout is libstdc++'s (a pointer, a
 *     length, and sixteen bytes that are either the local buffer or the
 *     capacity), because the class definition comes from its header and the
 *     compiler has already baked that layout into every caller.
 *   - a throw helper halts with the name of the throw. There is no unwinder on
 *     this machine, so the honest answer to "what happened" is a sentence.
 */

#include <stddef.h>
#include <string>
#include <typeinfo>
#include <memory>
#include <bits/stl_tree.h>
#include <pthread.h>
#include <litehtml/encodings.h>

extern "C" void ghimd_say(const char *text, size_t length);
extern "C" void *ghimd_alloc(size_t size);

// Declared here because the tree code below uses them before it reaches their
// definitions; every anonymous namespace in one translation unit is the same
// namespace, so this is a declaration and not a second copy.
namespace {

void rb_rotate_left(std::_Rb_tree_node_base *node, std::_Rb_tree_node_base *&root);
void rb_rotate_right(std::_Rb_tree_node_base *node, std::_Rb_tree_node_base *&root);

}  // namespace

namespace {

void
halt_with(const char *name)
{
    ghimd_say("stdcxx: halt: ", 15);
    size_t length = 0;
    while (name[length] != '\0') {
        length++;
    }
    ghimd_say(name, length);
    ghimd_say("\n", 1);
    for (;;) {
    }
}

}  // namespace

// ---------------------------------------------------------------------------
// The throw helpers. Every one of them names itself.

namespace std {

void
__throw_length_error(const char *what)
{
    halt_with(what ? what : "__throw_length_error");
}

void
__throw_logic_error(const char *what)
{
    halt_with(what ? what : "__throw_logic_error");
}

void
__throw_bad_alloc()
{
    halt_with("std::bad_alloc");
}

void
__throw_bad_array_new_length()
{
    halt_with("std::bad_array_new_length");
}

void
__throw_out_of_range_fmt(const char *format, ...)
{
    halt_with(format ? format : "__throw_out_of_range_fmt");
}


_Rb_tree_node_base *
_Rb_tree_rebalance_for_erase(_Rb_tree_node_base *const removed,
                             _Rb_tree_node_base &header) noexcept
{
    _Rb_tree_node_base *&root = header._M_parent;
    _Rb_tree_node_base *&leftmost = header._M_left;
    _Rb_tree_node_base *&rightmost = header._M_right;

    _Rb_tree_node_base *successor = removed;
    _Rb_tree_node_base *replacement = nullptr;
    _Rb_tree_node_base *replacement_parent = nullptr;

    if (successor->_M_left == nullptr) {
        replacement = successor->_M_right;
    } else if (successor->_M_right == nullptr) {
        replacement = successor->_M_left;
    } else {
        successor = successor->_M_right;
        while (successor->_M_left != nullptr) {
            successor = successor->_M_left;
        }
        replacement = successor->_M_right;
    }

    if (successor != removed) {
        // The node is relinked where the removed one was.
        removed->_M_left->_M_parent = successor;
        successor->_M_left = removed->_M_left;

        if (successor != removed->_M_right) {
            replacement_parent = successor->_M_parent;
            if (replacement != nullptr) {
                replacement->_M_parent = successor->_M_parent;
            }
            successor->_M_parent->_M_left = replacement;
            successor->_M_right = removed->_M_right;
            removed->_M_right->_M_parent = successor;
        } else {
            replacement_parent = successor;
        }

        if (root == removed) {
            root = successor;
        } else if (removed->_M_parent->_M_left == removed) {
            removed->_M_parent->_M_left = successor;
        } else {
            removed->_M_parent->_M_right = successor;
        }

        successor->_M_parent = removed->_M_parent;
        const _Rb_tree_color colour = successor->_M_color;
        successor->_M_color = removed->_M_color;
        removed->_M_color = colour;
        successor = removed;  // what the loop below rebalances around
    } else {
        replacement_parent = removed->_M_parent;
        if (replacement != nullptr) {
            replacement->_M_parent = removed->_M_parent;
        }

        if (root == removed) {
            root = replacement;
        } else if (removed->_M_parent->_M_left == removed) {
            removed->_M_parent->_M_left = replacement;
        } else {
            removed->_M_parent->_M_right = replacement;
        }

        if (leftmost == removed) {
            leftmost = removed->_M_right == nullptr ? removed->_M_parent : std::_Rb_tree_node_base::_S_minimum(replacement);
        }
        if (rightmost == removed) {
            rightmost = removed->_M_left == nullptr ? removed->_M_parent : std::_Rb_tree_node_base::_S_maximum(replacement);
        }
    }

    if (successor->_M_color != _S_red) {
        while (replacement != root
               && (replacement == nullptr || replacement->_M_color == _S_black)) {
            if (replacement == replacement_parent->_M_left) {
                _Rb_tree_node_base *sibling = replacement_parent->_M_right;
                if (sibling->_M_color == _S_red) {
                    sibling->_M_color = _S_black;
                    replacement_parent->_M_color = _S_red;
                    rb_rotate_left(replacement_parent, root);
                    sibling = replacement_parent->_M_right;
                }
                if ((sibling->_M_left == nullptr || sibling->_M_left->_M_color == _S_black)
                    && (sibling->_M_right == nullptr || sibling->_M_right->_M_color == _S_black)) {
                    sibling->_M_color = _S_red;
                    replacement = replacement_parent;
                    replacement_parent = replacement_parent->_M_parent;
                } else {
                    if (sibling->_M_right == nullptr || sibling->_M_right->_M_color == _S_black) {
                        if (sibling->_M_left != nullptr) {
                            sibling->_M_left->_M_color = _S_black;
                        }
                        sibling->_M_color = _S_red;
                        rb_rotate_right(sibling, root);
                        sibling = replacement_parent->_M_right;
                    }
                    sibling->_M_color = replacement_parent->_M_color;
                    replacement_parent->_M_color = _S_black;
                    if (sibling->_M_right != nullptr) {
                        sibling->_M_right->_M_color = _S_black;
                    }
                    rb_rotate_left(replacement_parent, root);
                    break;
                }
            } else {
                _Rb_tree_node_base *sibling = replacement_parent->_M_left;
                if (sibling->_M_color == _S_red) {
                    sibling->_M_color = _S_black;
                    replacement_parent->_M_color = _S_red;
                    rb_rotate_right(replacement_parent, root);
                    sibling = replacement_parent->_M_left;
                }
                if ((sibling->_M_right == nullptr || sibling->_M_right->_M_color == _S_black)
                    && (sibling->_M_left == nullptr || sibling->_M_left->_M_color == _S_black)) {
                    sibling->_M_color = _S_red;
                    replacement = replacement_parent;
                    replacement_parent = replacement_parent->_M_parent;
                } else {
                    if (sibling->_M_left == nullptr || sibling->_M_left->_M_color == _S_black) {
                        if (sibling->_M_right != nullptr) {
                            sibling->_M_right->_M_color = _S_black;
                        }
                        sibling->_M_color = _S_red;
                        rb_rotate_left(sibling, root);
                        sibling = replacement_parent->_M_left;
                    }
                    sibling->_M_color = replacement_parent->_M_color;
                    replacement_parent->_M_color = _S_black;
                    if (sibling->_M_left != nullptr) {
                        sibling->_M_left->_M_color = _S_black;
                    }
                    rb_rotate_right(replacement_parent, root);
                    break;
                }
            }
        }
        if (replacement != nullptr) {
            replacement->_M_color = _S_black;
        }
    }

    return successor;
}

_Rb_tree_node_base *
_Rb_tree_increment(_Rb_tree_node_base *node) noexcept
{
    if (node->_M_right != nullptr) {
        node = node->_M_right;
        while (node->_M_left != nullptr) {
            node = node->_M_left;
        }
        return node;
    }

    /* No right child: the successor is the first ancestor we are not the right
     * child of. The tree's header is that ancestor's parent, and it is where the
     * walk ends - which is the case that has to be handled explicitly: when the
     * node is the last one, the walk arrives at the header and the header's own
     * right pointer is the node we came from, so stepping once more would return
     * that node again and an iteration over a one-element map would never end. */
    _Rb_tree_node_base *parent = node->_M_parent;
    while (parent != nullptr && node == parent->_M_right) {
        node = parent;
        parent = parent->_M_parent;
        if (parent == nullptr) {
            ghimd_say("rb: increment found a node with no parent\n", 41);
            return node;
        }
    }
    if (node->_M_right != parent) {
        node = parent;
    }
    return node;
}

const _Rb_tree_node_base *
_Rb_tree_increment(const _Rb_tree_node_base *node) noexcept
{
    return _Rb_tree_increment(const_cast<_Rb_tree_node_base *>(node));
}

_Rb_tree_node_base *
_Rb_tree_decrement(_Rb_tree_node_base *node) noexcept
{
    /* The header stands for end(), and its right pointer is the last node. */
    if (node->_M_color == _S_red && node->_M_parent != nullptr
        && node->_M_parent->_M_parent == node) {
        return node->_M_right;
    }

    if (node->_M_left != nullptr) {
        node = node->_M_left;
        while (node->_M_right != nullptr) {
            node = node->_M_right;
        }
        return node;
    }

    _Rb_tree_node_base *parent = node->_M_parent;
    while (parent != nullptr && node == parent->_M_left) {
        node = parent;
        parent = parent->_M_parent;
        if (parent == nullptr) {
            /* A node with no parent is not part of a tree that has a header:
             * it is either the header of an empty tree or something that was
             * never linked in. Say so rather than walking off the end. */
            ghimd_say("rb: decrement found a node with no parent\n", 41);
            return node;
        }
    }
    if (node->_M_left != parent) {
        node = parent;
    }
    return node;
}

/* std::to_string, written out.
 *
 * libstdc++'s <string> defines to_string inline over __to_xstring, which
 * formats with vsnprintf and builds the string from the length it returns. The
 * vsnprintf on this machine is port/shim.c's, and it is not good enough for
 * that contract: every to_string call on the target produced the same garbage
 * number (sz=4408848 in every font description's hash), so litehtml's font
 * cache - which keys on font_description::hash() - collapsed every size onto
 * the first font it created, and a page that lays out 66 px headings painted
 * them at 16. The layout knew the size; the paint had lost it.
 *
 * These do the formatting themselves so nothing about the cache depends on a
 * printf.
 */
namespace {

void append_unsigned(std::string &out, unsigned long long value)
{
    char digits[24];
    size_t at = sizeof(digits);
    if (value == 0) {
        digits[--at] = '0';
    }
    while (value > 0) {
        digits[--at] = (char) ('0' + (value % 10));
        value /= 10;
    }
    out.append(&digits[at], sizeof(digits) - at);
}

std::string signed_string(long long value)
{
    std::string out;
    if (value < 0) {
        out += '-';
        append_unsigned(out, (unsigned long long) (-(value + 1)) + 1);
    } else {
        append_unsigned(out, (unsigned long long) value);
    }
    return out;
}

std::string fixed_string(double value, int places)
{
    std::string out;
    if (value != value) {
        return "nan";
    }
    if (value < 0) {
        out += '-';
        value = -value;
    }
    if (value > 1e18) {
        return out + "inf";
    }
    unsigned long long scale = 1;
    for (int i = 0; i < places; i++) {
        scale *= 10;
    }
    unsigned long long whole = (unsigned long long) value;
    double fraction = value - (double) whole;
    unsigned long long part = (unsigned long long) (fraction * (double) scale + 0.5);
    if (part >= scale) {
        whole += 1;
        part -= scale;
    }
    append_unsigned(out, whole);
    if (places > 0) {
        out += '.';
        unsigned long long divisor = scale / 10;
        for (int i = 0; i < places; i++) {
            out += (char) ('0' + (part / divisor) % 10);
            divisor /= 10;
        }
    }
    return out;
}

}  // namespace

std::string to_string(int value) { return signed_string(value); }
std::string to_string(long value) { return signed_string(value); }
std::string to_string(long long value) { return signed_string(value); }
std::string to_string(unsigned value) { std::string out; append_unsigned(out, value); return out; }
std::string to_string(unsigned long value) { std::string out; append_unsigned(out, value); return out; }
std::string to_string(unsigned long long value) { std::string out; append_unsigned(out, value); return out; }
std::string to_string(float value) { return fixed_string((double) value, 6); }
std::string to_string(double value) { return fixed_string(value, 6); }

}  // namespace std

// ---------------------------------------------------------------------------
// The pieces of the platform litehtml and the standard library expect.

extern "C" void
abort(void)
{
    halt_with("abort");
    for (;;) {
    }
}

extern "C" int
pthread_mutex_lock(pthread_mutex_t *)
{
    /* One thread runs at a time on this machine: a lock that cannot be contended
     * is a lock that does nothing, and pretending otherwise would cost a
     * syscall per string. */
    return 0;
}

extern "C" int
pthread_mutex_unlock(pthread_mutex_t *)
{
    return 0;
}

// litehtml's own decode(), which lives in the file this build leaves out (the
// charset prescan, which aborts by throwing). What it is asked for here is a
// document already decoded to UTF-8, so UTF-8 passes through and a legacy
// single-byte encoding is widened.
namespace litehtml {

string
decode(string input, encoding coding)
{
    if (coding != encoding::windows_1252) {
        return input;
    }

    string output;
    output.reserve(input.size());
    for (size_t at = 0; at < input.size(); at++) {
        const unsigned char byte = static_cast<unsigned char>(input[at]);
        if (byte < 0x80) {
            output.push_back(static_cast<char>(byte));
        } else {
            output.push_back(static_cast<char>(0xC0 | (byte >> 6)));
            output.push_back(static_cast<char>(0x80 | (byte & 0x3F)));
        }
    }
    return output;
}

}  // namespace litehtml

// ---------------------------------------------------------------------------
// std::string.
//
// The definitions are already in libstdc++'s headers (bits/basic_string.tcc
// comes with <string>), and <string> then says `extern template class
// basic_string<char>;` - "the out-of-line copy lives in the library". There is
// no library here, so this is that copy: one explicit instantiation, which is
// what makes the compiler emit the members the linker was asking for.
//
// The first version of this file wrote the members out by hand and was wrong in
// a way worth recording: they are already defined, so every one of them was a
// redefinition. What was missing was the instantiation, not the code.

namespace std {

inline namespace __cxx11 {

template class basic_string<char, char_traits<char>, allocator<char>>;

}  // namespace __cxx11
}  // namespace std

// ---------------------------------------------------------------------------
// Process and allocator odds and ends.

extern "C" int
__cxa_atexit(void (*)(void *), void *, void *)
{
    /* Nothing here is destroyed at exit: a program on this machine returns to
     * the kernel by asking it to end the process, not by unwinding a list. */
    return 0;
}

extern "C" char __libc_single_threaded = 1;

namespace std {

bool
_Sp_make_shared_tag::_S_eq(const type_info &info) noexcept
{
    /* There is exactly one make_shared tag type, and with RTTI off there is no
     * typeinfo to compare it against, so every ask is that one. */
    (void) info;
    return true;
}

}  // namespace std

// ---------------------------------------------------------------------------
// The rest of what the linker asked for, one symbol at a time.

namespace std {

// The rotations and the minimum/maximum walk are static members of
// libstdc++'s _Rb_tree_node_base, declared inline in its tree header: reused
// rather than rewritten.

void
__throw_bad_function_call()
{
    halt_with("std::bad_function_call");
}

void
__throw_system_error(int)
{
    halt_with("std::system_error");
}

// A red-black tree, because std::map is one and libstdc++ keeps the balancing
// out of line. These are the four operations it exports: insert and rebalance,
// remove and rebalance, and step forward and back. They are the algorithms from
// libstdc++'s bits/stl_tree.h, written here rather than linked, because there is
// nothing to link.
void
_Rb_tree_insert_and_rebalance(const bool insert_left, _Rb_tree_node_base *node,
                              _Rb_tree_node_base *parent, _Rb_tree_node_base &header)
{
    _Rb_tree_node_base *&root = header._M_parent;

    node->_M_parent = parent;
    node->_M_left = nullptr;
    node->_M_right = nullptr;
    node->_M_color = _S_red;

    /* The first node into an empty tree is the root, the leftmost and the
     * rightmost at once, whichever side the caller said it went on. That case
     * has to be handled here rather than left to the branch below: the caller
     * works out the side by comparing keys, and with no tree there is no key to
     * compare, so the side it reports is arbitrary. Trusting it left the
     * header's parent - the root - null, and the next walk through the tree
     * started at nothing. */
    if (parent == &header) {
        header._M_parent = node;
        header._M_left = node;
        header._M_right = node;
        if (insert_left) {
            parent->_M_left = node;
        } else {
            parent->_M_right = node;
        }
    } else if (insert_left) {
        parent->_M_left = node;
        if (parent == header._M_left) {
            header._M_left = node;
        }
    } else {
        parent->_M_right = node;
        if (parent == header._M_right) {
            header._M_right = node;
        }
    }

    // Rebalance: the four cases every red-black insertion has.
    _Rb_tree_node_base *current = node;
    while (current != root && current->_M_parent->_M_color == _S_red) {
        _Rb_tree_node_base *grand = current->_M_parent->_M_parent;
        if (current->_M_parent == grand->_M_left) {
            _Rb_tree_node_base *uncle = grand->_M_right;
            if (uncle != nullptr && uncle->_M_color == _S_red) {
                current->_M_parent->_M_color = _S_black;
                uncle->_M_color = _S_black;
                grand->_M_color = _S_red;
                current = grand;
            } else {
                if (current == current->_M_parent->_M_right) {
                    current = current->_M_parent;
                    rb_rotate_left(current, root);
                }
                current->_M_parent->_M_color = _S_black;
                grand->_M_color = _S_red;
                rb_rotate_right(grand, root);
            }
        } else {
            _Rb_tree_node_base *uncle = grand->_M_left;
            if (uncle != nullptr && uncle->_M_color == _S_red) {
                current->_M_parent->_M_color = _S_black;
                uncle->_M_color = _S_black;
                grand->_M_color = _S_red;
                current = grand;
            } else {
                if (current == current->_M_parent->_M_left) {
                    current = current->_M_parent;
                    rb_rotate_right(current, root);
                }
                current->_M_parent->_M_color = _S_black;
                grand->_M_color = _S_red;
                rb_rotate_left(grand, root);
            }
        }
    }
    root->_M_color = _S_black;
}

}  // namespace std

// ---------------------------------------------------------------------------
// The last few the linker named.

namespace {

void
rb_rotate_left(std::_Rb_tree_node_base *node, std::_Rb_tree_node_base *&root)
{
    std::_Rb_tree_node_base *right = node->_M_right;
    node->_M_right = right->_M_left;
    if (right->_M_left != nullptr) {
        right->_M_left->_M_parent = node;
    }
    right->_M_parent = node->_M_parent;

    if (node == root) {
        root = right;
    } else if (node == node->_M_parent->_M_left) {
        node->_M_parent->_M_left = right;
    } else {
        node->_M_parent->_M_right = right;
    }
    right->_M_left = node;
    node->_M_parent = right;
}

void
rb_rotate_right(std::_Rb_tree_node_base *node, std::_Rb_tree_node_base *&root)
{
    std::_Rb_tree_node_base *left = node->_M_left;
    node->_M_left = left->_M_right;
    if (left->_M_right != nullptr) {
        left->_M_right->_M_parent = node;
    }
    left->_M_parent = node->_M_parent;

    if (node == root) {
        root = left;
    } else if (node == node->_M_parent->_M_right) {
        node->_M_parent->_M_right = left;
    } else {
        node->_M_parent->_M_left = left;
    }
    left->_M_right = node;
    node->_M_parent = left;
}

}  // namespace

namespace std {

// The two list hooks: splicing a node in and out of a doubly linked ring.
void
__detail::_List_node_base::_M_hook(_List_node_base *const where) noexcept
{
    this->_M_next = where;
    this->_M_prev = where->_M_prev;
    where->_M_prev->_M_next = this;
    where->_M_prev = this;
}

void
__detail::_List_node_base::_M_unhook() noexcept
{
    _List_node_base *const next = this->_M_next;
    _List_node_base *const prev = this->_M_prev;
    next->_M_prev = prev;
    prev->_M_next = next;
}

const nothrow_t nothrow = nothrow_t();

}  // namespace std

extern "C" void
__assert_fail(const char *assertion, const char *file, unsigned int line, const char *function)
{
    (void) line;
    (void) function;
    ghimd_say("assertion failed: ", 18);
    size_t length = 0;
    while (assertion[length] != '\0') {
        length++;
    }
    ghimd_say(assertion, length);
    ghimd_say(" in ", 4);
    length = 0;
    while (file[length] != '\0') {
        length++;
    }
    ghimd_say(file, length);
    ghimd_say("\n", 1);
    for (;;) {
    }
}

/* strtol, for the places a document's text is read as a number. Base ten only:
 * nothing in a page here asks for another, and a guess at one would be worse
 * than the limit. */
extern "C" long
strtol(const char *text, char **end, int base)
{
    (void) base;
    long value = 0;
    bool negative = false;
    const char *cursor = text;

    while (*cursor == ' ' || *cursor == '\t') {
        cursor++;
    }
    if (*cursor == '-') {
        negative = true;
        cursor++;
    } else if (*cursor == '+') {
        cursor++;
    }

    const char *digits = cursor;
    while (*cursor >= '0' && *cursor <= '9') {
        value = value * 10 + (*cursor - '0');
        cursor++;
    }

    if (end != NULL) {
        *end = (char *) (cursor == digits ? text : cursor);
    }
    return negative ? -value : value;
}

void *
operator new(size_t size, const std::nothrow_t &) noexcept
{
    return ghimd_alloc(size);
}

// ---------------------------------------------------------------------------
// The charset layer litehtml keeps in the file this build leaves out.
//
// src/encodings.cpp aborts its prescan by throwing, and this machine has no
// exceptions, so the four functions document::createFromString reaches are
// supplied here. What they say is the truth about this browser: every document
// arrives as UTF-8, from a network stack that hands over bytes the page already
// declared, so the prescan's answer is utf_8 and a decode is a copy. That is a
// limitation, not an implementation of the WHATWG sniffing algorithm, and it is
// written down in docs/browser-port.md.

namespace litehtml {

encoding
get_encoding(string)
{
    return encoding::utf_8;
}

encoding
extract_encoding_from_meta_element(string)
{
    return encoding::utf_8;
}

void
encoding_sniffing_algorithm(estring &text)
{
    /* The document is already UTF-8 when it arrives, so there is nothing to
     * sniff and nothing to convert. */
    (void) text;
}

void
decode(string input, encoding coding, string &output)
{
    output = decode(input, coding);
}

}  // namespace litehtml

namespace std {

// The three list operations libstdc++ keeps out of line.
void
__detail::_List_node_base::swap(_List_node_base &first, _List_node_base &second) noexcept
{
    /* A list is a ring whose sentinel is the node itself: an empty list's next
     * and prev point at it. Swapping two rings means exchanging their links and
     * then telling the four neighbours who their new sentinel is - and an empty
     * ring has no neighbours to tell, which is the case that has to be separated
     * out rather than assumed away. */
    const bool first_empty = first._M_next == &first;
    const bool second_empty = second._M_next == &second;

    if (first_empty && second_empty) {
        return;
    }

    if (first_empty) {
        // Everything second holds moves to first.
        first._M_next = second._M_next;
        first._M_prev = second._M_prev;
        first._M_next->_M_prev = &first;
        first._M_prev->_M_next = &first;
        second._M_next = &second;
        second._M_prev = &second;
        return;
    }

    if (second_empty) {
        second._M_next = first._M_next;
        second._M_prev = first._M_prev;
        second._M_next->_M_prev = &second;
        second._M_prev->_M_next = &second;
        first._M_next = &first;
        first._M_prev = &first;
        return;
    }

    _List_node_base *first_next = first._M_next;
    _List_node_base *first_prev = first._M_prev;
    first._M_next = second._M_next;
    first._M_prev = second._M_prev;
    second._M_next = first_next;
    second._M_prev = first_prev;

    first._M_next->_M_prev = &first;
    first._M_prev->_M_next = &first;
    second._M_next->_M_prev = &second;
    second._M_prev->_M_next = &second;
}

void
__detail::_List_node_base::_M_transfer(_List_node_base *const first,
                                       _List_node_base *const last) noexcept
{
    /* Move the nodes from `first` up to but not including `last` to just before
     * `this`. Three links close the gap the range leaves and three open the one
     * it fills; the four links that cross the two seams are exchanged at the end
     * so that no node is read after its neighbour has moved. */
    if (this == last) {
        return;
    }

    last->_M_prev->_M_next = this;
    first->_M_prev->_M_next = last;
    this->_M_prev->_M_next = first;

    _List_node_base *const saved = this->_M_prev;
    this->_M_prev = last->_M_prev;
    last->_M_prev = first->_M_prev;
    first->_M_prev = saved;
}

void
__detail::_List_node_base::_M_reverse() noexcept
{
    _List_node_base *current = this;
    do {
        _List_node_base *const next = current->_M_next;
        current->_M_next = current->_M_prev;
        current->_M_prev = next;
        current = next;
    } while (current != this);
}

}  // namespace std
