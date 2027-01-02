//! The browser, as a program: an HTML page goes in, a tree comes out.
//!
//! This is the first thing stage 7 needs to be true before anything is drawn:
//! Lexbor - vendored at a commit, built freestanding with the host's gcc, given
//! Ghimd's own allocator - parses a real page and produces a DOM that can be
//! walked. The page is embedded in the image rather than fetched, because the
//! network is a separate problem and a parser proven against a string is
//! proven; the tree is printed to the serial log, because a number nobody can
//! read is not evidence.
//!
//! The allocator is the region the loader granted this program, reached
//! through the machine page - the same one the desktop uses, for the same
//! reason: a program does not own memory, it is given some.

#![no_std]
#![no_main]

extern crate alloc;

/// The two regions every allocator user in this program lives in.
mod scratch;

#[global_allocator]
static REGIONS: scratch::Regions = scratch::Regions;

use core::arch::asm;

use gfx::Draw as _;
use gfx::{Color, Rect, Surface};
use ty::text::FaceOf as _;
use core::sync::atomic::{AtomicUsize, Ordering};

/// DEBUG_WRITE, number 60: pointer in rdi, length in rsi.
fn debug_write(text: &[u8]) {
    unsafe {
        asm!(
            "syscall",
            inout("rax") 60u64 => _,
            inout("rdi") text.as_ptr() as u64 => _,
            inout("rsi") text.len() as u64 => _,
            inout("rdx") 0u64 => _,
            out("rcx") _,
            out("r11") _,
            out("r8") _,
            out("r9") _,
            out("r10") _,
        );
    }
}

/// NET_CONNECT, number 50: name in rdi, length in rsi, port in rdx.
fn net_connect(name: &[u8], port: u32) -> i64 {
    let result: i64;
    unsafe {
        asm!("syscall",
            inout("rax") 50u64 => result,
            inout("rdi") name.as_ptr() as u64 => _,
            inout("rsi") name.len() as u64 => _,
            inout("rdx") port as u64 => _,
            out("rcx") _, out("r11") _, out("r8") _, out("r9") _, out("r10") _);
    }
    result
}

/// NET_SEND, number 51: handle in rdi, bytes in rsi, length in rdx.
fn net_send(handle: i64, bytes: &[u8]) -> i64 {
    let result: i64;
    unsafe {
        asm!("syscall",
            inout("rax") 51u64 => result,
            inout("rdi") handle as u64 => _,
            inout("rsi") bytes.as_ptr() as u64 => _,
            inout("rdx") bytes.len() as u64 => _,
            out("rcx") _, out("r11") _, out("r8") _, out("r9") _, out("r10") _);
    }
    result
}

/// NET_RECV, number 52: handle in rdi, buffer in rsi, length in rdx.
fn net_recv(handle: i64, out: &mut [u8]) -> i64 {
    let result: i64;
    unsafe {
        asm!("syscall",
            inout("rax") 52u64 => result,
            inout("rdi") handle as u64 => _,
            inout("rsi") out.as_mut_ptr() as u64 => _,
            inout("rdx") out.len() as u64 => _,
            out("rcx") _, out("r11") _, out("r8") _, out("r9") _, out("r10") _);
    }
    result
}

/// NET_CLOSE, number 53: handle in rdi.
fn net_close(handle: i64) -> i64 {
    let result: i64;
    unsafe {
        asm!("syscall",
            inout("rax") 53u64 => result,
            inout("rdi") handle as u64 => _,
            out("rcx") _, out("r11") _, out("r8") _, out("r9") _, out("r10") _);
    }
    result
}

/// The socket, exported for the C side. The TLS client is C and the syscalls are
/// here, so these three are the whole coupling between them: connect by name,
/// send, receive - the same calls the Rust probe makes.
#[no_mangle]
pub extern "C" fn ghimd_net_connect(name: *const u8, length: usize, port: u32) -> i64 {
    // SAFETY: the caller hands a pointer into its own bytes and their length.
    let name = unsafe { core::slice::from_raw_parts(name, length) };
    net_connect(name, port)
}

#[no_mangle]
pub extern "C" fn ghimd_net_send(handle: i64, bytes: *const u8, length: usize) -> i64 {
    // SAFETY: as above.
    let bytes = unsafe { core::slice::from_raw_parts(bytes, length) };
    net_send(handle, bytes)
}

#[no_mangle]
pub extern "C" fn ghimd_net_close(handle: i64) -> i64 {
    net_close(handle)
}

#[no_mangle]
pub extern "C" fn ghimd_net_recv(handle: i64, out: *mut u8, length: usize) -> i64 {
    // SAFETY: the caller hands a buffer it owns and its length.
    let out = unsafe { core::slice::from_raw_parts_mut(out, length) };
    net_recv(handle, out)
}

/// A page fetched from ring 3, which is the whole point of the connection: the
/// kernel's own chain prints the same status line, so the two are a comparison
/// and not a claim.
fn net_probe() {
    const REQUEST: &[u8] = b"GET / HTTP/1.1\r\nHost: example.com\r\nConnection: close\r\n\r\n";
    let handle = net_connect(b"example.com", 80);
    if handle < 0 {
        say("net: DEFECT, the connection was refused, ");
        say_number(handle as usize);
        say("\n");
        return;
    }
    say("net: connected from ring 3, handle ");
    say_number(handle as usize);
    say("\n");
    let sent = net_send(handle, REQUEST);
    if sent <= 0 {
        say("net: DEFECT, the request was not sent, ");
        say_number(sent as usize);
        say("\n");
        return;
    }
    let mut buffer = [0u8; 512];
    let mut total = 0usize;
    for _ in 0..2000 {
        if total >= buffer.len() {
            break;
        }
        let read = net_recv(handle, &mut buffer[total..]);
        if read > 0 {
            total += read as usize;
        }
    }
    let end = buffer[..total].iter().position(|byte| *byte == b'\r').unwrap_or(total);
    say("net: ");
    say_number(total);
    say(" bytes from ring 3, first line: ");
    if let Ok(line) = core::str::from_utf8(&buffer[..end]) {
        say(line);
    }
    say("\n");
    // The connection is given up here, not left to the next connect to
    // overwrite: a handle the program keeps is a handle the kernel's table
    // cannot give to anything else, and the third connection of a boot was
    // refused because of exactly that.
    net_close(handle);
}

/// The C and C++ side prints through this, so a line from the port and a line
/// from Rust arrive in the log the same way.
#[no_mangle]
pub extern "C" fn ghimd_say(text: *const u8, length: usize) {
    // SAFETY: the caller hands a pointer to its own bytes and their length.
    debug_write(unsafe { core::slice::from_raw_parts(text, length) });
}

fn say(text: &str) {
    debug_write(text.as_bytes());
}

fn say_number(value: usize) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut value = value;
    if value == 0 {
        debug_write(b"0");
        return;
    }
    while value > 0 {
        at -= 1;
        digits[at] = b'0' + (value % 10) as u8;
        value /= 10;
    }
    debug_write(&digits[at..]);
}

/// The region the loader granted this program, with a bump allocator over it.
/// Lexbor's port calls these two functions; nothing else in the program
/// allocates.
static mut ARENA_BASE: usize = 0;
/// 128 MB: the page is 88 KB of HTML, its tree is a few MB, and one photograph
/// decodes to 1.5 MB of RGBA. 32 MB held the tree and then ran out on the
/// picture, which the log said out loud before it drew anything wrong.
static ARENA_BYTES: usize = 32768 * 4096;
static ARENA_USED: AtomicUsize = AtomicUsize::new(0);

/// The bump pointer, 16-byte aligned, or null when the region is full.
///
/// # Safety
/// Called from C through Lexbor's memory port, after `_start` has set the base.
#[no_mangle]
pub unsafe extern "C" fn ghimd_alloc(size: usize) -> *mut u8 {
    let start = ARENA_USED.load(Ordering::Relaxed);
    let aligned = (start + 15) & !15;
    let end = match aligned.checked_add(size) {
        Some(end) => end,
        None => return core::ptr::null_mut(),
    };
    if end > ARENA_BYTES {
        static SAID: AtomicUsize = AtomicUsize::new(0);
        if SAID.swap(1, Ordering::Relaxed) == 0 {
            say("browser: DEFECT, the arena is full at ");
            say_number(end);
            say(" bytes\n");
        }
        return core::ptr::null_mut();
    }
    ARENA_USED.store(end, Ordering::Relaxed);
    // Zeroed, deliberately. The arena is raw memory the kernel handed over, and
    // a C++ program here is used to a heap the operating system has already
    // cleared: on the host a fresh page is zero, on this machine it is whatever
    // the firmware left. A layout engine that reads a struct field it never set
    // gets a number here and a zero there, which is a page that lays out on one
    // machine and reports a height of 236 million pixels on the other.
    let block = (ARENA_BASE + aligned) as *mut u8;
    core::ptr::write_bytes(block, 0, size);
    block
}

/// How much of the region the parse used. Printed, because the first thing a
/// parser on a machine with 8 MiB says is whether it fits.
#[no_mangle]
pub extern "C" fn ghimd_used() -> usize {
    ARENA_USED.load(Ordering::Relaxed)
}

type Document = *mut core::ffi::c_void;
type Out = extern "C" fn(*const u8, usize);

extern "C" {
    fn ghimd_container_create(width: i32, height: i32) -> *mut core::ffi::c_void;
    fn ghimd_render_page(
        container: *mut core::ffi::c_void,
        html: *const u8,
        length: usize,
        width: i32,
        height: i32,
    ) -> i32;
    fn ghimd_parse_html(html: *const u8, length: usize) -> Document;
    fn ghimd_dump_dom(root: *mut core::ffi::c_void, out: Out, count: *mut usize);
    /// The document's node, reached through Lexbor's own header in the port.
    fn ghimd_document_root(document: Document) -> *mut core::ffi::c_void;
    /// C++ on the target: a string, a shared pointer and a litehtml colour.
    fn ghimd_cxx_smoke();
    /// WebP in, RGBA out, through the vendored libwebp.
    fn ghimd_image_probe(bytes: *const u8, length: usize);
    /// mbedTLS on this target: the version, and SHA-256 of "abc" checked against
    /// the published digest, so the link is proved rather than assumed.
    fn ghimd_tls_probe();
    /// A page fetched over TLS with the same configuration the probe verified:
    /// headers and body together, or a negative number with the reason already
    /// in the log.
    fn ghimd_https_get(
        host: *const u8,
        host_length: usize,
        path: *const u8,
        path_length: usize,
        out: *mut u8,
        capacity: usize,
    ) -> i32;

}

/// One line of the dump, assembled before it is written.
///
/// The walk hands over a piece at a time - an indent, a node type, a tag, a
/// quote - and each write to the kernel's log arrives with its own prefix, so a
/// dump written piece by piece reads as one fragment per line and no tree at
/// all. The line is built here and written at its newline.
const LINE_BYTES: usize = 192;
static mut LINE: [u8; LINE_BYTES] = [0; LINE_BYTES];
static mut LINE_AT: usize = 0;

