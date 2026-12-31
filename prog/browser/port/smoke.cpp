/*
 * C++ on the target, proved before any of litehtml is used.
 *
 * NOT COMPILED YET, and deliberately so: this file is the first test the
 * standard-library shim has to pass, and it does not link until that shim
 * exists. It is kept out of the build by living here rather than in port/, so
 * the tree stays green while the shim is written. Move it back to port/ when
 * port/stdcxx.cpp lands.
 *
 * The compiler emits calls to operator new, to std::string's and
 * std::shared_ptr's code, and to a pile of template instantiations. None of that
 * needs a libc to exist, but all of it needs to work here, so this function
 * builds a string, a shared pointer and a litehtml colour and hands their values
 * back to Rust to print. If any of it were missing, the link or the boot would
 * say so before a page is ever laid out.
 */

#include <stddef.h>
#include <string>
#include <memory>

#include <litehtml.h>

extern "C" void ghimd_say(const char *text, size_t length);

extern "C" void
ghimd_cxx_smoke(void)
{
    std::string tag = "div";
    tag += "-box";

    std::shared_ptr<std::string> shared = std::make_shared<std::string>(tag);

    litehtml::web_color color(0x33, 0x66, 0x99);
    litehtml::string spelled = color.to_string();

    ghimd_say("browser: c++ says ", 19);
    ghimd_say(shared->c_str(), shared->size());
    ghimd_say(" and the colour is ", 19);

    ghimd_say(spelled.c_str(), spelled.size());
    ghimd_say("\n", 1);
}