/// What the C walk calls for every piece of text it prints.
extern "C" fn emit(text: *const u8, length: usize) {
    // SAFETY: the walk hands back a pointer into its own storage and a length,
    // and this only reads those bytes; the line buffer is this program's own.
    let bytes = unsafe { core::slice::from_raw_parts(text, length) };
    for byte in bytes {
        unsafe {
            if *byte == b'\n' || LINE_AT == LINE_BYTES {
                debug_write(&LINE[..LINE_AT]);
                LINE_AT = 0;
                if *byte == b'\n' {
                    continue;
                }
            }
            LINE[LINE_AT] = *byte;
            LINE_AT += 1;
        }
    }
}



/// The page this program paints: his own site, with its stylesheet inside it,
/// because there is no fetch here yet. It is embedded rather than served, and
/// docs/browser-port.md says why and what that costs.
/* The page the browser is pointed at. It is the links probe while input is
 * being wired: his page draws itself in a canvas, so a click on it has no link
 * to find and could not prove anything about hit-testing. */
/// What has been typed into the field: bytes, and how many. A page's field in a
/// browser with no allocator is a fixed buffer, and a field longer than this is
/// a field this program cannot hold.
static mut FIELD: [u8; 64] = [0; 64];
static mut FIELD_LEN: usize = 0;

const PAGE: &[u8] = include_bytes!("../page/form-probe.html");

/// The site this boot fetches over https. His own, not a fixture: the fixture
/// above is the controlled case, and a page nobody chose proves the transport
/// and nothing about the renderer.
const SITE_HOST: &[u8] = b"youssef-mahesh.pages.dev";
const SITE_PATH: &[u8] = b"/";

/// Where the response's headers end and the page begins. The boundary is the
/// protocol's: an empty line, first occurrence, and everything after it is what
/// the renderer gets.
fn body_of(response: &[u8]) -> Option<&[u8]> {
    let mut at = 0usize;
    while at + 3 < response.len() {
        if &response[at..at + 4] == b"\r\n\r\n" {
            return Some(&response[at + 4..]);
        }
        at += 1;
    }
    None
}
const LINKS: &[u8] = include_bytes!("../page/links-probe.html");
const SECOND: &[u8] = include_bytes!("../page/second.html");
/// His portrait, the same bytes the site serves at
/// /assets/opt/portrait-560.webp. Bundled because this stack has no fetch: the
/// asset travels with the page until a file system and a network are in place.
static PORTRAIT: &[u8] = include_bytes!("../page/portrait-560.webp");
/// The background photograph behind him, and the one the "space" panel uses.
static BACKGROUND: &[u8] = include_bytes!("../page/bg-new-800.webp");
static SPACE: &[u8] = include_bytes!("../page/space-1200.webp");
/// The page's own background: `background:#05060a url(space-2400.webp)` on the
/// root. Without it the hero's left column was a flat #05060a, where his shows
/// the texture of the space photograph through it. Bundled for the same reason
/// as the others - there is no fetch here yet.
static SPACE_WIDE: &[u8] = include_bytes!("../page/space-2400.webp");

/// The typeface, in the image: IBM Plex Sans, the same face the desktop uses.
const FONT: &[u8] = include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf");
/// The Arabic face. Its glyph numbers were baked from these bytes; `install`
/// checks the fingerprint, so a copy that drifted is refused rather than drawn.
const ARABIC: &[u8] = include_bytes!("../../../assets/fonts/IBMPlexSansArabic-Regular.ttf");

/// The surface the page is painted into, which is the screen itself.
static mut TARGET: Option<Surface> = None;

/// The nearest rung of the type ladder, for a size a stylesheet asked for.
///
/// The ladder is the union of what ordinary stylesheets write: the Tailwind
/// scale (12, 14, 16, 18, 20, 24, 30, 36, 48, 60, 72), the Bootstrap one
/// (14, 16, 20, 24, 28, 32, 40) and a hand-written page's habits (12, 13, 14,
/// 15, 16, 18, 20, 24, 32, 36, 48, 64). A page that asks for 66.56 gets 64 and
/// one that asks for 10.5 gets 12: that is the approximation a build-time atlas
/// costs, and runtime rasterisation is the stage that removes it.
fn style_for(px: i32) -> ty::text::Style {
    use ty::text::Style;
    const LADDER: [(i32, Style); 15] = [
        (12, Style::Sans12), (13, Style::Sans13), (14, Style::Sans14),
        (15, Style::Sans15), (16, Style::Sans16), (17, Style::Sans17),
        (18, Style::Sans18), (20, Style::Sans20), (22, Style::Sans22),
        (24, Style::Sans24), (28, Style::Sans28), (32, Style::Sans32),
        (36, Style::Sans36), (48, Style::Sans48), (64, Style::Sans64),
    ];
    let mut best = LADDER[0];
    let mut best_distance = (px - best.0).abs();
    for rung in LADDER {
        let distance = (px - rung.0).abs();
        if distance < best_distance {
            best = rung;
            best_distance = distance;
        }
    }
    best.1
}

/// ---- a blurred shadow -----------------------------------------------------
///
/// The rings this replaces were measured 40 levels off a Gaussian, and the
/// reason is structural: a blur is not a set of rings, it is a convolution of
/// the element's silhouette. With a buffer there is no reason to approximate it.
///
/// The silhouette is a rounded rectangle at the shadow's colour, its coverage
/// kept as one byte per pixel; the blur is three box passes in each direction,
/// which is the standard approximation of a Gaussian - a box of width k applied
/// three times has a variance of 3*(k*k - 1)/12, so for a target sigma the width
/// is sqrt(12*sigma*sigma/3 + 1), rounded to odd. CSS defines a shadow's blur
/// radius as twice its standard deviation, so sigma is blur/2 and the width for
/// blur 16 is sqrt(4*16*16/3 + 1) = 18.5, 19 as an odd width, 9 either side.
///
/// Then it is composited as a colour at alpha * coverage, which is what makes
/// the result a real shadow rather than a stack of translucent rectangles.
static mut SHADOW_BASE: usize = 0;
static mut SHADOW_CAPACITY: usize = 0;
static mut SHADOW_SCRATCH: usize = 0;
static mut SHADOW_SCRATCH_CAPACITY: usize = 0;

/// One channel of coverage for a shadow, blurred, composited under the box.
#[no_mangle]
pub extern "C" fn ghimd_shadow_blur(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    blur: i32,
    rgba: u32,
) {
    if width <= 0 || height <= 0 || blur <= 0 {
        return;
    }
    // SAFETY: called from the container while the frame is drawn, on this thread.
    unsafe {
        let Some(screen) = SCREEN_SURFACE.as_ref() else {
            return;
        };
        let margin = blur;
        let area = screen
            .bounds()
            .intersect(Rect::new(x - margin, y - margin, width + 2 * margin, height + 2 * margin));
        if area.is_empty() {
            return;
        }
        let bytes = (area.w as usize) * (area.h as usize);
        if bytes > LAYER_MAX_BYTES {
            say("shadow: declined, ");
            say_number(bytes);
            say(" bytes of coverage is over the per-layer ceiling\n");
            return;
        }
        if bytes > SHADOW_CAPACITY {
            let used = ARENA_USED.load(Ordering::Relaxed);
            let budget = (ARENA_BYTES - scratch::carved_bytes()) / 4;
            if used + bytes > budget {
                say("shadow: declined, ");
                say_number(bytes);
                say(" bytes would take the arena past a quarter\n");
                return;
            }
            let fresh = ghimd_alloc(bytes) as usize;
            if fresh == 0 {
                say("shadow: declined, the arena refused ");
                say_number(bytes);
                say("\n");
                return;
            }
            SHADOW_BASE = fresh;
            SHADOW_CAPACITY = bytes;
        }
        if bytes > SHADOW_SCRATCH_CAPACITY {
            let fresh = ghimd_alloc(bytes) as usize;
            if fresh == 0 {
                say("shadow: declined, the arena refused a scratch buffer of ");
                say_number(bytes);
                say("\n");
                return;
            }
            SHADOW_SCRATCH = fresh;
            SHADOW_SCRATCH_CAPACITY = bytes;
        }
        let coverage = SHADOW_BASE as *mut u8;
        let w = area.w;
        let h = area.h;
        // The silhouette: 255 inside the rounded rectangle, 0 outside.
        let mut r = radius;
        if r > w / 2 {
            r = w / 2;
        }
        if r > h / 2 {
            r = h / 2;
        }
        for row in 0..h {
            for column in 0..w {
                let px = area.x + column;
                let py = area.y + row;
                let inside = px >= x && px < x + width && py >= y && py < y + height;
                let mut value = 0u8;
                if inside {
                    let mut covered = true;
                    if r > 0 {
                        let cx = if px < x + r {
                            Some((x + r) as i64)
                        } else if px >= x + width - r {
                            Some((x + width - r - 1) as i64)
                        } else {
                            None
                        };
                        let cy = if py < y + r {
                            Some((y + r) as i64)
                        } else if py >= y + height - r {
                            Some((y + height - r - 1) as i64)
                        } else {
                            None
                        };
                        if let (Some(cx), Some(cy)) = (cx, cy) {
                            let dx = px as i64 - cx;
                            let dy = py as i64 - cy;
                            if dx * dx + dy * dy > (r as i64) * (r as i64) {
                                covered = false;
                            }
                        }
                    }
                    if covered {
                        value = 255;
                    }
                }
                *coverage.add((row * w + column) as usize) = value;
            }
        }
        // Three box passes each way. The width comes from the sigma the CSS blur
        // radius implies, and it is forced odd so the kernel is centred.
        // The width, in integers. sigma is blur/2, and a box of width k applied
        // three times has variance 3*(k*k-1)/12, so k is the smallest integer
        // with k*k >= 4*sigma*sigma + 1, forced odd so the kernel is centred.
        //
        // Integer arithmetic on purpose: the first version called the port's
        // sqrtf and got 257 back where 16.03 was asked for, which widened the
        // kernel to the whole buffer and turned a shadow into a flat band. A
        // blur that silently stops being a blur is exactly the kind of fault
        // that looks plausible in a frame.
        let mut k = 1;
        while k * k < blur * blur + 1 {
            k += 1;
        }
        if k % 2 == 0 {
            k += 1;
        }
        let half = k / 2;
        // Three passes each way - six in all, alternating between the buffer and
        // its scratch so a pass never reads a pixel it has already written, and
        // an even count leaves the result back in `coverage`. Three is the
        // standard count: a box of width k has variance (k*k-1)/12, so three
        // passes give the target sigma exactly, and more passes would widen it
        // (nine each way was measured at sigma 14.7 where 8 was asked for).
        let scratch = SHADOW_SCRATCH as *mut u8;
        box_pass(coverage, scratch, w, h, half, true);
        box_pass(scratch, coverage, w, h, half, false);
        box_pass(coverage, scratch, w, h, half, false);
        box_pass(scratch, coverage, w, h, half, true);
        box_pass(coverage, scratch, w, h, half, true);
        box_pass(scratch, coverage, w, h, half, false);
        // Composite: the shadow's colour at alpha * coverage, over the screen.
        let colour_r = ((rgba >> 24) & 0xFF) as u32;
        let colour_g = ((rgba >> 16) & 0xFF) as u32;
        let colour_b = ((rgba >> 8) & 0xFF) as u32;
        let colour_a = rgba & 0xFF;
        for row in 0..h {
            for column in 0..w {
                let cover = *coverage.add((row * w + column) as usize) as u32;
                if cover == 0 {
                    continue;
                }
                let alpha = colour_a * cover / 255;
                if alpha == 0 {
                    continue;
                }
                let px = area.x + column;
                let py = area.y + row;
                let under = screen.read(px, py);
                let mix = |fg: u32, bg: u8| {
                    ((fg * alpha + bg as u32 * (255 - alpha)) / 255) as u8
                };
                screen.write(
                    px,
                    py,
                    Color {
                        r: mix(colour_r, under.r),
                        g: mix(colour_g, under.g),
                        b: mix(colour_b, under.b),
                        a: 255,
                    },
                );
            }
        }
    }
}

/// One box blur pass over a coverage buffer, horizontally or vertically.
fn box_pass(source: *const u8, target: *mut u8, width: i32, height: i32, half: i32,
            horizontal: bool) {
    if half <= 0 {
        // Nothing to blur: the pass is a copy, which keeps the alternation honest.
        unsafe { core::ptr::copy_nonoverlapping(source, target, (width * height) as usize) };
        return;
    }
    let span = 2 * half + 1;
    let (outer, inner) = if horizontal { (height, width) } else { (width, height) };
    // A row at a time, with a running sum: the edges clamp to the border pixel,
    // which is what keeps a silhouette's own edge from darkening.
    for line in 0..outer {
        let mut sum: i32 = 0;
        let at = |index: i32| -> usize {
            let clamped = if index < 0 {
                0
            } else if index >= inner {
                inner - 1
            } else {
                index
            };
            if horizontal {
                (line * width + clamped) as usize
            } else {
                (clamped * width + line) as usize
            }
        };
        for index in -half..=half {
            sum += unsafe { *source.add(at(index)) } as i32;
        }
        for index in 0..inner {
            unsafe { *target.add(at(index)) = (sum / span) as u8 };
            sum -= unsafe { *source.add(at(index - half)) } as i32;
            sum += unsafe { *source.add(at(index + half + 1)) } as i32;
        }
    }
}

/// ---- the offscreen layer -------------------------------------------------
///
/// One buffer per open opacity group, painted by the same calls that paint the
/// screen and composited onto it once. Why it exists, what it may cost, and the
/// four customers it is for are in docs/browser-offscreen-layer.md.
///
/// Two things about the buffer are deliberate and worth reading before changing
/// them. It is **reused** rather than allocated per element: the arena is a bump
/// allocator with no free, so a layer per element would leak the page's memory
/// one group at a time. And it **starts as a copy of the screen underneath it**,
/// so a pixel the group never paints composites to exactly the value that was
/// already there - the blend's identity, not an approximation of it, which is
/// what makes an opaque layer byte identical to no layer at all.
const LAYER_MAX: usize = 2;
/// No single layer larger than this, and nothing that takes the browser past a
/// quarter of the arena it was granted. Both limits are checked where the
/// allocation happens, not assumed from the machine this was written on.
const LAYER_MAX_BYTES: usize = 8 * 1024 * 1024;
/// A MEASUREMENT SWITCH, and it must be 0 in any build anyone uses.
///
/// The fallback - a union too big for the budget falls back to the element's own
/// box - cannot be reached on a 1280x800 screen, where the largest possible
/// union is 4 MB, half the real ceiling. A code path whose first run is in front
/// of a person is not a code path anyone should trust, so this exists to lower
/// the ceiling for one build, one boot and one frame, and the probe that uses it
/// says so in its header. When it is not 0 the serial line says so too, before
/// anything is drawn, so a frame can never be mistaken for a test of the real
/// budget.
const LAYER_CEILING_FOR_MEASUREMENT: usize = 0;

static mut SCREEN_SURFACE: Option<Surface> = None;
static mut LAYER_DEPTH: usize = 0;
static mut LAYER_BASE: [usize; LAYER_MAX] = [0; LAYER_MAX];
static mut LAYER_CAPACITY: [usize; LAYER_MAX] = [0; LAYER_MAX];
static mut LAYER_RECT: [Rect; LAYER_MAX] = [Rect::NOTHING; LAYER_MAX];
static mut LAYER_ALPHA: [u8; LAYER_MAX] = [255; LAYER_MAX];
static mut LAYER_ELEMENT: [usize; LAYER_MAX] = [0; LAYER_MAX];

/// A mask's coverage for the layer that is open, as a ramp along an axis.
///
/// The layer is seeded from the screen, so a per-pixel alpha is exactly a mask
/// multiply: a pixel the subtree painted composites as layer*coverage +
/// screen*(1-coverage), and a pixel it never painted gives back the screen
/// unchanged. A mask therefore needs no compositing path of its own - it is the
/// layer's alpha, made per-pixel instead of constant.
/// The filter a layer carries, decided by the port before the layer opens.
///
/// 0 none, 1 blur. The blur is the customer the layer's design had to change
/// for: a convolution over a screen-seeded buffer would mix the background into
/// the element, so a filtered layer also carries a coverage plane and blurs
/// premultiplied content. See docs/browser-offscreen-layer.md.
/// Set to true for one boot when the coverage plane is in question: prints the
/// first six mark_cover calls with depth, kind, coordinates and size. Off in any
/// build anyone uses - it is a question, not a feature.
const COVER_TRACE: bool = false;
static mut COVER_CALLS: usize = 0;
static mut FILTER_KIND: i32 = 0;
static mut FILTER_BLUR: i32 = 0;
static mut LAYER_FILTER: [i32; LAYER_MAX] = [0; LAYER_MAX];
static mut LAYER_BLUR: [i32; LAYER_MAX] = [0; LAYER_MAX];
static mut LAYER_COVER: [usize; LAYER_MAX] = [0; LAYER_MAX];
static mut LAYER_COVER_CAPACITY: [usize; LAYER_MAX] = [0; LAYER_MAX];
static mut FILTER_PLANE: usize = 0;
static mut FILTER_PLANE_CAPACITY: usize = 0;
static mut FILTER_SCRATCH: usize = 0;
static mut FILTER_SCRATCH_CAPACITY: usize = 0;

/// The port says what filter the layer that is about to open carries.
/// Integers only: no float crosses this boundary (docs/browser-port.md).
#[no_mangle]
pub extern "C" fn ghimd_layer_filter(kind: i32, blur: i32) -> i32 {
    // SAFETY: called from the container while the frame is drawn, on this thread.
    unsafe {
        FILTER_BLUR = if blur < 0 { 0 } else if blur > 64 { 64 } else { blur };
        /* A zero blur is the identity, and the identity is what the layer already
         * does at full strength: it is not a filter path at all. Treating it as
         * one made blur(0) composite nothing and the control box vanish. */
        FILTER_KIND = if kind == 1 && FILTER_BLUR > 0 { 1 } else { 0 };
        FILTER_KIND
    }
}

/// Marks the pixels a paint call covers, for a layer that carries a filter.
/// The granularity is the call's rectangle, not the antialiased edge of what it
/// drew, and that is a stated approximation: text inside a filtered element
/// covers its glyph boxes, not its glyph shapes.
#[inline]
unsafe fn mark_cover(x: i32, y: i32, width: i32, height: i32) {
    /* MEASUREMENT, removed once the question it answers is settled: how many
     * times this is reached, from where, and in which coordinate space. A mark
     * on a path that is not drawing, or one that lands outside the plane,
     * would each explain a mostly-black page. */
    COVER_CALLS += 1;
    if COVER_TRACE && COVER_CALLS <= 6 {
        say("cover call ");
        say_number(COVER_CALLS);
        say(" depth ");
        say_number(LAYER_DEPTH);
        say(" kind ");
        say_number(FILTER_KIND as usize);
        say(" at ");
        say_number(x as usize);
        say(",");
        say_number(y as usize);
        say(" size ");
        say_number(width as usize);
        say(",");
        say_number(height as usize);
        say("\n");
    }
    if LAYER_DEPTH == 0 {
        return;
    }
    /* The layer's own filter, not the pending one: layer_open consumes the
     * pending filter into the slot before a single pixel is painted, so a check
     * against FILTER_KIND here marked nothing at all and the blurred box came
     * out as a hole in the page. */
    let slot = LAYER_DEPTH - 1;
    if LAYER_FILTER[slot] == 0 {
        return;
    }
    let base = LAYER_COVER[slot] as *mut u8;
    if base == core::ptr::null_mut() {
        return;
    }
    let rect = LAYER_RECT[slot];
    let area = rect.intersect(Rect::new(x, y, width, height));
    if area.is_empty() {
        return;
    }
    for row in area.y..area.bottom() {
        let line = base.add(((row - rect.y) * rect.w + (area.x - rect.x)) as usize);
        for index in 0..area.w {
            *line.add(index as usize) = 255;
        }
    }
}

static mut MASK_ACTIVE: bool = false;
static mut MASK_ORIGIN_X: i32 = 0;
static mut MASK_ORIGIN_Y: i32 = 0;
static mut MASK_AXIS_X: i32 = 0;
static mut MASK_AXIS_Y: i32 = 0;
/* Offsets in thousandths of the gradient line: an integer on the wire, because
 * a float argument crossing this boundary did not survive - the first call of
 * this kind arrived with the pointer arguments shifted, so the mask was
 * declined with "mask took 0" while both sides said the parse had succeeded.
 * Integers are what every other extern here passes, and they arrive. */
static mut MASK_OFFSETS: [i32; 16] = [0; 16];
static mut MASK_ALPHAS: [u8; 16] = [0; 16];
static mut MASK_COUNT: usize = 0;

/// The ramp a mask's gradient resolves to, for the layer that is open now.
#[no_mangle]
pub extern "C" fn ghimd_layer_mask(
    origin_x: i32,
    origin_y: i32,
    axis_x: i32,
    axis_y: i32,
    offsets: *const i32,
    alphas: *const u8,
    count: i32,
) -> i32 {
    if offsets.is_null() || alphas.is_null() || count <= 0 {
        return 0;
    }
    let count = if count > 16 { 16 } else { count as usize };
    // SAFETY: the container hands two arrays of `count` entries.
    unsafe {
        for index in 0..count {
            MASK_OFFSETS[index] = *offsets.add(index);
            MASK_ALPHAS[index] = *alphas.add(index);
        }
        MASK_COUNT = count;
        MASK_ORIGIN_X = origin_x;
        MASK_ORIGIN_Y = origin_y;
        MASK_AXIS_X = axis_x;
        MASK_AXIS_Y = axis_y;
        MASK_ACTIVE = true;
    }
    1
}

/// The C++ to Rust boundary, measured at boot rather than assumed.
///
/// x86_64-unknown-none defaults to a soft-float ABI, so floats cross in the
/// general registers while this tree's C++ - and every other x86-64 compiler -
/// sends them in xmm. The tree's config turns soft-float off; this function
/// exists so that a build which loses that flag says so on the serial line
/// instead of quietly handing shifted arguments to something that then reports
/// success. Called once at startup with 1.5f, -2.25f and 7.
#[no_mangle]
pub extern "C" fn ghimd_abi_check(a: f32, b: f32, c: i32) -> i32 {
    if a == 1.5 && b == -2.25 && c == 7 {
        1
    } else {
        0
    }
}

/// The mask's alpha at one pixel, 0..255.
#[inline]
unsafe fn mask_coverage(x: i32, y: i32) -> u32 {
    let axis_x = MASK_AXIS_X as f32;
    let axis_y = MASK_AXIS_Y as f32;
    let length2 = axis_x * axis_x + axis_y * axis_y;
    if length2 <= 0.0001 || MASK_COUNT == 0 {
        return 255;
    }
    let t = (((x as f32 + 0.5) - MASK_ORIGIN_X as f32) * axis_x
        + ((y as f32 + 0.5) - MASK_ORIGIN_Y as f32) * axis_y)
        / length2;
    if t <= MASK_OFFSETS[0] as f32 / 1000.0 {
        return MASK_ALPHAS[0] as u32;
    }
    for index in 1..MASK_COUNT {
        if t <= MASK_OFFSETS[index] as f32 / 1000.0 {
            let from_offset = MASK_OFFSETS[index - 1] as f32 / 1000.0;
            let span = MASK_OFFSETS[index] as f32 / 1000.0 - from_offset;
            let fraction = if span <= 0.0 { 1.0 } else { (t - from_offset) / span };
            let from = MASK_ALPHAS[index - 1] as f32;
            let to = MASK_ALPHAS[index] as f32;
            let value = from + (to - from) * fraction;
            return if value < 0.0 { 0 } else if value > 255.0 { 255 } else { value as u32 };
        }
    }
    MASK_ALPHAS[MASK_COUNT - 1] as u32
}

/// Opens a group for `element`: 1 when a layer was started, 0 when it was
/// declined, and a decline always says which element, why, and how big.
/// Tries to open a layer over `rect`. Returns 0 and says why when it cannot.
unsafe fn layer_open(element: usize, mut rect: Rect, alpha: i32, what: &str) -> i32 {
    /* A filtered layer is padded by the radius, with the padding seeded from the
     * screen like everything else, because a convolution reads pixels outside
     * the element and a buffer that stops at the element's edge does not show a
     * smaller blur - it shows a cut-off one. */
    let pad = if FILTER_KIND == 1 { FILTER_BLUR } else { 0 };
    if pad > 0 {
        rect = Rect::new(rect.x - pad, rect.y - pad, rect.w + 2 * pad, rect.h + 2 * pad);
        if let Some(screen) = SCREEN_SURFACE.as_ref() {
            rect = rect.intersect(screen.bounds());
        }
    }
    if rect.is_empty() {
        say("layer: declined, the ");
        say(what);
        say(" box is empty or off the screen\n");
        return 0;
    }
    let bytes = (rect.w as usize) * (rect.h as usize) * 4;
    let ceiling = if LAYER_CEILING_FOR_MEASUREMENT > 0 {
        LAYER_CEILING_FOR_MEASUREMENT
    } else {
        LAYER_MAX_BYTES
    };
    if bytes > ceiling {
        say("layer: declined, the ");
        say(what);
        say(" box is ");
        say_number(bytes);
        say(" bytes, over the per-layer ceiling\n");
        return 0;
    }
    let slot = LAYER_DEPTH;
    if bytes > LAYER_CAPACITY[slot] {
        let used = ARENA_USED.load(Ordering::Relaxed);
        let budget = (ARENA_BYTES - scratch::carved_bytes()) / 4;
        if used + bytes > budget {
            say("layer: declined, the ");
            say(what);
            say(" box is ");
            say_number(bytes);
            say(" bytes and would take the arena past a quarter, used ");
            say_number(used);
            say(" of ");
            say_number(budget);
            say("\n");
            return 0;
        }
        let fresh = ghimd_alloc(bytes) as usize;
        if fresh == 0 {
            say("layer: declined, the arena refused ");
            say_number(bytes);
            say(" bytes\n");
            return 0;
        }
        LAYER_BASE[slot] = fresh;
        LAYER_CAPACITY[slot] = bytes;
    }
    let screen = SCREEN_SURFACE.as_ref().unwrap();
    let layer = Surface::from_buffer(
        LAYER_BASE[slot] as *mut u32,
        rect.w as usize,
        rect.h as usize,
        screen.format,
    )
    .with_origin(rect.x, rect.y);
    for row in rect.y..rect.bottom() {
        for column in rect.x..rect.right() {
            layer.write(column, row, screen.read(column, row));
        }
    }
    /* The coverage plane: 255 where a paint call put something down. It is what
     * makes a convolution mean "this element's content" rather than "everything
     * that was on the screen here". */
    if FILTER_KIND == 1 {
        let cover_bytes = (rect.w as usize) * (rect.h as usize);
        if cover_bytes > LAYER_COVER_CAPACITY[slot] {
            let fresh = ghimd_alloc(cover_bytes) as usize;
            if fresh == 0 {
                say("layer: declined, the arena refused a coverage plane of ");
                say_number(cover_bytes);
                say("\n");
                FILTER_KIND = 0;
                return 0;
            }
            LAYER_COVER[slot] = fresh;
            LAYER_COVER_CAPACITY[slot] = cover_bytes;
        }
        core::ptr::write_bytes(LAYER_COVER[slot] as *mut u8, 0, cover_bytes);
    }
    LAYER_FILTER[slot] = FILTER_KIND;
    LAYER_BLUR[slot] = FILTER_BLUR;
    FILTER_KIND = 0;
    TARGET = Some(layer);
    LAYER_RECT[slot] = rect;
    LAYER_ALPHA[slot] = if alpha < 0 {
        0
    } else if alpha > 255 {
        255
    } else {
        alpha as u8
    };
    LAYER_ELEMENT[slot] = element;
    LAYER_DEPTH = slot + 1;
    1
}

#[no_mangle]
pub extern "C" fn ghimd_layer_begin(
    element: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    fallback_x: i32,
    fallback_y: i32,
    fallback_width: i32,
    fallback_height: i32,
    alpha: i32,
) -> i32 {
    // SAFETY: called from the container while the frame is being drawn, on this
    // thread, and every table it touches is written only here.
    unsafe {
        if LAYER_DEPTH >= LAYER_MAX {
            say("layer: declined, nested deeper than ");
            say_number(LAYER_MAX);
            say(" layers\n");
            return 0;
        }
        if SCREEN_SURFACE.is_none() {
            say("layer: declined, there is no screen to composite onto\n");
            return 0;
        }
        let screen = SCREEN_SURFACE.as_ref().unwrap();
        // The group must cover everything its descendants paint, so the union
        // is tried first. A positioned descendant can sit anywhere on the page,
        // which makes the union most of the screen; when that does not fit, the
        // element's own box is used instead and the overhang is clipped by the
        // layer. A modal that is half strength except for a clipped overhang
        // still reads as a modal, while an element with no opacity at all does
        // not - so the fallback is the second try, not a decline.
        let subtree = screen.bounds().intersect(Rect::new(x, y, width, height));
        if layer_open(element, subtree, alpha, "subtree") == 1 {
            return 1;
        }
        if LAYER_DEPTH >= LAYER_MAX {
            return 0;
        }
        let own = screen.bounds().intersect(Rect::new(
            fallback_x,
            fallback_y,
            fallback_width,
            fallback_height,
        ));
        if own == subtree {
            return 0;
        }
        say("layer: falling back to the element's own box, the overhang will be clipped\n");
        layer_open(element, own, alpha, "element")
    }
}

/// Blurs a filtered layer's content and composites it over the parent.
///
/// Premultiplied on purpose: a box blur is a weighted sum, and summing straight
/// colour weights an absent pixel's colour into the result. Three box passes
/// each way, the same kernel the shadow uses and the same integer width rule, so
/// there is one blur in this program and not two.
unsafe fn blur_composite(layer: &Surface, parent: &mut Surface, rect: Rect, cover: *const u8,
                         blur: i32) {
    let w = rect.w;
    let h = rect.h;
    if w <= 0 || h <= 0 || blur <= 0 || cover.is_null() {
        return;
    }
    let pixels = (w as usize) * (h as usize);
    let need = pixels * 4;
    let used = ARENA_USED.load(Ordering::Relaxed);
    let budget = (ARENA_BYTES - scratch::carved_bytes()) / 4;
    if used + need * 2 > budget {
        say("filter: declined, ");
        say_number(need * 2);
        say(" bytes would take the arena past a quarter\n");
        return;
    }
    if need > FILTER_PLANE_CAPACITY {
        let fresh = ghimd_alloc(need) as usize;
        if fresh == 0 {
            say("filter: declined, the arena refused ");
            say_number(need);
            say(" bytes\n");
            return;
        }
        FILTER_PLANE = fresh;
        FILTER_PLANE_CAPACITY = need;
    }
    if need > FILTER_SCRATCH_CAPACITY {
        let fresh = ghimd_alloc(need) as usize;
        if fresh == 0 {
            say("filter: declined, the arena refused a scratch buffer of ");
            say_number(need);
            say("\n");
            return;
        }
        FILTER_SCRATCH = fresh;
        FILTER_SCRATCH_CAPACITY = need;
    }
    let planes = FILTER_PLANE as *mut u8;
    let scratch = FILTER_SCRATCH as *mut u8;
    for row in 0..h {
        for column in 0..w {
            let px = rect.x + column;
            let py = rect.y + row;
            let index = (row * w + column) as usize;
            let a = *cover.add(index) as u32;
            let colour = layer.read(px, py);
            *planes.add(index) = ((colour.r as u32 * a) / 255) as u8;
            *planes.add(pixels + index) = ((colour.g as u32 * a) / 255) as u8;
            *planes.add(2 * pixels + index) = ((colour.b as u32 * a) / 255) as u8;
            *planes.add(3 * pixels + index) = a as u8;
        }
    }
    let mut k = 1;
    while k * k < blur * blur + 1 {
        k += 1;
    }
    if k % 2 == 0 {
        k += 1;
    }
    let half = k / 2;
    for plane_index in 0..4 {
        let plane = planes.add(plane_index * pixels);
        let other = scratch.add(plane_index * pixels);
        box_pass(plane, other, w, h, half, true);
        box_pass(other, plane, w, h, half, true);
        box_pass(plane, other, w, h, half, true);
        box_pass(other, plane, w, h, half, false);
        box_pass(plane, other, w, h, half, false);
        box_pass(other, plane, w, h, half, false);
    }
    for row in 0..h {
        for column in 0..w {
            let index = (row * w + column) as usize;
            let alpha = *planes.add(3 * pixels + index) as u32;
            if alpha == 0 {
                continue;
            }
            let px = rect.x + column;
            let py = rect.y + row;
            let red = (*planes.add(index) as u32 * 255 / alpha).min(255) as u8;
            let green = (*planes.add(pixels + index) as u32 * 255 / alpha).min(255) as u8;
            let blue = (*planes.add(2 * pixels + index) as u32 * 255 / alpha).min(255) as u8;
            let under = parent.read(px, py);
            let mix = |fg: u8, bg: u8| ((fg as u32 * alpha + bg as u32 * (255 - alpha)) / 255) as u8;
            parent.write(
                px,
                py,
                Color {
                    r: mix(red, under.r),
                    g: mix(green, under.g),
                    b: mix(blue, under.b),
                    a: 255,
                },
            );
        }
    }
}

/// Closes the group and composites it, at the group's alpha, onto whatever it
/// was opened over.
#[no_mangle]
pub extern "C" fn ghimd_layer_end(element: usize) {
    // SAFETY: as above.
    unsafe {
        if LAYER_DEPTH == 0 {
            say("layer: pop with nothing open\n");
            return;
        }
        let slot = LAYER_DEPTH - 1;
        LAYER_DEPTH = slot;
        if LAYER_ELEMENT[slot] != element {
            say("layer: pop for a different element than the push\n");
        }
        let rect = LAYER_RECT[slot];
        let group_alpha = LAYER_ALPHA[slot] as u32;
        let filter = LAYER_FILTER[slot];
        LAYER_FILTER[slot] = 0;
        let masked = MASK_ACTIVE;
        let Some(screen) = SCREEN_SURFACE.as_ref() else {
            return;
        };
        let layer = Surface::from_buffer(
            LAYER_BASE[slot] as *mut u32,
            rect.w as usize,
            rect.h as usize,
            screen.format,
        )
        .with_origin(rect.x, rect.y);
        let parent = if slot == 0 {
            screen.view()
        } else {
            let below = LAYER_RECT[slot - 1];
            Surface::from_buffer(
                LAYER_BASE[slot - 1] as *mut u32,
                below.w as usize,
                below.h as usize,
                screen.format,
            )
            .with_origin(below.x, below.y)
        };
        if filter == 1 {
            let cover = LAYER_COVER[slot] as *const u8;
            let mut parent = parent;
            blur_composite(&layer, &mut parent, rect, cover, LAYER_BLUR[slot]);
            TARGET = Some(parent);
            return;
        }
        if group_alpha > 0 || masked {
            for row in rect.y..rect.bottom() {
                for column in rect.x..rect.right() {
                    let alpha = if masked {
                        mask_coverage(column, row) * group_alpha / 255
                    } else {
                        group_alpha
                    };
                    if alpha == 0 {
                        continue;
                    }
                    let foreground = layer.read(column, row);
                    if alpha >= 255 {
                        parent.write(column, row, foreground);
                    } else {
                        let under = parent.read(column, row);
                        let mix = |fg: u8, bg: u8| {
                            ((fg as u32 * alpha + bg as u32 * (255 - alpha)) / 255) as u8
                        };
                        parent.write(
                            column,
                            row,
                            Color {
                                r: mix(foreground.r, under.r),
                                g: mix(foreground.g, under.g),
                                b: mix(foreground.b, under.b),
                                a: 255,
                            },
                        );
                    }
                }
            }
        }
        TARGET = Some(parent);
        MASK_ACTIVE = false;
    }
}

/// The clip-path a clip-path element pushed, as runs of x per row.
///
/// A clip path is not drawn; it decides what everything else may draw. The
/// shape lives in the port, which parses it, and arrives here as one row at a
/// time because that is the only form a rasteriser with no per-pixel clip can
/// honour exactly: a row of a shape is a handful of spans, and a span is what
/// `fill_span` already draws.
///
/// The table is the *effective* clip - the intersection of every clip-path
/// open at that moment - so the painters here do not need to know that clip
/// paths nest. `CLIP_ROWS` of 0 means nothing is clipped, which is the state a
/// frame is painted in almost all of the time.
const CLIP_ROW_CAPACITY: usize = 1024;
const CLIP_MAX_RUNS: usize = 4;

static mut CLIP_FIRST: i32 = 0;
static mut CLIP_ROWS: i32 = 0;
static mut CLIP_LEFT: i32 = 0;
static mut CLIP_RIGHT: i32 = 0;
static mut CLIP_FROM: [[i32; CLIP_MAX_RUNS]; CLIP_ROW_CAPACITY] = [[0; CLIP_MAX_RUNS]; CLIP_ROW_CAPACITY];
static mut CLIP_TO: [[i32; CLIP_MAX_RUNS]; CLIP_ROW_CAPACITY] = [[0; CLIP_MAX_RUNS]; CLIP_ROW_CAPACITY];
static mut CLIP_COUNT: [u8; CLIP_ROW_CAPACITY] = [0; CLIP_ROW_CAPACITY];

/// No clip: everything may draw anywhere on the surface.
#[no_mangle]
pub extern "C" fn ghimd_clip_clear() {
    // SAFETY: the container sets this between paint operations, on this thread.
    unsafe { CLIP_ROWS = 0 };
}

/// The effective clip, `rows` rows of up to four runs each, starting at
/// `first_row`, with the bounding box the whole shape fits in.
#[no_mangle]
pub extern "C" fn ghimd_clip_set(
    first_row: i32,
    rows: i32,
    from: *const i32,
    to: *const i32,
    counts: *const u8,
    left: i32,
    right: i32,
) {
    if rows <= 0 || from.is_null() || to.is_null() || counts.is_null() {
        // SAFETY: as above.
        unsafe { CLIP_ROWS = 0 };
        return;
    }
    let rows = rows.min(CLIP_ROW_CAPACITY as i32);
    // SAFETY: the container hands three arrays of `rows` entries each, and the
    // loop stays inside both those and the tables here.
    unsafe {
        for row in 0..rows as usize {
            for run in 0..CLIP_MAX_RUNS {
                CLIP_FROM[row][run] = *from.add(row * CLIP_MAX_RUNS + run);
                CLIP_TO[row][run] = *to.add(row * CLIP_MAX_RUNS + run);
            }
            CLIP_COUNT[row] = *counts.add(row);
        }
        CLIP_FIRST = first_row;
        CLIP_ROWS = rows;
        CLIP_LEFT = left;
        CLIP_RIGHT = right;
    }
}

/// Whether anything is clipped at all, which is the fast path.
#[inline]
fn clip_is_active() -> bool {
    // SAFETY: written only by the functions above, between paint operations.
    unsafe { CLIP_ROWS > 0 }
}

/// The row's runs, as (index into the tables, how many).
#[inline]
fn clip_row(y: i32) -> (usize, u8) {
    // SAFETY: as above.
    unsafe {
        let index = y - CLIP_FIRST;
        if index < 0 || index >= CLIP_ROWS {
            return (0, 0);
        }
        (index as usize, CLIP_COUNT[index as usize])
    }
}

/// Whether one pixel is inside the clip.
#[inline]
fn clip_covers(x: i32, y: i32) -> bool {
    let (index, count) = clip_row(y);
    // SAFETY: as above; `index` is a row this table holds.
    unsafe {
        for run in 0..count as usize {
            if x >= CLIP_FROM[index][run] && x < CLIP_TO[index][run] {
                return true;
            }
        }
    }
    false
}

/// litehtml's fill, into the screen.
#[no_mangle]
pub extern "C" fn ghimd_paint_rect(x: i32, y: i32, width: i32, height: i32, rgba: u32) {
    // SAFETY: the container only paints while the frame is being drawn, on this
    // thread, into the surface set up in `_start`.
    unsafe {
        mark_cover(x, y, width, height);
        if let Some(surface) = TARGET.as_ref() {
            let color = Color {
                r: ((rgba >> 24) & 0xFF) as u8,
                g: ((rgba >> 16) & 0xFF) as u8,
                b: ((rgba >> 8) & 0xFF) as u8,
                a: (rgba & 0xFF) as u8,
            };
            if !clip_is_active() {
                surface.fill_rect(Rect::new(x, y, width, height), color);
                return;
            }
            // Under a clip a rectangle is not a rectangle: it is the part of
            // one the shape keeps, row by row. A full-screen background under a
            // circle is 800 rows of one span each, which is what a clip costs.
            let area = surface.bounds().intersect(Rect::new(x, y, width, height));
            if area.is_empty() || color.a == 0 {
                return;
            }
            for row in area.y..area.bottom() {
                let (index, count) = clip_row(row);
                for run in 0..count as usize {
                    let from = CLIP_FROM[index][run].max(area.x);
                    let to = CLIP_TO[index][run].min(area.right());
                    if to > from {
                        surface.fill_span(row, from, to, color);
                    }
                }
            }
        }
    }
}

/// litehtml's photograph: scaled RGBA, alpha-blended into the screen.
///
/// Nearest-neighbour on purpose: the page asks for 560x700 at 560x700, and a
/// filter that is not there is a filter nobody measured. Alpha is composited
/// over what is already on the screen, which is what a portrait with a
/// transparent background needs.
#[no_mangle]
pub extern "C" fn ghimd_paint_image(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    pixels: *const u8,
    source_width: i32,
    source_height: i32,
) {
    if width <= 0 || height <= 0 || source_width <= 0 || source_height <= 0 || pixels.is_null() {
        return;
    }
    // SAFETY: the container decoded this buffer and keeps it alive for the
    // whole paint; the length is the stride the decoder wrote.
    let source = unsafe {
        core::slice::from_raw_parts(pixels, (source_width as usize) * (source_height as usize) * 4)
    };
    unsafe {
        if let Some(surface) = TARGET.as_ref() {
            let clip = surface.bounds().intersect(Rect::new(x, y, width, height));
            for row in clip.y..clip.y + clip.h {
                let sy = ((row - y) as i64 * source_height as i64 / height as i64) as i32;
                for column in clip.x..clip.x + clip.w {
                    if clip_is_active() && !clip_covers(column, row) {
                        continue;
                    }
                    let sx = ((column - x) as i64 * source_width as i64 / width as i64) as i32;
                    let at = ((sy * source_width + sx) * 4) as usize;
                    let alpha = source[at + 3] as u32;
                    if alpha == 0 {
                        continue;
                    }
                    let under = surface.read(column, row);
                    let blend = |foreground: u8, background: u8| -> u8 {
                        ((foreground as u32 * alpha + background as u32 * (255 - alpha)) / 255) as u8
                    };
                    surface.write(
                        column,
                        row,
                        Color {
                            r: blend(source[at], under.r),
                            g: blend(source[at + 1], under.g),
                            b: blend(source[at + 2], under.b),
                            a: 255,
                        },
                    );
                }
            }
        }
    }
}

/// The bytes of an image the page names, if this build carries them.
///
/// The page is a bundle: his stylesheet inlined, and the photograph beside it,
/// because there is no fetch in this stack yet. The lookup is by name so that
/// the day a file system or a network arrives, only this function changes.
#[no_mangle]
pub extern "C" fn ghimd_image_bytes(
    url: *const u8,
    url_length: usize,
    bytes: *mut *const u8,
    length: *mut usize,
) -> i32 {
    let name = unsafe { core::slice::from_raw_parts(url, url_length) };
    let bundle: [(&[u8], &[u8]); 4] = [
        (b"portrait-560", PORTRAIT),
        (b"bg-new-800", BACKGROUND),
        (b"space-1200", SPACE),
        (b"space-2400", SPACE_WIDE),
    ];
    for (needle, asset) in bundle {
        if name.len() < needle.len() {
            continue;
        }
        for start in 0..=name.len() - needle.len() {
            if &name[start..start + needle.len()] == needle {
                unsafe {
                    *bytes = asset.as_ptr();
                    *length = asset.len();
                }
                // Said out loud, because a stand-in that looks like a fetch is
                // the kind of lie that is hard to see later: this image did not
                // come from the server the page came from.
                say("image: substituted from the bundle, ");
                say(core::str::from_utf8(name).unwrap_or("a name that is not text"));
                say("\n");
                return 1;
            }
        }
    }
    0
}

/// litehtml's text, through the same type the desktop draws with.
#[no_mangle]
/// The visual order of one line's items, for litehtml's line box.
///
/// `text` is the line's text parts concatenated in logical order, `ends[i]` is
/// the byte offset where item i ends, and `order` is filled with the item
/// indices left to right. The items are not joined and nothing about them
/// changes here - only which of them comes first.
#[no_mangle]
pub extern "C" fn ghimd_bidi_order(
    text: *const u8,
    length: i32,
    ends: *const i32,
    count: i32,
    right_to_left: i32,
    order: *mut i32,
) {
    if text.is_null() || ends.is_null() || order.is_null() || count <= 0 || length <= 0 {
        return;
    }
    // SAFETY: litehtml passes its own line's buffers, valid for this call.
    let bytes = unsafe { core::slice::from_raw_parts(text, length as usize) };
    let Ok(line) = core::str::from_utf8(bytes) else {
        return;
    };
    let count = count as usize;
    let ends = unsafe { core::slice::from_raw_parts(ends, count) };
    let order = unsafe { core::slice::from_raw_parts_mut(order, count) };
    let items = ty::text::item_visual_order(line, ends, right_to_left == 0);
    for index in 0..count {
        order[index] = items.get(index).copied().unwrap_or(index as i32);
    }
}

/// The direction of the text run the container is about to draw, set by the port
/// from the element's `direction` or its `dir` attribute (patch 0009).
static mut TEXT_RTL: i32 = 0;

/// The port says which way the next text run reads.
#[no_mangle]
pub extern "C" fn ghimd_set_text_direction(right_to_left: i32) {
    // SAFETY: set and read on the drawing thread, between two paint calls.
    unsafe {
        TEXT_RTL = if right_to_left == 0 { 0 } else { 1 };
    }
}

#[no_mangle]
pub extern "C" fn ghimd_paint_text(
    x: i32,
    baseline: i32,
    text: *const u8,
    length: usize,
    px: i32,
    weight: u16,
    rgba: u32,
) {
    // SAFETY: the container hands a pointer to its own string and its length.
    // The coverage of a filtered layer is per paint call, so a run of text covers
    // its own box and not its glyph shapes. That is stated, not hidden: text
    // inside a blurred element blurs as boxes until a per-glyph coverage exists.
    let bytes = unsafe { core::slice::from_raw_parts(text, length) };
    let Ok(text) = core::str::from_utf8(bytes) else {
        return;
    };
    unsafe {
        if let Some(surface) = TARGET.as_ref() {
            let color = Color {
                r: ((rgba >> 24) & 0xFF) as u8,
                g: ((rgba >> 16) & 0xFF) as u8,
                b: ((rgba >> 8) & 0xFF) as u8,
                a: (rgba & 0xFF) as u8,
            };
            // Text under a clip is cut to the shape's bounding box here and
            // not to the shape: the glyph rasteriser takes one rectangle, and a
            // per-pixel clip inside it is the offscreen layer's job. The probe
            // measures exactly this and names it.
            let mut clip = surface.bounds();
            if clip_is_active() {
                let (first, rows, left, right) = (CLIP_FIRST, CLIP_ROWS, CLIP_LEFT, CLIP_RIGHT);
                clip = clip.intersect(Rect::new(left, first, right - left, rows));
            }
            {
                static CLIP_PROBE: AtomicUsize = AtomicUsize::new(0);
                let seen = CLIP_PROBE.fetch_add(1, Ordering::Relaxed);
                if seen < 24 && px >= 30 {
                    say("clip: text px ");
                    say_number(if px < 0 { 0 } else { px as usize });
                    say(" base ");
                    say_number(if baseline < 0 { 0 } else { baseline as usize });
                    say(" active ");
                    say_number(if clip_is_active() { 1 } else { 0 });
                    say(" rect ");
                    say_number(if clip.x < 0 { 0 } else { clip.x as usize });
                    say(",");
                    say_number(if clip.y < 0 { 0 } else { clip.y as usize });
                    say(" ");
                    say_number(if clip.w < 0 { 0 } else { clip.w as usize });
                    say("x");
                    say_number(if clip.h < 0 { 0 } else { clip.h as usize });
                    say("\n");
                }
            }
            let atlas_before = (
                ty::text::ATLAS_CHARS.load(Ordering::Relaxed),
                ty::text::ATLAS_GLYPHS.load(Ordering::Relaxed),
                ty::text::ATLAS_BLITS.load(Ordering::Relaxed),
                ty::text::ATLAS_OFFSCREEN.load(Ordering::Relaxed),
                ty::text::ATLAS_PIXELS.load(Ordering::Relaxed),
            );
            let before = (
                ty::text::DRAW_CHARS.load(Ordering::Relaxed),
                ty::text::DRAW_GLYPHS.load(Ordering::Relaxed),
                ty::text::DRAW_RASTERISED.load(Ordering::Relaxed),
                ty::text::DRAW_BLITTED.load(Ordering::Relaxed),
            );
            ty::text::draw_face(
                surface,
                x,
                baseline,
                text,
                ty::text::face_for(px, weight),
                color,
                clip,
                TEXT_RTL == 0,
            );
            let wanted = px == 11 || px == 16 || px == 19 || px == 66 || px == 67 || px == 69;
            if wanted {
                static SAID: [AtomicUsize; 6] = [
                    AtomicUsize::new(0),
                    AtomicUsize::new(0),
                    AtomicUsize::new(0),
                    AtomicUsize::new(0),
                    AtomicUsize::new(0),
                    AtomicUsize::new(0),
                ];
                let slot = match px {
                    11 => 0,
                    16 => 1,
                    19 => 2,
                    66 => 3,
                    67 => 4,
                    _ => 5,
                };
                let n = SAID[slot].fetch_add(1, Ordering::Relaxed);
                let limit = if px == 67 { 4 } else { 1 };
                if n < limit {
                    say("glyphs: px ");
                    say_number(px as usize);
                    say(" len ");
                    say_number(length);
                    say(" rgba ");
                    say_number((rgba >> 24) as usize);
                    say(",");
                    say_number(((rgba >> 16) & 0xFF) as usize);
                    say(",");
                    say_number(((rgba >> 8) & 0xFF) as usize);
                    say(",");
                    say_number((rgba & 0xFF) as usize);
                    say(" fontfile ");
                    say_number(if ty::text::file_font_installed() { 1 } else { 0 });
                    say(" filechars ");
                    say_number(ty::text::DRAW_CHARS.load(Ordering::Relaxed) - before.0);
                    say(" fileglyphs ");
                    say_number(ty::text::DRAW_GLYPHS.load(Ordering::Relaxed) - before.1);
                    say(" fileraster ");
                    say_number(ty::text::DRAW_RASTERISED.load(Ordering::Relaxed) - before.2);
                    say(" fileblit ");
                    say_number(ty::text::DRAW_BLITTED.load(Ordering::Relaxed) - before.3);
                    say(" atlaschars ");
                    say_number(ty::text::ATLAS_CHARS.load(Ordering::Relaxed) - atlas_before.0);
                    say(" atlasglyphs ");
                    say_number(ty::text::ATLAS_GLYPHS.load(Ordering::Relaxed) - atlas_before.1);
                    say(" atlasblits ");
                    say_number(ty::text::ATLAS_BLITS.load(Ordering::Relaxed) - atlas_before.2);
                    say(" offscreen ");
                    say_number(ty::text::ATLAS_OFFSCREEN.load(Ordering::Relaxed) - atlas_before.3);
                    say(" pixels ");
                    say_number(ty::text::ATLAS_PIXELS.load(Ordering::Relaxed) - atlas_before.4);
                    say(" geom base ");
                    say_number(ty::text::LAST_BASELINE.load(Ordering::Relaxed) as i32 as usize);
                    say(" bearing ");
                    say_number(ty::text::LAST_BEARING_Y.load(Ordering::Relaxed) as i32 as usize);
                    say(" h ");
                    say_number(ty::text::LAST_HEIGHT.load(Ordering::Relaxed));
                    say(" top ");
                    say_number(ty::text::LAST_GLYPH_TOP.load(Ordering::Relaxed) as i32 as usize);
                    say(" surface ");
                    say_number(surface.bounds().w as usize);
                    say("x");
                    say_number(surface.bounds().h as usize);
                    say("\n");
                }
            }
        }
    }
}

/// The ascent and descent the layout must use for this size and weight, in
/// pixels. Asked before any text is drawn: a line box is built from these, so a
/// guessed value here moves every glyph on the page relative to its box.
#[no_mangle]
pub extern "C" fn ghimd_font_metrics(px: i32, weight: u16, ascent: *mut i32, descent: *mut i32) {
    let (up, down) = ty::text::metrics_px(px, weight);
    // SAFETY: the container hands two pointers to its own integers.
    unsafe {
        if !ascent.is_null() {
            *ascent = up;
        }
        if !descent.is_null() {
            *descent = down;
        }
    }
}

/// How wide a word is, in the same type.
#[no_mangle]
pub extern "C" fn ghimd_text_width(text: *const u8, length: usize, px: i32, weight: u16) -> i32 {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let seen = CALLS.fetch_add(1, Ordering::Relaxed);
    let bytes = unsafe { core::slice::from_raw_parts(text, length) };
    let Ok(text) = core::str::from_utf8(bytes) else {
        return 0;
    };
    let width = ty::text::width_face(text, ty::text::face_for(px, weight));
    if width > 4096 || width < 0 {
        say("measure: px ");
        say_number(if px < 0 { 0 } else { px as usize });
        say(" len ");
        say_number(length);
        say(" width ");
        say_number(if width < 0 { 0 } else { width as usize });
        if width < 0 {
            say(" NEGATIVE");
        }
        say("\n");
    }
    width
}

/// The machine page: the loader publishes the screen, the arena and the
/// counters here.
struct Page {
    at: *const u64,
}

impl Page {
    fn at(address: usize) -> Self {
        Page { at: address as *const u64 }
    }

    fn read(&self, slot: usize) -> u64 {
        // SAFETY: the loader maps this page read-only before entering the image.
        unsafe { core::ptr::read_volatile(self.at.add(slot)) }
    }
}

/// The screen, where the display is reading.
const SCREEN: usize = 0x0000_0000_5400_0000;

/// The counters page: the loader publishes the arena's address here.
fn arena_base() -> usize {
    const PAGE_AT: usize = 0x0000_0000_7000_0000;
    // SAFETY: the loader maps the machine page read-only before entering this
    // image, and a volatile read is how a value another agent writes is read.
    unsafe { core::ptr::read_volatile((PAGE_AT + abi::machine::ARENA * 8) as *const u64) as usize }
}

extern "C" {
    static __init_array_start: extern "C" fn();
    static __init_array_end: extern "C" fn();
}

/// Runs the C++ static constructors.
///
/// There is no C runtime on this machine to do it, so the program does: the
/// linker script collects every registered constructor between the two symbols
/// below and this walks them in order. litehtml and the standard library both
/// have statics - a master stylesheet, a colour table, the nothrow object - and
/// a program that skips this uses them unbuilt, which is a zeroed string where a
/// stylesheet should be.
fn run_static_constructors() {
    // SAFETY: the two symbols bracket an array of function pointers that the
    // linker placed in .data; walking it calls each constructor exactly once,
    // before anything that depends on one is used.
    unsafe {
        let mut at = core::ptr::addr_of!(__init_array_start) as usize;
        let end = core::ptr::addr_of!(__init_array_end) as usize;
        while at < end {
            let constructor = *(at as *const extern "C" fn());
            constructor();
            at += core::mem::size_of::<usize>();
        }
    }
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    unsafe {
        ARENA_BASE = arena_base();
    }
    // The static constructors need the arena, so the arena comes first.
    run_static_constructors();

    say("browser: arena at ");
    say_number(unsafe { ARENA_BASE });
    say(", ");
    say_number(ARENA_BYTES);
    say(" bytes\n");

    /* The two allocator regions, carved here and printed once: the next person
     * meeting an allocation failure should be able to see how much headroom
     * there was without rebuilding. */
    let carved = unsafe { scratch::init(|bytes| ghimd_alloc(bytes) as usize) };
    if !carved {
        say("browser: DEFECT, the arena refused the allocator regions\n");
        exit();
    }
    {
        let (persistent, frame) = scratch::sizes();
        say("alloc: persistent ");
        say_number(persistent);
        say(" bytes, frame ");
        say_number(frame);
        say(" bytes\n");
    }

    let document = unsafe { ghimd_parse_html(PAGE.as_ptr(), PAGE.len()) };
    if document.is_null() {
        say("browser: DEFECT, the parser returned no document\n");
        exit();
    }

    let root = unsafe { ghimd_document_root(document) };
    let mut count = 0usize;
    say("browser: the tree\n");
    unsafe { ghimd_dump_dom(root, emit, &mut count) };
    say("browser: nodes ");
    say_number(count);
    say(", bytes ");
    say_number(ghimd_used());
    say("\n");
    unsafe { ghimd_cxx_smoke() };
    // mbedTLS, asked for the one thing whose answer is published: if the C is
    // not really running on this machine, this line says so before anything
    // claims a TLS client exists.
    unsafe { ghimd_tls_probe() };
    net_probe();

    // The screen, and the type, and then the page.
    let machine = Page::at(0x0000_0000_7000_0000);
    let screen_width = machine.read(abi::machine::WIDTH) as usize;
    let screen_height = machine.read(abi::machine::HEIGHT) as usize;
    let stride = machine.read(abi::machine::STRIDE) as usize;
    unsafe {
        TARGET = Some(Surface::new(
            SCREEN as *mut u8,
            screen_width,
            screen_height,
            stride,
            {
                // The channels the machine page reports: the same information
                // the desktop reads before it draws.
                let channel = |slot: usize| {
                    let packed = machine.read(slot);
                    abi::surface::Channel {
                        shift: (packed & 0xff) as u8,
                        max: ((packed >> 8) & 0xffff_ffff) as u32,
                    }
                };
                abi::surface::PixelFormat {
                    red: channel(abi::machine::RED),
                    green: channel(abi::machine::GREEN),
                    blue: channel(abi::machine::BLUE),
                    bytes_per_pixel: machine.read(abi::machine::BYTES_PER_PIXEL) as usize,
                }
            },
        ));
        // The screen is kept as its own view: a layer replaces TARGET, and
        // compositing has to have somewhere to go back to.
        SCREEN_SURFACE = TARGET.as_ref().map(|surface| surface.view());
    }
    if LAYER_CEILING_FOR_MEASUREMENT > 0 {
        say("layer: MEASUREMENT BUILD, the per-layer ceiling is lowered to ");
        say_number(LAYER_CEILING_FOR_MEASUREMENT);
        say(" bytes; this frame is not a test of the real budget\n");
    }
    if ty::text::install(FONT) {
        say("browser: the typeface is in the image\n");
    } else {
        say("browser: DEFECT, the typeface was refused\n");
    }
    if ty::text::install_arabic(ARABIC) {
        say("browser: the Arabic face is in the image, ");
        say_number(ARABIC.len());
        say(" bytes, shaped into ");
        say_number(ty::arabic::COUNT);
        say(" code points\n");
    } else {
        say("browser: DEFECT, the Arabic face was refused: its bytes are not the ones the glyph table was baked from\n");
    }
    say("browser: arena used before the page: ");
    say_number(ghimd_used());
    say("\n");
    // The page render is written and it faults, so it is not run: see
    // docs/browser-port.md. The fault is inside std::map's tree walk on the
    // target while the same code passes on the host, which is the next thing to
    // find. Until then the boot stops before it rather than after it.
    // The screen, the type, and then his page.
    // A known string, measured on this machine, so the number can be checked
    // against the typeface's own metrics instead of against a stub.
    {
        use ty::text::Style;
        for (name, style) in [("Sans15", Style::Sans15), ("Sans22", Style::Sans22)] {
            let wide = ty::text::width("MMMMMMMMMM", style);
            let narrow = ty::text::width("iiiiiiiiii", style);
            say("measure: ");
            say(name);
            say(" M x10 = ");
            say_number(wide as usize);
            say(", i x10 = ");
            say_number(narrow as usize);
            say("\n");
        }
    }
    unsafe { ghimd_image_probe(PORTRAIT.as_ptr(), PORTRAIT.len()) };
    /* The page over https, and then the page on the screen. The fixture stays
     * the controlled case: if the fetch fails the boot still renders, and says
     * which of the two it rendered. A boot that showed the fixture while
     * claiming a fetched page would be the one thing this tree must not do. */
    let mut fetched = [0u8; 96 * 1024];
    let received = unsafe {
        ghimd_https_get(
            SITE_HOST.as_ptr(),
            SITE_HOST.len(),
            SITE_PATH.as_ptr(),
            SITE_PATH.len(),
            fetched.as_mut_ptr(),
            fetched.len(),
        )
    };
    let mut page_source: &[u8] = PAGE;
    if received > 0 {
        let bytes = &fetched[..received as usize];
        match body_of(bytes) {
            Some(body) if body.len() > 0 => {
                say("browser: the page is the fetched one, ");
                say_number(body.len());
                say(" bytes of body\n");
                page_source = body;
            }
            _ => say("browser: DEFECT, the fetched page had no body\n"),
        }
    } else {
        say("browser: the page is the fixture, the fetch gave ");
        say_number(if received < 0 { 0 } else { received as usize });
        say("\n");
    }
    /* The frame region is opened around the page render and closed after it:
     * everything a library allocates while drawing - a shaped run, a bidi level
     * vector - dies at the next frame rather than leaking. */
    unsafe { scratch::frame_begin() };
    let container = unsafe { ghimd_container_create(screen_width as i32, screen_height as i32) };
    let height = unsafe {
        ghimd_render_page(
            container,
            page_source.as_ptr(),
            page_source.len(),
            screen_width as i32,
            screen_height as i32,
        )
    };
    unsafe { scratch::frame_end() };
    say("browser: the page is ");
    say_number(if height < 0 { 0 } else { height as usize });
    say(" px tall\n");
    {
        let (persistent, frame) = unsafe { scratch::peaks() };
        say("alloc: peak persistent ");
        say_number(persistent);
        say(" bytes, frame ");
        say_number(frame);
        say(" bytes\n");
    }
    if height < 0 {
        say("browser: DEFECT, the page did not lay out\n");
    }
    // The trust line, on the screen rather than in a log. It is built where the
    // outcome is known - the C port - and painted here, because the log is for
    // the machine and the screen is for the person: a padlock that implies the
    // whole check ran is a lie when half of it did not.
    {
        extern "C" {
            fn ghimd_tls_summary(out: *mut u8, size: usize) -> i32;
        }
        let mut line = [0u8; 128];
        let length = unsafe { ghimd_tls_summary(line.as_mut_ptr(), line.len()) };
        if length > 0 {
            let text = &line[..length as usize];
            let band = 26i32;
            let top = screen_height as i32 - band;
            unsafe {
                ghimd_paint_rect(0, top, screen_width as i32, band, 0x14161a_ff);
                ghimd_paint_text(12, top + 18, text.as_ptr(), text.len(), 15, 400, 0xffff_ffff);
            }
            say("browser: the trust line is ");
            say_number(text.len());
            say(" bytes\n");
        }
    }
    // A browser keeps its page on the screen, and a frame that exists for the
    // two milliseconds between the last paint and the exit is a frame nobody
    // can photograph. The hold is a counted spin, not a timer: the kernel has
    // no sleep, and YIELD from ring 3 faults the kernel today (page fault at
    // 0xFFFFFFFF803003B8, RIP equal to the address, error 0x11), which is its
    // own bug and not something a page render should wait on.
    /* A click, before there is a mouse to make one. The point is resolved
     * against the boxes the layout produced - litehtml's own tree, the same one
     * the paint walks - and the answer is printed before anything is navigated,
     * so a click that does nothing is a name in the log rather than a silence.
     * A grid rather than one guessed coordinate: the first link found is a
     * measurement, and its position is in the line with it. */
    {
        extern "C" {
            fn ghimd_hit_link(x: i32, y: i32, out: *mut u8, size: usize) -> i32;
            fn ghimd_hit_tag(x: i32, y: i32, out: *mut u8, size: usize) -> i32;
        }
        let mut out = [0u8; 256];
        let mut hits = 0usize;
        let mut sampled = 0usize;
        'grid: for y in (10..screen_height as i32).step_by(16) {
            for x in (10..screen_width as i32).step_by(16) {
                sampled += 1;
                let length = unsafe { ghimd_hit_link(x, y, out.as_mut_ptr(), out.len()) };
                if length > 0 {
                    let href = core::str::from_utf8(&out[..length as usize]).unwrap_or("?");
                    say("browser: a click at ");
                    say_number(x as usize);
                    say(",");
                    say_number(y as usize);
                    say(" resolves to <a href=");
                    say(href);
                    say(">\n");
                    hits += 1;
                    if hits >= 4 {
                        break 'grid;
                    }
                }
            }
        }
        say("browser: points sampled ");
        say_number(sampled);
        say(", links under them ");
        say_number(hits);
        say("\n");
        // And what tag is at a fixed point, so the log names the element rather
        // than only the link inside it.
        let length = unsafe { ghimd_hit_tag(20, 20, out.as_mut_ptr(), out.len()) };
        if length > 0 {
            say("browser: the tag at 20,20 is <");
            say(core::str::from_utf8(&out[..length as usize]).unwrap_or("?"));
            say(">\n");
        } else {
            say("browser: nothing at 20,20, code ");
            say_number((-length) as usize);
            say("\n");
        }
    }
    /* The synthesised click, kept as a harness and switched off while the real
     * pointer is being proved: a run that navigates twice proves the second
     * click against a page it was not aimed at. Turn this on to test the hit
     * test without a mouse. */
    const SYNTHESISED_CLICK: bool = false;
    if SYNTHESISED_CLICK {
    /* A click on a link: where the box tree says the link is, what a point
     * inside it resolves to, and then the navigation. The href printed by the
     * box walk and the href printed by the hit test have to be the same string;
     * if they are not, the two geometry paths disagree and that is the bug. */
    {
        extern "C" {
            fn ghimd_link_box(index: i32, x: *mut i32, y: *mut i32, out: *mut u8, size: usize) -> i32;
            fn ghimd_hit_link(x: i32, y: i32, out: *mut u8, size: usize) -> i32;
            fn ghimd_render_page(container: *mut core::ffi::c_void, html: *const u8, length: usize, width: i32, height: i32) -> i32;
        }
        let mut out = [0u8; 256];
        let mut found = [0u8; 256];
        let mut x = 0i32;
        let mut y = 0i32;
        let length = unsafe { ghimd_link_box(0, &mut x, &mut y, out.as_mut_ptr(), out.len()) };
        if length > 0 {
            let href = core::str::from_utf8(&out[..length as usize]).unwrap_or("?");
            say("browser: link 0 is at ");
            say_number(x as usize);
            say(",");
            say_number(y as usize);
            say(", href ");
            say(href);
            say("\n");
            let hit = unsafe { ghimd_hit_link(x, y, found.as_mut_ptr(), found.len()) };
            if hit > 0 {
                let target = core::str::from_utf8(&found[..hit as usize]).unwrap_or("?");
                say("browser: a click there resolves to ");
                say(target);
                say(if target == href { ", the same link\n" } else { ", WHICH IS NOT THE SAME LINK\n" });
                // Navigate: the page the link names, rendered in its place.
                let next: &[u8] = if target.starts_with("second") { SECOND } else { LINKS };
                let height = unsafe {
                    ghimd_render_page(container, next.as_ptr(), next.len(), screen_width as i32, screen_height as i32)
                };
                say("browser: navigated to ");
                say(target);
                say(", the new page is ");
                say_number(if height < 0 { 0 } else { height as usize });
                say(" px tall\n");
            } else {
                say("browser: DEFECT, the centre of the link resolves to nothing, code ");
                say_number((-hit) as usize);
                say("\n");
            }
        } else {
            say("browser: DEFECT, no link in the page, code ");
            say_number((-length) as usize);
            say("\n");
        }
    }
    }
    say("browser: holding the page\n");
    /* The input ring the desktop reads, polled here: a button press arrives as
     * an event carrying the place it happened at, and the click goes through the
     * same hit test the synthesised one did. Nothing here knows how a mouse
     * works - it knows what an event is. */
    {
        const PAGE_AT: usize = 0x0000_0000_7000_0000;
        let page = PAGE_AT as *const u64;
        let mut seen = unsafe { core::ptr::read_volatile(page.add(abi::machine::KEY_COUNT)) };
        let start = seen;
        say("browser: input ring at ");
        say_number(seen as usize);
        say(" events\n");
        let mut printed = 0usize;
        let mut navigated = false;
        for _ in 0..400000000u64 {
            unsafe { asm!("pause"); }
            let head = unsafe { core::ptr::read_volatile(page.add(abi::machine::KEY_COUNT)) };
            while seen < head {
                let slot = abi::machine::KEY_RING + (seen as usize % abi::machine::KEY_RING_SLOTS);
                let event = abi::machine::decode_event(unsafe { core::ptr::read_volatile(page.add(slot)) });
                seen += 1;
                if printed < 8 {
                    printed += 1;
                    match event {
                        abi::service::Event::Button(button) => {
                            say("browser: button ");
                            say_number(match button.button {
                                abi::service::Button::Left => 1,
                                abi::service::Button::Right => 2,
                                abi::service::Button::Middle => 3,
                            } as usize);
                            say(if button.pressed { " down at " } else { " up at " });
                            say_number(button.x as usize);
                            say(",");
                            say_number(button.y as usize);
                            say("\n");
                            if button.pressed {
                                extern "C" {
                                    fn ghimd_focus(x: i32, y: i32, out: *mut u8, size: usize) -> i32;
                                    fn ghimd_field_focused() -> i32;
                                }
                                let mut tag = [0u8; 64];
                                let length = unsafe { ghimd_focus(button.x, button.y, tag.as_mut_ptr(), tag.len()) };
                                if length > 0 {
                                    say("browser: the click landed on <");
                                    say(core::str::from_utf8(&tag[..length as usize]).unwrap_or("?"));
                                    say(">, ");
                                    let focused = unsafe { ghimd_field_focused() };
                                    say(if focused == 1 { "the field has focus\n" } else { "not a field\n" });
                                } else {
                                    say("browser: the click landed on nothing, code ");
                                    say_number((-length) as usize);
                                    say("\n");
                                }
                            }
                            if button.pressed && !navigated {
                                extern "C" {
                                    fn ghimd_hit_link(x: i32, y: i32, out: *mut u8, size: usize) -> i32;
                                    fn ghimd_render_page(container: *mut core::ffi::c_void, html: *const u8, length: usize, width: i32, height: i32) -> i32;
                                }
                                let mut found = [0u8; 256];
                                let hit = unsafe { ghimd_hit_link(button.x, button.y, found.as_mut_ptr(), found.len()) };
                                if hit > 0 {
                                    let target = core::str::from_utf8(&found[..hit as usize]).unwrap_or("?");
                                    say("browser: the click resolved to ");
                                    say(target);
                                    say("\n");
                                    let next: &[u8] = if target.starts_with("second") { SECOND } else { LINKS };
                                    let height = unsafe { ghimd_render_page(container, next.as_ptr(), next.len(), screen_width as i32, screen_height as i32) };
                                    say("browser: navigated to ");
                                    say(target);
                                    say(", ");
                                    say_number(if height < 0 { 0 } else { height as usize });
                                    say(" px tall\n");
                                    navigated = true;
                                } else {
                                    say("browser: the click resolved to nothing, code ");
                                    say_number((-hit) as usize);
                                    say("\n");
                                }
                            }
                        }
                        abi::service::Event::Key(key) => {
                            if key.pressed {
                                if let abi::service::Key::Character(character) = key.key {
                                    unsafe {
                                        if FIELD_LEN < FIELD.len() && character != '\0' {
                                            FIELD[FIELD_LEN] = character as u8;
                                            FIELD_LEN += 1;
                                        }
                                        let text = core::str::from_utf8(&FIELD[..FIELD_LEN]).unwrap_or("?");
                                        say("browser: the field holds ");
                                        say_number(FIELD_LEN);
                                        say(" characters: ");
                                        say(text);
                                        say("\n");
                                    }
                                }
                                if key.key == abi::service::Key::Backspace {
                                    unsafe {
                                        if FIELD_LEN > 0 {
                                            FIELD_LEN -= 1;
                                        }
                                        let text = core::str::from_utf8(&FIELD[..FIELD_LEN]).unwrap_or("?");
                                        say("browser: backspace, the field holds ");
                                        say(text);
                                        say("\n");
                                    }
                                }
                            }
                            // The page scrolls on the arrow keys, which is the
                            // same offset a wheel would move: the Scroll event
                            // exists for a machine with a wheel, and this
                            // proves the page half without one.
                            extern "C" {
                                fn ghimd_scroll(delta: i32) -> i32;
                                fn ghimd_scroll_offset() -> i32;
                                fn ghimd_link_box(index: i32, x: *mut i32, y: *mut i32, out: *mut u8, size: usize) -> i32;
                            }
                            if key.pressed {
                                let step = match key.key {
                                    abi::service::Key::Down => 40,
                                    abi::service::Key::Up => -40,
                                    _ => 0,
                                };
                                if step != 0 {
                                    let before = unsafe { ghimd_scroll_offset() };
                                    let after = unsafe { ghimd_scroll(step) };
                                    // The link's box is in document coordinates
                                    // and does not move; what moves is where the
                                    // screen shows it, which is box minus offset.
                                    let mut x = 0i32;
                                    let mut y = 0i32;
                                    let mut href = [0u8; 256];
                                    let found = unsafe { ghimd_link_box(0, &mut x, &mut y, href.as_mut_ptr(), href.len()) };
                                    say("browser: scrolled from ");
                                    say_number(before as usize);
                                    say(" to ");
                                    say_number(after as usize);
                                    if found > 0 {
                                        say(", link 0 was on screen at y ");
                                        say_number((y - before) as usize);
                                        say(", now at ");
                                        say_number((y - after) as usize);
                                    }
                                    say("\n");
                                }
                            }
                        }
                        abi::service::Event::Scroll(scroll) => {
                            say("browser: a scroll arrived, delta ");
                            say_number(scroll.delta as usize);
                            say("\n");
                        }
                    }
                }
            }
        }
        say("browser: events since the ring was read ");
        say_number((seen - start) as usize);
        say("\n");
    }
    say("browser: the parse is up\n");
    exit()
}

fn exit() -> ! {
    unsafe {
        asm!("syscall", in("rax") 0u64, in("rdi") 1u64, out("rcx") _, out("r11") _);
        asm!("ud2", options(noreturn));
    }
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    say("browser: DEFECT, panic\n");
    exit()
}
