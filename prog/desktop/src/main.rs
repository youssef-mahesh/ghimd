//! The desktop, as a program.
//!
//! It links the same crates the kernel's copy of the desktop links - the kit,
//! the glass, the widgets, the desktop itself - and none of the kernel. That
//! is the whole point of the split: the desktop was always a library that knew
//! only the ABI, and this is it being compiled as something the machine can
//! load rather than something the machine calls into.
//!
//! For now it proves the image: it builds, it has the shape a loader wants,
//! and it says so. The next step is the surface it draws on.

#![no_std]
#![no_main]

use core::arch::asm;

use abi::arena::Arena;
use gfx::Draw as _;
use ty::text::FaceOf as _;

use abi::service::{ClockService, DisplayService, Entry, InputService, NetworkService, StorageService};
use tokens::tokens::damage as damage_margin;

/// A window call: number in rax, the two arguments in rdi and rsi, the answer
/// back in rax. The numbers are the kernel's, and they are the same ones the
/// kernel's own test programs use: 41 attaches a window's surface to this
/// space, 44 says how many windows exist.
fn window_call(number: u64, first: u64, second: u64) -> i64 {
    let answer: u64;
    unsafe {
        asm!(
            "syscall",
            inout("rax") number => answer,
            inout("rdi") first => _,
            inout("rsi") second => _,
            out("rcx") _,
            out("r11") _,
            out("rdx") _,
            out("r8") _,
            out("r9") _,
            out("r10") _,
        );
    }
    answer as i64
}

/// FILE_OPEN 30, FILE_READ 31, FILE_CLOSE 32, FILE_SEEK 34: the kernel's file
/// interface, called the way a program calls anything.
fn file_call(number: u64, first: u64, second: u64, third: u64) -> i64 {
    let answer: u64;
    unsafe {
        asm!(
            "syscall",
            inout("rax") number => answer,
            inout("rdi") first => _,
            inout("rsi") second => _,
            inout("rdx") third => _,
            out("rcx") _,
            out("r11") _,
            out("r8") _,
            out("r9") _,
            out("r10") _,
        );
    }
    answer as i64
}

/// A font from the filesystem: opened by name, sized by seeking to its end,
/// read into the program's own arena, and parsed. Nothing about this font is in
/// the image - the file on the disk is the whole of it.
fn load_font(arena: &Bump) -> Option<font::Font<'static>> {
    let name = b"PLEX.TTF";
    let descriptor = file_call(30, name.as_ptr() as u64, name.len() as u64, 0);
    if descriptor < 0 {
        debug_write(b"font: PLEX.TTF is not on the volume\n");
        return None;
    }
    let size = file_call(34, descriptor as u64, 0, 2);
    if size <= 0 || size > 4 * 1024 * 1024 {
        debug_write(b"font: the file has no size this can read\n");
        file_call(32, descriptor as u64, 0, 0);
        return None;
    }
    if file_call(34, descriptor as u64, 0, 0) < 0 {
        file_call(32, descriptor as u64, 0, 0);
        return None;
    }
    let buffer = arena.bytes(size as usize, 4)?;
    let mut done = 0usize;
    while done < size as usize {
        let got = file_call(
            31,
            descriptor as u64,
            buffer[done..].as_mut_ptr() as u64,
            (size as usize - done) as u64,
        );
        if got <= 0 {
            break;
        }
        done += got as usize;
    }
    file_call(32, descriptor as u64, 0, 0);
    let mut line = gfx::fmt::Buf::new();
    line.push_str("font: read ")
        .push_u64(done as u64)
        .push_str(" bytes of PLEX.TTF from the volume\n");
    debug_write(line.as_str().as_bytes());
    let data: &'static [u8] = unsafe { core::slice::from_raw_parts(buffer.as_ptr(), done) };
    // Installed here: from this call on, every style at or above the threshold
    // draws from the file, and the smaller ones keep the atlas.
    if ty::text::install(data) {
        debug_write(b"font: installed for the styles at or above 17 px\n");
    } else {
        debug_write(b"font: DEFECT, the file did not parse for the type stack\n");
    }
    font::Font::parse(data)
}

/// What the font says about itself and about two characters, printed so the
/// host can be asked the same questions about the same file.
fn describe_font(loaded: &font::Font) {
    let mut line = gfx::fmt::Buf::new();
    line.push_str("font: units per em ")
        .push_u64(loaded.units_per_em as u64)
        .push_str(", ascender ")
        .push_u64(loaded.ascender as u64)
        .push_str(", descender -")
        .push_u64((-loaded.descender) as u64)
        .push_str(", line gap ")
        .push_u64(loaded.line_gap as u64)
        .push_str(", glyphs ")
        .push_u64(loaded.num_glyphs as u64)
        .push_str("\n");
    debug_write(line.as_str().as_bytes());
    let mut line = gfx::fmt::Buf::new();
    line.push_str("font: \"Lubb 08\" at 16 px is ")
        .push_u64(loaded.measure_px("Lubb 08", 16.0) as u64)
        .push_str(" px, at 64 px ")
        .push_u64(loaded.measure_px("Lubb 08", 64.0) as u64)
        .push_str(" px\n");
    debug_write(line.as_str().as_bytes());
    let glyph = match loaded.glyph('A') {
        Some(glyph) => glyph,
        None => {
            debug_write(b"font: DEFECT, A has no glyph\n");
            return;
        }
    };
    let advance = loaded.advance(glyph).unwrap_or(0);
    let outline = match loaded.outline(glyph) {
        Some(outline) => outline,
        None => {
            debug_write(b"font: DEFECT, A has no outline\n");
            return;
        }
    };
    let mut line = gfx::fmt::Buf::new();
    line.push_str("font: A glyph ")
        .push_u64(glyph as u64)
        .push_str(", advance ")
        .push_u64(advance as u64)
        .push_str(", contours ")
        .push_u64(outline.contours as u64)
        .push_str(", points ")
        .push_u64(outline.count as u64)
        .push_str(", box ")
        .push_u64(outline.bbox.0 as u64)
        .push_str(" ")
        .push_u64(outline.bbox.1 as u64)
        .push_str(" ")
        .push_u64(outline.bbox.2 as u64)
        .push_str(" ")
        .push_u64(outline.bbox.3 as u64)
        .push_str("\n");
    debug_write(line.as_str().as_bytes());
    // The glyph drawn: 64 px, a pen at x 8, a baseline at y 80, in a box big
    // enough for any capital. The host is asked for the same glyph at the same
    // size through its own font library, and the two boxes are compared.
    let mut coverage = [0u8; 96 * 96];
    let scale = 64.0 / loaded.units_per_em as f32;
    match font::rasterise(&outline, scale, 8.0, 80.0, 96, 96, &mut coverage) {
        Some(ink) => {
            let mut line = gfx::fmt::Buf::new();
            line.push_str("font: A at 64 px, ink box ")
                .push_u64(ink.left as u64)
                .push_str(" ")
                .push_u64(ink.top as u64)
                .push_str(" ")
                .push_u64(ink.right as u64)
                .push_str(" ")
                .push_u64(ink.bottom as u64)
                .push_str(", area ")
                .push_fixed2(ink.area)
                .push_str("\n");
            debug_write(line.as_str().as_bytes());
        }
        None => debug_write(b"font: DEFECT, A drew nothing\n"),
    }
}

/// The C library's heap, proved in the program that will use it.
///
/// Three blocks, a write into each, a grow that must keep the bytes, a free, and
/// the counters the allocator keeps: how much it asked the kernel for and how
/// much is still handed out. A heap that mapped pages but lost a byte across a
/// realloc would show here, and so would one that mapped a fresh chunk for every
/// allocation.
fn heap_check() {
    use core::alloc::Layout;
    let small = Layout::from_size_align(24, 8).unwrap();
    let large = Layout::from_size_align(4096, 8).unwrap();
    let first = match std::system::heap().allocate(small) {
        Some(block) => block,
        None => {
            debug_write(b"heap: DEFECT, the first allocation was refused\n");
            return;
        }
    };
    // SAFETY: the block is ours for 24 bytes.
    unsafe {
        for index in 0..24 {
            *first.as_ptr().add(index) = index as u8;
        }
    }
    let zeros_layout = Layout::from_size_align(64, 8).unwrap();
    let second = match std::system::heap().allocate_zeroed(zeros_layout) {
        Some(block) => block,
        None => {
            debug_write(b"heap: DEFECT, the zeroed allocation was refused\n");
            return;
        }
    };
    let mut zeros = true;
    // SAFETY: 64 bytes, ours.
    unsafe {
        for index in 0..64 {
            if *second.as_ptr().add(index) != 0 {
                zeros = false;
            }
        }
    }
    let mut kept = true;
    // SAFETY: the block is ours for 24 bytes and is grown to 4096.
    let grown = unsafe { std::system::heap().grow(first, small, large) };
    if let Some(grown) = grown {
        // SAFETY: 4096 bytes, ours.
        unsafe {
            for index in 0..24 {
                if *grown.as_ptr().add(index) != index as u8 {
                    kept = false;
                }
            }
        }
        unsafe { std::system::heap().deallocate(grown, large) };
    } else {
        kept = false;
    }
    let mapped = std::system::heap().mapped() as u64;
    // SAFETY: the block is ours and is not used again.
    unsafe { std::system::heap().deallocate(second, zeros_layout) };
    let live = std::system::heap().live() as u64;
    let mut line = gfx::fmt::Buf::new();
    line.push_str("heap: 24 bytes grown to 4096, bytes kept ")
        .push_str(if kept { "yes" } else { "no" })
        .push_str(", zeroed allocation clean ")
        .push_str(if zeros { "yes" } else { "no" })
        .push_str(", mapped ")
        .push_u64(mapped)
        .push_str(", live after giving both back ")
        .push_u64(live)
        .push_str("\n");
    debug_write(line.as_str().as_bytes());
}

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

/// Sixteen hex digits, for a number the kernel can read off the log.
/// The region the loader granted this program, with a bump allocator over it:
/// the same two methods the kernel's heap offers, which is all the buffer code
/// asks for.
struct Bump {
    base: usize,
    len: usize,
    /// A `Cell`, not a plain field, so handing out a slice takes `&self`: a
    /// `&mut` borrow of the whole arena outliving the call is undefined
    /// behaviour, and it showed up as a null pointer in the fourth panel.
    used: core::cell::Cell<usize>,
}

impl Bump {
    fn new(base: usize, len: usize) -> Self {
        Bump {
            base,
            len,
            used: core::cell::Cell::new(0),
        }
    }

    fn used(&self) -> usize {
        self.used.get()
    }
}

impl abi::arena::Arena for Bump {
    fn bytes(&self, len: usize, align: usize) -> Option<&'static mut [u8]> {
        let used = self.used.get();
        let start = (used + align - 1) & !(align - 1);
        let end = start.checked_add(len)?;
        if end > self.len {
            return None;
        }
        self.used.set(end);
        // SAFETY: inside the region the loader mapped writable, and the bump
        // only moves up, so no two slices overlap.
        Some(unsafe { core::slice::from_raw_parts_mut((self.base + start) as *mut u8, len) })
    }

    fn words(&self, len: usize) -> Option<&'static mut [u32]> {
        let bytes = self.bytes(len.checked_mul(4)?, 4)?;
        // SAFETY: four-byte aligned and a multiple of four long.
        Some(unsafe { core::slice::from_raw_parts_mut(bytes.as_mut_ptr() as *mut u32, len) })
    }
}

fn exit() -> ! {
    unsafe {
        asm!("syscall", in("rax") 0u64, in("rdi") 1u64, out("rcx") _, out("r11") _);
        asm!("ud2", options(noreturn));
    }
}

/// The first word of the program's arena, outside the bump: the fault
/// handler reads it to say how far the program got.
const BREADCRUMB: usize = 0x0000_0000_6000_0000;

fn crumb(step: u64) {
    unsafe { core::ptr::write_volatile(BREADCRUMB as *mut u64, step) };
}

fn hex(value: u64) {
    let digits = b"0123456789ABCDEF";
    let mut out = [0u8; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = digits[((value >> ((15 - index) * 4)) & 0xf) as usize];
    }
    debug_write(&out);
}

/// The machine page, read the only way a page that changes underneath you can
/// be read: a volatile load per slot.
///
/// A `&[u64]` over this memory would be a promise that nobody else writes it.
/// The kernel writes it from the timer interrupt, through its own mapping, and
/// a shared reference to memory that changes asynchronously is exactly the
/// assumption the optimizer is entitled to make and then act on - it may read
/// a slot once and keep it in a register for the length of a loop. What that
/// looks like when it goes wrong is a panic in a place that moves when
/// unrelated code moves, which is what this program was doing.
#[derive(Clone, Copy)]
struct Page {
    at: *const u64,
}

impl Page {
    fn at(address: usize) -> Self {
        Page {
            at: address as *const u64,
        }
    }

    fn read(&self, slot: usize) -> u64 {
        // SAFETY: the loader mapped the page read-only at this address before
        // it entered this image, and a volatile load is how a value another
        // agent writes is read.
        unsafe { core::ptr::read_volatile(self.at.add(slot)) }
    }
}

/// The clock the desktop asks for the time: the machine page's uptime, and the
/// time of day the kernel reads out of the CMOS.
/// Where the panel's Display row gets its words: the mode, the stride and the
/// pixel size the machine page reports, which is the same information the
/// compositor draws with rather than a mock's answer.
struct PageDisplay {
    info: abi::service::DisplayInfo,
}

const DISPLAY_DETAIL_LEN: usize = 96;
static mut DISPLAY_DETAIL: [u8; DISPLAY_DETAIL_LEN] = [0; DISPLAY_DETAIL_LEN];

impl PageDisplay {
    fn new(page: Page) -> Self {
        let width = page.read(abi::machine::WIDTH);
        let height = page.read(abi::machine::HEIGHT);
        let stride = page.read(abi::machine::STRIDE);
        let bytes = page.read(abi::machine::BYTES_PER_PIXEL);
        let mut text = abi::fmt::Buf::new();
        text.push_str("")
            .push_u64(width)
            .push_str("x")
            .push_u64(height)
            .push_str(", ")
            .push_u64(stride)
            .push_str(" bytes a row, ")
            .push_u64(bytes * 8)
            .push_str(" bits a pixel");
        let words = text.as_str().as_bytes();
        // SAFETY: one write at startup, before the desktop reads it, and the
        // slice handed out lives as long as the program does.
        let detail = unsafe {
            let buffer = core::ptr::addr_of_mut!(DISPLAY_DETAIL) as *mut u8;
            let length = words.len().min(DISPLAY_DETAIL_LEN);
            core::ptr::copy_nonoverlapping(words.as_ptr(), buffer, length);
            core::str::from_utf8_unchecked(core::slice::from_raw_parts(
                buffer as *const u8,
                length,
            ))
        };
        Self {
            info: abi::service::DisplayInfo {
                width: width as i32,
                height: height as i32,
                bits_per_pixel: (bytes * 8) as u8,
                firmware: "UEFI GOP, through Limine",
                detail,
            },
        }
    }
}

impl DisplayService for PageDisplay {
    fn info(&self) -> abi::service::DisplayInfo {
        self.info
    }
}

/// Where the panel's Network row gets its words.
struct PageNetwork {
    label: &'static str,
}

const NETWORK_LABEL_LEN: usize = 96;
static mut NETWORK_LABEL: [u8; NETWORK_LABEL_LEN] = [0; NETWORK_LABEL_LEN];

impl PageNetwork {
    fn new(page: Page) -> Self {
        let address = page.read(abi::machine::NET_ADDRESS);
        let gateway = page.read(abi::machine::NET_GATEWAY);
        if address == 0 {
            return Self { label: "no lease" };
        }
        let dotted = |packed: u64| -> abi::fmt::Buf {
            let mut text = abi::fmt::Buf::new();
            text.push_u64(packed & 0xff)
                .push_str(".")
                .push_u64((packed >> 8) & 0xff)
                .push_str(".")
                .push_u64((packed >> 16) & 0xff)
                .push_str(".")
                .push_u64((packed >> 24) & 0xff);
            text
        };
        let mut text = abi::fmt::Buf::new();
        text.push_str("")
            .push_str(dotted(address).as_str())
            .push_str(", gateway ")
            .push_str(dotted(gateway).as_str());
        let words = text.as_str().as_bytes();
        // SAFETY: one write at startup, before the desktop reads it.
        let label = unsafe {
            let buffer = core::ptr::addr_of_mut!(NETWORK_LABEL) as *mut u8;
            let length = words.len().min(NETWORK_LABEL_LEN);
            core::ptr::copy_nonoverlapping(words.as_ptr(), buffer, length);
            core::str::from_utf8_unchecked(core::slice::from_raw_parts(
                buffer as *const u8,
                length,
            ))
        };
        Self { label }
    }
}

impl NetworkService for PageNetwork {
    fn label(&self) -> &'static str {
        self.label
    }
}

/// Where the panel's Storage row gets its words: the volume the disk answered
/// with and the kernel file's own size, both read out of the machine page. The
/// kernel publishes them once storage comes up, so this is what the disk said
/// rather than a mock, and a machine with no disk says so.
struct PageStorage {
    label: &'static str,
    entries: &'static [Entry],
}

/// One label, built once at startup, held for as long as the program runs: the
/// panel takes a `&'static str` and there is no allocator here to build one.
const STORAGE_LABEL_LEN: usize = 192;
static mut STORAGE_LABEL: [u8; STORAGE_LABEL_LEN] = [0; STORAGE_LABEL_LEN];

impl PageStorage {
    fn new(page: Page) -> Self {
        let bytes = page.read(abi::machine::STORAGE_BYTES);
        let kernel = page.read(abi::machine::STORAGE_KERNEL_BYTES);
        if bytes == 0 {
            return Self {
                label: "no volume answered",
                entries: &[],
            };
        }
        // Tenths of a mebibyte, rounded, so the row reads 61.0 MiB rather than
        // 63994880 bytes.
        let tenths = |value: u64| (value.saturating_mul(10) + 524_288) / 1_048_576;
        let mut text = abi::fmt::Buf::new();
        text.push_str("fat32, ")
            .push_u64(tenths(bytes) / 10)
            .push_str(".")
            .push_u64(tenths(bytes) % 10)
            .push_str(" MiB, kernel ")
            .push_u64(tenths(kernel) / 10)
            .push_str(".")
            .push_u64(tenths(kernel) % 10)
            .push_str(" MiB");
        // The file the kernel read off that volume, straight out of the machine
        // page: eight bytes a slot, FILE_LENGTH of them. Nothing here knows what
        // a filesystem is, which is the point of the handoff.
        let length = page.read(abi::machine::FILE_LENGTH) as usize;
        if length > 0 {
            let mut file = [0u8; abi::machine::FILE_SLOTS * 8];
            for slot in 0..abi::machine::FILE_SLOTS {
                let value = page.read(abi::machine::FILE_CONTENT + slot);
                for byte in 0..8 {
                    file[slot * 8 + byte] = ((value >> (byte * 8)) & 0xff) as u8;
                }
            }
            text.push_str(", file \"");
            for byte in file[..length.min(file.len())].iter() {
                let byte = *byte;
                if byte == b'\n' {
                    break;
                }
                if byte >= 0x20 && byte < 0x7f {
                    text.push_str(unsafe { core::str::from_utf8_unchecked(&[byte]) });
                }
            }
            text.push_str("\"");
        }
        let words = text.as_str().as_bytes();
        // SAFETY: one write, at startup, before the desktop exists to read it,
        // and the slice handed out lives as long as the program does.
        let label = unsafe {
            let buffer = core::ptr::addr_of_mut!(STORAGE_LABEL) as *mut u8;
            let length = words.len().min(STORAGE_LABEL_LEN);
            core::ptr::copy_nonoverlapping(words.as_ptr(), buffer, length);
            core::str::from_utf8_unchecked(core::slice::from_raw_parts(
                buffer as *const u8,
                length,
            ))
        };
        Self {
            label,
            entries: &[],
        }
    }
}

impl StorageService for PageStorage {
    fn entries(&self) -> &'static [Entry] {
        self.entries
    }

    fn label(&self) -> &'static str {
        self.label
    }
}

struct PageClock {
    page: Page,
}

impl abi::service::ClockService for PageClock {
    fn millis(&self) -> u64 {
        self.page.read(abi::machine::UPTIME_MILLIS)
    }

    fn wall(&self) -> Option<abi::service::WallClock> {
        let packed = self.page.read(abi::machine::WALL);
        if packed == 0 {
            return None;
        }
        Some(abi::service::WallClock {
            hours: ((packed >> 16) & 0xff) as u8,
            minutes: ((packed >> 8) & 0xff) as u8,
            seconds: (packed & 0xff) as u8,
            label: "UTC",
        })
    }

    fn source(&self) -> &'static str {
        "TSC + CMOS RTC, through the machine page"
    }
}

/// The pointer, from the machine page. There is no event queue yet: what the
/// desktop gets is where the pointer is, which is what a cursor needs.
struct PageInput {
    page: Page,
    /// How many key events this program has read. The kernel's count only goes
    /// up, so this is the reader's position in the same stream.
    seen: u64,
}

impl abi::service::InputService for PageInput {
    /// The keys, from the ring in the machine page.
    ///
    /// The page is read-only here, so there is no tail to write: this keeps
    /// how far it has read in its own memory and reads forward from there.
    /// The kernel raises the count after the event is in its slot, so a count
    /// that has moved means the events before it are readable.
    fn poll(&mut self, events: &mut abi::service::Events) {
        let head = self.page.read(abi::machine::KEY_COUNT);
        if head < self.seen {
            // A count that went backwards is a page that was refilled, not a
            // reader that is ahead: start again from the count.
            self.seen = head;
        }
        while self.seen < head {
            let slot =
                abi::machine::KEY_RING + (self.seen as usize % abi::machine::KEY_RING_SLOTS);
            events.push(abi::machine::decode_event(self.page.read(slot)));
            self.seen += 1;
        }
    }

    fn pointer(&self) -> abi::service::Pointer {
        abi::service::Pointer {
            x: self.page.read(abi::machine::POINTER_X) as i32,
            y: self.page.read(abi::machine::POINTER_Y) as i32,
            buttons: self.page.read(abi::machine::POINTER_BUTTONS) as u8,
        }
    }

    fn modifiers(&self) -> abi::service::Modifiers {
        abi::service::Modifiers::NONE
    }

    /// What the platform layer found, said in the panel's own words: a machine
    /// with a 8042 has a keyboard and a mouse, and a machine with only USB
    /// controllers has neither until there is a HID driver. The panel used to
    /// claim the PS/2 pair whatever the machine was.
    fn describe(&self) -> &'static str {
        let bits = self.page.read(abi::machine::PLATFORM);
        if bits & abi::machine::PLATFORM_PS2 != 0 {
            "PS/2 keyboard and mouse, through the machine page"
        } else if bits & abi::machine::PLATFORM_XHCI != 0 {
            "USB only: an xHCI controller, and no driver for it yet"
        } else {
            "no keyboard or mouse found"
        }
    }
}

/// The time stamp counter, which a program may read: how long a frame took.
/// How many frames a stage distribution keeps. A frame time from one sample is
/// a guess; 256 frames is a distribution with a median and a p95 in it.
const STAGE_SAMPLES: usize = 256;

/// One stage's recent samples, in hundredths of a millisecond.
///
/// The ring keeps the last `STAGE_SAMPLES` frames rather than every frame since
/// boot, so the number follows what the machine is doing now instead of being
/// averaged across a boot, an idle stretch and a drag.
#[derive(Clone, Copy)]
struct Dist {
    samples: [u32; STAGE_SAMPLES],
    len: usize,
    head: usize,
}

impl Dist {
    const fn new() -> Self {
        Self {
            samples: [0; STAGE_SAMPLES],
            len: 0,
            head: 0,
        }
    }

    fn push(&mut self, value: u32) {
        self.samples[self.head] = value;
        self.head = (self.head + 1) % STAGE_SAMPLES;
        if self.len < STAGE_SAMPLES {
            self.len += 1;
        }
    }

    /// The value below which `pct` percent of the samples fall, in
    /// milliseconds. Sorted on demand, which is why it is only asked for when a
    /// status line is printed and never inside a frame.
    fn percentile(&self, pct: u32) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let mut sorted = [0u32; STAGE_SAMPLES];
        sorted[..self.len].copy_from_slice(&self.samples[..self.len]);
        let values = &mut sorted[..self.len];
        for i in 1..values.len() {
            let mut j = i;
            while j > 0 && values[j - 1] > values[j] {
                values.swap(j - 1, j);
                j -= 1;
            }
        }
        let index = ((values.len() as u32 - 1) * pct / 100) as usize;
        values[index] as f32 / 100.0
    }
}

/// The stages of the compositor's present, in the order they run, plus what the
/// frame actually moved. A frame time says how long; these say what of.
const STAGE_BACKPLATE: usize = 0;
const STAGE_LAYERS: usize = 1;
const STAGE_CONTENT: usize = 2;
const STAGE_BLIT: usize = 3;
const STAGE_SHADOW: usize = 4;
const STAGE_CURSOR: usize = 5;
const STAGE_OVERLAY: usize = 6;
const STAGE_TOTAL: usize = 7;
const STAGE_COUNT: usize = 8;

#[derive(Clone, Copy)]
struct StageDist {
    stages: [Dist; STAGE_COUNT],
    /// Pixels the compositor composed, surface blits it made, and the regions
    /// those came from: the work the times above are the cost of.
    pixels_sum: u64,
    pixels_max: u64,
    blits_sum: u64,
    regions_sum: u64,
    damage_sum: i64,
    shadow_clip: u64,
    shadow_examined: u64,
    shadow_mask_reads: u64,
    shadow_blended: u64,
    shadow_calls: u64,
    frames: u64,
    empty: u64,
}

impl StageDist {
    const fn new() -> Self {
        Self {
            stages: [Dist::new(); STAGE_COUNT],
            pixels_sum: 0,
            pixels_max: 0,
            blits_sum: 0,
            regions_sum: 0,
            damage_sum: 0,
            shadow_clip: 0,
            shadow_examined: 0,
            shadow_mask_reads: 0,
            shadow_blended: 0,
            shadow_calls: 0,
            frames: 0,
            empty: 0,
        }
    }
}

fn rdtsc() -> u64 {
    let low: u32;
    let high: u32;
    // SAFETY: reading the counter has no side effects and needs no privilege.
    unsafe {
        asm!("rdtsc", out("eax") low, out("edx") high, options(nomem, nostack, preserves_flags));
    }
    ((high as u64) << 32) | low as u64
}

/// The frame-interval histogram's bucket edges, in milliseconds.
///
/// Twelve one-millisecond buckets cover 0 to 12: that is where a frame lands
/// when the pacing is not what holds it back. The tail is coarse - 16, 20, 24,
/// 32 - because what a slow frame is worth knowing is that it happened, not
/// how far past the edge it went. One bucket past the last edge holds the rest.
const BUCKET_EDGES: [f32; 16] = [
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 16.0, 20.0, 24.0, 32.0,
];

/// The edges, and the overflow bucket above them.
const BUCKETS: usize = BUCKET_EDGES.len() + 1;

/// One label per bucket: the range it covers, so a count reads without the
/// reader holding the edge table in their head.
const BUCKET_LABELS: [&str; BUCKETS] = [
    "0-1", "1-2", "2-3", "3-4", "4-5", "5-6", "6-7", "7-8", "8-9", "9-10", "10-11", "11-12",
    "12-16", "16-20", "20-24", "24-32", "32+",
];

/// Which bucket a frame interval falls in.
fn bucket_of(millis: f32) -> usize {
    for (index, edge) in BUCKET_EDGES.iter().enumerate() {
        if millis < *edge {
            return index;
        }
    }
    BUCKET_EDGES.len()
}

/// Puts one rectangle of the 1280x800 canvas on a screen that cannot hold it
/// at its own size.
///
/// Nearest neighbour: a destination pixel takes the colour of the source pixel
/// its corner falls in. A box filter would look better at a 0.8 scale and it is
/// not what is here - the machine this is measured on charges about a tenth of
/// a microsecond a pixel, so four samples would quadruple a cost that was
/// already the frame's largest.
///
/// Two things make it affordable, and both were measured rather than assumed.
/// It copies a damaged rectangle, not the screen: a frame that changes a
/// hundred pixels must not rescale six hundred thousand. And it copies words
/// through raw pointers rather than through the surface's own accessors, which
/// do origin arithmetic and a bounds check a pixel.
fn scale_rect(
    source: &abi::Surface,
    target: &abi::Surface,
    dest: abi::surface::Rect,
    region: abi::surface::Rect,
) {
    if dest.w <= 0 || dest.h <= 0 || region.w <= 0 || region.h <= 0 {
        return;
    }
    // Which part of the drawn box this rectangle owns. Rounded outward, so a
    // rectangle covers every destination pixel its source touches.
    let dx0 = dest.x + (region.x * dest.w) / 1280;
    let dx1 = dest.x + ((region.right() * dest.w + 1279) / 1280).min(dest.w);
    let dy0 = dest.y + (region.y * dest.h) / 800;
    let dy1 = dest.y + ((region.bottom() * dest.h + 799) / 800).min(dest.h);
    if dx1 <= dx0 || dy1 <= dy0 {
        return;
    }
    // (1280 << 16) / dest.w and (800 << 16) / dest.h: the mapping is a multiply
    // and a shift a pixel instead of a division a pixel, because an integer
    // division is a helper call on this machine.
    let step_x = ((1280i64) << 16) / dest.w as i64;
    let step_y = ((800i64) << 16) / dest.h as i64;
    let source_base = source.base() as *const u8;
    let target_base = target.base() as *mut u8;
    let source_stride = source.stride();
    let target_stride = target.stride();
    for dy in dy0..dy1 {
        let source_y = (((dy - dest.y) as i64 * step_y) >> 16) as usize;
        let mut x_fixed = (dx0 - dest.x) as i64 * step_x;
        let row = unsafe { source_base.add(source_y * source_stride) } as *const u32;
        let out = unsafe { target_base.add(dy as usize * target_stride) } as *mut u32;
        for dx in dx0..dx1 {
            let source_x = (x_fixed >> 16) as usize;
            // SAFETY: both surfaces are the screen's format and the screen's
            // own memory, the source index is inside 1280x800, and the
            // destination index is inside the rectangle the caller asked for.
            let colour = unsafe { core::ptr::read_volatile(row.add(source_x)) };
            unsafe { core::ptr::write_volatile(out.add(dx as usize), colour) };
            x_fixed += step_x;
        }
    }
}

/// The whole canvas, for the first frame.
fn scale_into(source: &abi::Surface, target: &abi::Surface, dest: abi::surface::Rect) {
    scale_rect(source, target, dest, abi::surface::Rect::new(0, 0, 1280, 800));
}

/// A serial line longer than the 128-byte `Buf` the screen's text is built in.
///
/// The kernel prefixes every write from a program with the tick it was made at,
/// so a line sent in pieces comes back as several lines with several prefixes.
/// One line means one write, which means a buffer that holds the whole thing.
struct Line {
    bytes: [u8; 768],
    len: usize,
}

impl Line {
    const fn new() -> Self {
        Self {
            bytes: [0; 768],
            len: 0,
        }
    }

    fn push_str(&mut self, text: &str) -> &mut Self {
        for byte in text.bytes() {
            self.push_byte(byte);
        }
        self
    }

    fn push_u64(&mut self, value: u64) -> &mut Self {
        let mut digits = [0u8; 20];
        let mut count = 0;
        let mut remaining = value;
        loop {
            digits[count] = b'0' + (remaining % 10) as u8;
            remaining /= 10;
            count += 1;
            if remaining == 0 || count == 20 {
                break;
            }
        }
        while count > 0 {
            count -= 1;
            self.push_byte(digits[count]);
        }
        self
    }

    /// Two decimal places, rounded the way `Buf::push_fixed2` rounds.
    fn push_fixed2(&mut self, value: f32) -> &mut Self {
        if !(value.is_finite()) || value < 0.0 {
            return self.push_str("--");
        }
        let hundredths = (value * 100.0 + 0.5) as u64;
        self.push_u64(hundredths / 100);
        self.push_byte(b'.');
        let rest = hundredths % 100;
        if rest < 10 {
            self.push_byte(b'0');
        }
        self.push_u64(rest)
    }

    fn push_byte(&mut self, byte: u8) {
        if self.len < self.bytes.len() {
            self.bytes[self.len] = byte;
            self.len += 1;
        }
    }

    fn write(&self) {
        debug_write(&self.bytes[..self.len]);
    }
}

/// The histogram, once, as one line on the serial console.
///
/// `samples` counts frame periods: the loop's first turn is the distance from
/// setting up to arriving, not a period, and is left out of the count.
fn print_histogram(
    samples: u64,
    buckets: &[u64; BUCKETS],
    min: f32,
    max: f32,
    mean: f32,
    span_ms: f32,
) {
    // The bucket the middle sample is in, and the one the ninety-fifth
    // percentile is in, found by walking the cumulative count: a bucket array
    // is already in order and there is nothing to sort.
    let mut median = BUCKETS - 1;
    let mut p95 = BUCKETS - 1;
    let mut cumulative = 0u64;
    for index in 0..BUCKETS {
        cumulative += buckets[index];
        if cumulative * 2 >= samples {
            median = index;
            break;
        }
    }
    cumulative = 0;
    for index in 0..BUCKETS {
        cumulative += buckets[index];
        if cumulative * 100 >= samples * 95 {
            p95 = index;
            break;
        }
    }

    let mut line = Line::new();
    line.push_str("program: frame interval histogram over ")
        .push_u64(samples)
        .push_str(" frames (frame time from rdtsc, one sample a frame): min ")
        .push_fixed2(min)
        .push_str(" ms, median in bucket ")
        .push_str(BUCKET_LABELS[median])
        .push_str(" ms, p95 in bucket ")
        .push_str(BUCKET_LABELS[p95])
        .push_str(" ms, max ")
        .push_fixed2(max)
        .push_str(" ms; counts (ms) ");
    for index in 0..BUCKETS {
        line.push_str(BUCKET_LABELS[index])
            .push_str(":")
            .push_u64(buckets[index])
            .push_str(if index + 1 == BUCKETS { "; " } else { ", " });
    }
    line.push_str("mean ")
        .push_fixed2(mean)
        .push_str(" ms, ")
        .push_fixed2(if mean > 0.0 { 1000.0 / mean } else { 0.0 })
        .push_str(" fps over ")
        .push_fixed2(span_ms / 1000.0)
        .push_str(" s. Median and p95 are the bucket that contains them, not an interpolated value.\n");
    line.write();
}

/// Where the loader maps the screen: the memory the display scans out.
const SCREEN: usize = 0x0000_0000_5400_0000;
/// The canvas the frame is composed into, in this program's own arena.
const SURFACE: usize = 0x0000_0000_5800_0000;

/// Prints the numbers the boot check asserts, read from the screen itself.
///
/// Called once, after the first frame has been copied onto the display: the
/// frame is composed into the canvas and copied to the screen in one pass, so a
/// number read before that copy would describe a frame that is not there yet.
fn report_frame(
    screen_width: usize,
    screen_height: usize,
    screen_stride: usize,
    dest: abi::surface::Rect,
    window_count: usize,
    rim: f32,
    top: usize,
    arena_used: usize,
    scaled: bool,
) {
    let _ = (screen_width, screen_height);
    // How a destination pixel maps back to the composition. At 1:1 the canvas
    // sits at `dest` in the screen and the map is a subtraction; when the screen
    // is smaller than the composition the desktop scales it, and this has to use
    // the same multiply-and-shift `scale_rect` does or the comparison would
    // disagree with the copy by rounding and report a fault that is not there.
    let step_x = if scaled { ((1280i64) << 16) / dest.w.max(1) as i64 } else { 1 };
    let step_y = if scaled { ((800i64) << 16) / dest.h.max(1) as i64 } else { 1 };
    let mut on_screen = 0u64;
    let mut screen_sum = 0u64;
    // The screen is read the same way the machine page is: a volatile load a
    // word, not a slice. A `&[u32]` over it would promise that nothing writes
    // it, and the program has just finished writing it through the surface -
    // the compositor's canvas is this same memory. That is the shape that cost
    // an afternoon in `desktop.update`; there is no reason to keep a second
    // copy of it here.
    // The screen is read here, after the frame has been copied onto it. The
    // frame is composed into the canvas and reaches the display in one copy at
    // the end of the frame, so reading the display's memory before that copy
    // reads the frame before it arrived.
    let stride_words = screen_stride / 4;
    for y in dest.y as usize..(dest.y + dest.h) as usize {
        for x in dest.x as usize..(dest.x + dest.w) as usize {
            // SAFETY: the loader mapped the screen for this program with its
            // real pitch, and a volatile load is how memory another writer has
            // touched is read.
            let word =
                unsafe { core::ptr::read_volatile((SCREEN as *const u32).add(y * stride_words + x)) };
            screen_sum = screen_sum.wrapping_add(
                (word as u64) ^ (((y as i32 - dest.y) * 1280 + (x as i32 - dest.x)) as u64 & 0xffff),
            );
            if word != 0 {
                on_screen += 1;
            }
        }
    }
    // What the copy put on the screen, against what the canvas holds: they must
    // be the same pixels, and where they are not says which part of the frame
    // the copy missed.
    let mut differing = 0u64;
    let mut first = (usize::MAX, usize::MAX);
    for y in dest.y as usize..(dest.y + dest.h) as usize {
        for x in dest.x as usize..(dest.x + dest.w) as usize {
            let (canvas_x, canvas_y) = if scaled {
                (
                    (((x as i64 - dest.x as i64) * step_x) >> 16) as usize,
                    (((y as i64 - dest.y as i64) * step_y) >> 16) as usize,
                )
            } else {
                ((x - dest.x as usize), (y - dest.y as usize))
            };
            // SAFETY: as above, two mapped buffers read a word at a time. The
            // composition is 1280x800 whatever the screen is, and both indices
            // are inside it: at 1:1 by the rectangle, scaled by the same map the
            // copy used.
            let canvas_word = unsafe {
                core::ptr::read_volatile((SURFACE as *const u32).add(canvas_y * 1280 + canvas_x))
            };
            let screen_word =
                unsafe { core::ptr::read_volatile((SCREEN as *const u32).add(y * stride_words + x)) };
            if canvas_word != screen_word {
                differing += 1;
                if first.0 == usize::MAX {
                    first = (x, y);
                }
            }
        }
    }
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: canvas and screen differ at ")
            .push_u64(differing)
            .push_str(" pixels, first ")
            .push_u64(first.0 as u64)
            .push_str(",")
            .push_u64(first.1 as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    let mut line = gfx::fmt::Buf::new();
    line.push_str("desktop: ")
        .push_u64(window_count as u64)
        .push_str(" windows, rim ")
        .push_u64(rim as u64)
        .push_str(", top ")
        .push_u64(top as u64)
        .push_str(", on screen ")
        .push_u64(on_screen)
        .push_str(" px, screen checksum ")
        .push_u64(screen_sum & 0xffff_ffff)
        .push_str(", arena used ")
        .push_u64(arena_used as u64)
        .push_str(if scaled { ", drawn scaled\n" } else { ", drawn one to one\n" });
    debug_write(line.as_str().as_bytes());
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    // The tick this program began at: the first frame's distance from power-on
    // is the machine's boot time plus this program's own time to a frame, and
    // both halves are measured rather than assumed.
    let program_start = rdtsc();
    // The C library's heap, in the program that will use it: three blocks, a
    // grow, a free, and the counters. This runs before the first frame so the
    // line is in the log even if drawing fails later.
    heap_check();
    // Named so that a link failure is a link failure and not a mystery: if the
    // desktop's own code is not in the image, this does not compile. These are
    // the desktop's own pieces - its window count, its rim geometry, its
    // layout arithmetic - reached from a program that has no kernel in it.
    let window_count = desktop::WINDOW_COUNT;
    let rim = desktop::RIM_LIFT_FOCUSED;
    let mut order: [usize; desktop::WINDOW_COUNT] = [0; desktop::WINDOW_COUNT];
    desktop::raise_to_top(&mut order, 1);
    // The region the machine granted this program, and an allocator over it.
    // The desktop's buffers come out of a region exactly like this one.
    // Where the arena is, asked of the machine: the loader maps it and
    // publishes the address in the counters page. Spelled as a constant here
    // it was folded into every use, and the fourth panel's buffers came back
    // with a null pointer - see docs/desktop-port.md.
    let machine = Page::at(0x0000_0000_7000_0000);
    let arena_base = machine.read(abi::machine::ARENA) as usize;
    const ARENA_BYTES: usize = 8192 * 4096;
    let mut bump = 0usize;
    let mut sum = 0u64;
    for round in 0..3u8 {
        let start = bump;
        if start + 4096 > ARENA_BYTES {
            debug_write(b"desktop: DEFECT, the arena refused an allocation\n");
            break;
        }
        bump = start + 4096;
        // SAFETY: inside the region the loader mapped writable for this
        // program, and the bump only moves up.
        let slice = unsafe {
            core::slice::from_raw_parts_mut((arena_base + start) as *mut u8, 4096)
        };
        for (index, byte) in slice.iter_mut().enumerate() {
            *byte = (index as u8).wrapping_add(round).wrapping_mul(7);
        }
        for (index, byte) in slice.iter().enumerate() {
            sum += (*byte as u64) ^ (index as u64 & 0xff);
        }
    }
    // The surface: written at its first byte, its last byte, and its middle,
    // to show the region is there and that the size is what it says.
    const SURFACE_BYTES: usize = 1280 * 800 * 4;
    let mut surface_sum = 0u64;
    for at in [0usize, SURFACE_BYTES / 2, SURFACE_BYTES - 4] {
        // SAFETY: inside the region the loader mapped for this program.
        let word = (SURFACE + at) as *mut u32;
        unsafe { core::ptr::write_volatile(word, 0x11223344) };
        surface_sum += unsafe { core::ptr::read_volatile(word) } as u64;
    }
    // The desktop's own backdrop, drawn by the desktop's own code, into a
    // surface this program was granted. The format is the order the fast path
    // is written for; get it wrong and every pixel takes the generic route.
    // The screen's format, asked of the machine rather than assumed: the
    // counters page carries the display's width, height, stride and its three
    // channels, and this machine's order is red at sixteen, blue at nothing.
    // Assuming the other way round draws every red as blue.
    let channel = |slot: usize| {
        let packed = machine.read(slot);
        abi::surface::Channel {
            shift: (packed & 0xff) as u8,
            max: ((packed >> 8) & 0xffff_ffff) as u32,
        }
    };
    let format = abi::surface::PixelFormat {
        red: channel(11),
        green: channel(12),
        blue: channel(13),
        bytes_per_pixel: machine.read(abi::machine::BYTES_PER_PIXEL) as usize,
    };
    // The screen this machine actually has, not the one the emulator has. The
    // layout is drawn at 1280x800 and stays that size; on a larger screen it
    // goes at the top left with the real row pitch, and on a screen that
    // cannot hold it there is nothing honest to draw, so the program says what
    // it found and stops rather than writing past the framebuffer.
    let screen_width = machine.read(abi::machine::WIDTH) as usize;
    let screen_height = machine.read(abi::machine::HEIGHT) as usize;
    let screen_stride = machine.read(abi::machine::STRIDE) as usize;
    {
        let mut line = Line::new();
        line.push_str("program: the screen is ")
            .push_u64(screen_width as u64)
            .push_str("x")
            .push_u64(screen_height as u64)
            .push_str(", stride ")
            .push_u64(screen_stride as u64)
            .push_str(", ")
            .push_u64(format.bytes_per_pixel as u64)
            .push_str(" bytes a pixel\n");
        line.write();
    }
    // Three ways a screen can be, and each gets an honest answer:
    //
    // - big enough for 1280x800: draw at 1:1, at the top left, as it always
    //   did. A real monitor is usually bigger than the design and this is the
    //   path every frame of this project so far has taken.
    // - at least 800x600: the whole composition scaled down to fit, aspect
    //   kept, centred. This is the virtual machine case - a VM's firmware
    //   commonly offers 1024x768 or 800x600, and a refusal line there is a
    //   worse answer than a smaller desktop.
    // - smaller than 800x600: nothing honest to draw at that size, so it says
    //   what it needs and stops.
    const MIN_SCREEN_W: usize = 800;
    const MIN_SCREEN_H: usize = 600;
    let one_to_one = screen_width >= 1280 && screen_height >= 800;
    if !one_to_one && (screen_width < MIN_SCREEN_W || screen_height < MIN_SCREEN_H) {
        let mut line = Line::new();
        line.push_str("program: DEFECT, this screen cannot hold the desktop. It needs at least ")
            .push_u64(MIN_SCREEN_W as u64)
            .push_str("x")
            .push_u64(MIN_SCREEN_H as u64)
            .push_str(" (and 1280x800 to be drawn at full size); this one has ")
            .push_u64(screen_width as u64)
            .push_str("x")
            .push_u64(screen_height as u64)
            .push_str(" at stride ")
            .push_u64(screen_stride as u64)
            .push_str(".\n");
        line.write();
        exit();
    }
    // Where the composition lands on the screen. 1:1 at the origin when it
    // fits, otherwise the largest 8:5 box that fits, centred.
    let dest = desktop::composition_rect(screen_width as i32, screen_height as i32);
    {
        let mut line = Line::new();
        line.push_str("program: drawing ")
            .push_u64(dest.w as u64)
            .push_str("x")
            .push_u64(dest.h as u64)
            .push_str(" at ")
            .push_u64(dest.x as u64)
            .push_str(",")
            .push_u64(dest.y as u64)
            .push_str(if one_to_one {
                " on the screen, at its own size\n"
            } else {
                " on the screen, scaled to fit and centred\n"
            });
        line.write();
    }
    let canvas = unsafe { abi::Surface::new(SURFACE as *mut u8, 1280, 800, 1280 * 4, format) };
    // The screen itself, mapped as device memory by the loader: the same
    // buffer the display scans out. What is painted here is on the display
    // until something paints over it.
    // The screen is the size it really is, at both paths.
    //
    // At 1:1 this used to be declared the design size, 1280x800, whatever the
    // screen was - and at 1280x800 that is the same thing, which is why every
    // measurement before this one agreed with it. On a 1920x1080 screen it was a
    // surface that lied about itself: the first-frame fill covered 1280x800 of
    // it, copy_rect clipped the composition to those bounds, and the readback
    // walked a rectangle that ran past them. That is what 389,110 differing
    // pixels and a composition sitting in the top left corner were made of.
    let screen =
        unsafe { abi::Surface::new(SCREEN as *mut u8, screen_width, screen_height, screen_stride, format) };
    // The desktop's own buffers, built by the same code the kernel uses, from
    // the memory this program was granted rather than from the kernel's heap.
    let arena = Bump::new(arena_base + 8, ARENA_BYTES - 8);
    let mut touch_ticks = 0u64;
    // First touch, measured. The arena is mapped, but nothing in it has been
    // written: the first write to each page takes a fault, and on this machine
    // a fault is not cheap. The machine page publishes interrupt counters and
    // no exception ones, so the cost of the faults is measured rather than
    // their number: one volatile read of one word in every page of the arena,
    // before anything else has used it.
    {
        let per_millisecond = machine.read(abi::machine::TICKS_PER_MILLISECOND).max(1);
        let touch_start = rdtsc();
        let mut touched = 0u64;
        let mut at = arena_base;
        while at < arena_base + ARENA_BYTES {
            // SAFETY: inside the region the loader mapped writable for this
            // program, one word a page, read so the page is brought in.
            let word = unsafe { core::ptr::read_volatile(at as *const u64) };
            core::hint::black_box(word);
            touched += 1;
            at += 4096;
        }
        touch_ticks = rdtsc().wrapping_sub(touch_start);
        let touch_ms = (touch_ticks as f64 / per_millisecond as f64) as f32;
        let mut line = Line::new();
        line.push_str("program: arena first touch, ")
            .push_u64(touched)
            .push_str(" pages of 4096 bytes, one word read from each, ")
            .push_fixed2(touch_ms)
            .push_str(" ms. The machine page publishes no page-fault count, so this is what the faults cost, not how many there were.\n");
        line.write();
    }
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: arena before the buffers, used ")
            .push_u64(arena.used() as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    let buffers_started = rdtsc();
    let buffers = match scene::buffers(&arena) {
        Ok(buffers) => buffers,
        Err(error) => {
            debug_write(b"desktop: DEFECT, ");
            debug_write(error.as_bytes());
            debug_write(b"\n");
            exit()
        }
    };
    let buffers_ms = rdtsc().wrapping_sub(buffers_started);
    debug_write(b"desktop: buffers built\n");
    crumb(2);
    let layout = desktop::Layout::for_screen(1280, 800);
    let scene::Buffers {
        backplate,
        canvas: _canvas,
        mut windows,
        rail,
        main_panel,
        right_panel,
        bar,
    } = buffers;
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: after the buffers, used ")
            .push_u64(arena.used() as u64)
            .push_str(" (backplate, window canvases, shadows, four panels)\n");
        debug_write(line.as_str().as_bytes());
    }
    let glass_started = rdtsc();
    let glass = [
        {
            let mut glass = scene::make_glass(
                scene::RAIL_RECT,
                rail,
                format,
            );
            glass.set_face(glass::glass::Face::FRAME);
            glass
        },
        scene::make_glass(
            scene::MAIN_RECT,
            main_panel,
            format,
        ),
        scene::make_glass(
            scene::RIGHT_RECT,
            right_panel,
            format,
        ),
        scene::make_glass(
            scene::BAR_RECT,
            bar,
            format,
        ),
    ];
    let glass_ms = rdtsc().wrapping_sub(glass_started);
    crumb(3);
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: format red ")
            .push_u64(format.red.shift as u64)
            .push_str("/")
            .push_u64(format.red.max as u64)
            .push_str(" green ")
            .push_u64(format.green.shift as u64)
            .push_str("/")
            .push_u64(format.green.max as u64)
            .push_str(" blue ")
            .push_u64(format.blue.shift as u64)
            .push_str("/")
            .push_u64(format.blue.max as u64)
            .push_str(" bpp ")
            .push_u64(format.bytes_per_pixel as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: screen base ")
            .push_u64(screen.base() as usize as u64)
            .push_str(" stride ")
            .push_u64(screen.stride() as u64)
            .push_str(" w ")
            .push_u64(screen.width as u64)
            .push_str(" h ")
            .push_u64(screen.height as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
        for (index, panel_glass) in glass.iter().enumerate() {
            let at = panel_glass.debug_addresses();
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: glass ")
                .push_u64(index as u64)
                .push_str(" wide_a ")
                .push_u64(at[0] as u64)
                .push_str(" wide_b ")
                .push_u64(at[1] as u64)
                .push_str(" blur ")
                .push_u64(at[2] as u64)
                .push_str(" backdrop ")
                .push_u64(at[3] as u64)
                .push_str(" layer ")
                .push_u64(at[4] as u64)
                .push_str("\n");
            debug_write(line.as_str().as_bytes());
        }
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: arena used ")
            .push_u64(arena.used() as u64)
            .push_str(" of ")
            .push_u64(scene::heap_bytes() as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: after the scene and the panels, arena used ")
            .push_u64(arena.used() as u64)
            .push_str(" of ")
            .push_u64(scene::heap_bytes() as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    let desktop_started = rdtsc();
    let mut desktop = desktop::Desktop::new(layout, glass, 0);
    let desktop_ms = rdtsc().wrapping_sub(desktop_started);
    let backplate = unsafe {
        abi::Surface::from_buffer(backplate.as_mut_ptr(), scene::SCREEN_WIDTH, scene::SCREEN_HEIGHT, format)
    };
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: after the desktop and the backplate, arena used ")
            .push_u64(arena.used() as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    crumb(4);
    // When the composition is scaled, the desktop composes into its own
    // 1280x800 canvas and the scaled copy is what reaches the screen. At 1:1
    // it composes into the screen itself, which is what it has always done.
    // The type on this screen comes out of a file now: opened by name on the
    // volume, read into the arena, parsed here. What it says is printed so the
    // host can be asked the same questions about the same bytes.
    let font_started = rdtsc();
    let loaded_font = load_font(&arena);
    match &loaded_font {
        Some(loaded) => describe_font(loaded),
        None => debug_write(b"font: DEFECT, no font was loaded\n"),
    }
    let font_ms = rdtsc().wrapping_sub(font_started);
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("font: the file took ")
            .push_u64(font_ms)
            .push_str(" ticks to open, read and parse\n");
        debug_write(line.as_str().as_bytes());
    }
    // The composition target is always the canvas, never the screen. Composing
    // into the framebuffer means every pixel is written into the memory the
    // display is reading at that moment, so a frame is on screen half drawn:
    // the tearing is the display catching the composition in the act. The
    // canvas is a buffer of its own, the frame is finished there, and the screen
    // is written once at the end of the frame, from one buffer to the other.
    let mut reported = false;
    let mut compositor = desktop::compositor::Compositor::new(backplate, canvas.view());
    // The compositor has no clock of its own; it is handed this one so it can
    // say what each of its operations cost instead of only what the frame cost.
    compositor.tick = Some(rdtsc);
    // Idle frames and drag frames are kept apart rather than averaged into one
    // number: they are not the same workload, and the drag is the one a frame
    // time is really about.
    let mut stage_dists = [StageDist::new(); 2];
    let target = &canvas;
    crumb(5);
    let background_started = rdtsc();
    compositor.build_background(target, &desktop.scene());
    let background_ms = rdtsc().wrapping_sub(background_started);
    crumb(6);
    for index in 0..4 {
        crumb(10 + index as u64);
        let backdrop = compositor.backdrop();
        crumb(20 + index as u64);
        desktop.glass[index].rebuild(
            backdrop,
            &desktop.panel_shape(index),
            desktop.panel_tint(index),
            &glass::refraction::Bevel::current(),
            desktop.light_direction(index),
        );
        crumb(30 + index as u64);
    }
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: after the glass, arena used ")
            .push_u64(arena.used() as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    crumb(40);
    for (index, panel_glass) in desktop.glass.iter().enumerate() {
        let at = panel_glass.debug_addresses();
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: built glass ")
            .push_u64(index as u64)
            .push_str(" wide_a ")
            .push_u64(at[0] as u64)
            .push_str(" wide_b ")
            .push_u64(at[1] as u64)
            .push_str(" blur ")
            .push_u64(at[2] as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    let shadows_started = rdtsc();
    {
        let layers = desktop.layers();
        compositor.paint_shadows(&layers);
    }
    let shadows_ms = rdtsc().wrapping_sub(shadows_started);
    crumb(41);
    debug_write(b"desktop: painting the screen\n");
    // The desktop goes to the screen the way the kernel puts it there: each
    // panel's finished layer blitted over the scene already on the screen. No
    // composite - with no window attached the desktop's canvas is the
    // backplate, and painting the panels into it would destroy the scene
    // underneath them.
    let blit_started = rdtsc();
    {
        let bounds = target.bounds();
        for layer in desktop.layers() {
            layer.blit(target, bounds);
        }
    }
    let blit_ms = rdtsc().wrapping_sub(blit_started);
    crumb(42);
    debug_write(b"desktop: the screen was painted\n");
    // The windows, bottom of the stack first, each built from the frame the
    // desktop has just been blitted into: a window is not in its own backdrop,
    // which is the whole of what a window's glass needs. The slots and the
    // rectangles outlive this block: every frame after it asks the compositor
    // where the windows are now, not where they were born.
    let mut slots: [usize; 2] = [0; 2];
    let mut last_rects: [kit::surface::Rect; 2] = [desktop.window_rect(0), desktop.window_rect(1)];
    let windows_started = rdtsc();
    {
        let order = desktop.window_order();
        for position in 0..2 {
            let index = order[position];
            match scene::build_window(
                index,
                &mut windows[index],
                &desktop,
                target,
                format,
                &mut compositor,
                0,
                true,
            ) {
                Some(_) => {
                    slots[index] = position + 1;
                }
                None => {
                    debug_write(b"program: DEFECT, no room for the window\n");
                }
            }
        }
    }
    let windows_ms = rdtsc().wrapping_sub(windows_started);
    crumb(43);
    {
        let mut line = gfx::fmt::Buf::new();
        line.push_str("program: after the windows, arena used ")
            .push_u64(arena.used() as u64)
            .push_str(" of ")
            .push_u64(scene::heap_bytes() as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    debug_write(b"program: the windows are built\n");
    // A window from another program, if one exists: built on the first frame
    // it does, and refreshed whenever that program presents a new frame. The
    // kernel holds the surface; it is mapped here read-only, so this desktop can
    // read the other program's frame and cannot change it.
    let mut foreign: Option<(abi::Surface, abi::surface::Rect, usize, usize, usize)> = None;
    let mut foreign_frames: u32 = 0;
    let mut foreign_facts = match arena.words(3) {
        Some(words) => words.as_mut_ptr() as usize,
        None => 0,
    };

    // One frame, composed where it is scanned out: the desktop, its panels,
    // their shadows, and the two windows on top of them. This is the call the
    // kernel makes every frame; the program makes it once.
    let present_started = rdtsc();
    {
        let mut damage = desktop::compositor::Damage::new();
        for index in 0..2 {
            damage.add(desktop.window_rect(index).inset(-24));
        }
        if let Some((_, rect, _, _, _)) = foreign {
            damage.add(rect.inset(-24));
        }
        // Only the windows: the desktop itself is already on the screen, put
        // there by the blit above. A whole-screen compose here reads the
        // backplate into every pixel, and the backplate is not the scene.
        let layers = desktop.layers();
        compositor.present(
            target,
            &mut damage,
            &layers,
            &mut |surface, region| {
                desktop.paint(surface, region);
            },
            &mut |surface, region| {
                desktop.paint_overlay(surface, region);
            },
        );
    }
    if !one_to_one {
        scale_into(&canvas, &screen, dest);
    }
    let present_ms = rdtsc().wrapping_sub(present_started);
    crumb(44);
    debug_write(b"program: the frame is up\n");


    // The four stages of the panel build, from the four panels, and the sum
    // they add up to. The whole the sum is part of is the program's own time,
    // so what the four do not cover is the difference and not a mystery.
    {
        let mut backdrop = 0u64;
        let mut blur = 0u64;
        let mut bevel = 0u64;
        let mut shadow = 0u64;
        let mut interior = 0u64;
        let mut rim = 0u64;
        for panel_glass in desktop.glass.iter() {
            let stages = panel_glass.stages;
            backdrop += stages.backdrop;
            blur += stages.blur;
            bevel += stages.bevel;
            shadow += stages.shadow;
            interior += stages.interior;
            rim += stages.rim;
        }
        let sum = backdrop + blur + bevel + shadow;
        let per_millisecond = machine.read(abi::machine::TICKS_PER_MILLISECOND).max(1);
        let to_ms = |ticks: u64| (ticks as f64 / per_millisecond as f64) as f32;
        let here = rdtsc().wrapping_sub(program_start);
        let mut line = Line::new();
        line.push_str("program: panel stages, four panels, rdtsc at ")
            .push_u64(per_millisecond)
            .push_str(" ticks a millisecond: backdrop ")
            .push_fixed2(to_ms(backdrop))
            .push_str(" ms, blur ")
            .push_fixed2(to_ms(blur))
            .push_str(" ms, bevel ")
            .push_fixed2(to_ms(bevel))
            .push_str(" ms, shadow ")
            .push_fixed2(to_ms(shadow))
            .push_str(" ms, sum ")
            .push_fixed2(to_ms(sum))
            .push_str(" ms; the two in the rebuild that are not among the four: interior ")
            .push_fixed2(to_ms(interior))
            .push_str(" ms, rim ")
            .push_fixed2(to_ms(rim))
            .push_str(" ms, so the four rebuilds are ")
            .push_fixed2(to_ms(sum + interior + rim))
            .push_str(" ms; of ")
            .push_fixed2(to_ms(here))
            .push_str(" ms in this program to here; the rest is the arena touch, the interior fill, the rim, the shadow paint, the window builds, the blit and the screen readback.\n");
        line.write();
    }
    // Everything else the program does to get to the frame, named: the four
    // stages above are 404 ms of it, and a breakdown that stops there explains
    // a seventh of the time.
    {
        let per_millisecond = machine.read(abi::machine::TICKS_PER_MILLISECOND).max(1);
        let to_ms = |ticks: u64| (ticks as f64 / per_millisecond as f64) as f32;
        let mut line = Line::new();
        line.push_str("program: the rest, measured the same way: arena touch ")
            .push_fixed2(to_ms(touch_ticks))
            .push_str(" ms, buffers ")
            .push_fixed2(to_ms(buffers_ms))
            .push_str(" ms, make_glass ")
            .push_fixed2(to_ms(glass_ms))
            .push_str(" ms, Desktop::new ")
            .push_fixed2(to_ms(desktop_ms))
            .push_str(" ms, background ")
            .push_fixed2(to_ms(background_ms))
            .push_str(" ms, shadow paint ")
            .push_fixed2(to_ms(shadows_ms))
            .push_str(" ms, blit ")
            .push_fixed2(to_ms(blit_ms))
            .push_str(" ms, window builds ")
            .push_fixed2(to_ms(windows_ms))
            .push_str(" ms, present ")
            .push_fixed2(to_ms(present_ms))
            .push_str(" ms.\n");
        line.write();
    }
    // The number this project is measured by: power-on to a frame on the
    // screen. The frame is this program's, so the measurement is too - the
    // kernel hands over the tick the machine started at and the program
    // subtracts its own reading from it.
    {
        let per_millisecond = machine.read(abi::machine::TICKS_PER_MILLISECOND).max(1);
        let boot = machine.read(abi::machine::BOOT_MILLIS);
        let here = rdtsc().wrapping_sub(program_start) / per_millisecond;
        let mut line = gfx::fmt::Buf::new();
        // The panel shows power-on to this frame; the log says what it is made
        // of, because a single number nobody can take apart is a number nobody
        // can check.
        line.push_str("program: first frame ")
            .push_u64(boot.saturating_add(here))
            .push_str(" ms after power-on (")
            .push_u64(boot)
            .push_str(" ms of firmware, bootloader and kernel, ")
            .push_u64(here)
            .push_str(" ms in this program)\n");
        debug_write(line.as_str().as_bytes());
    }
    // The three rectangles the row band depends on, printed once so a frame can
    // be checked against arithmetic instead of against an impression. The band
    // is row_band(), which is the row's hit rectangle; it must sit inside the
    // content box and inside the window it belongs to.
    {
        let mut line = gfx::fmt::Buf::new();
        let main = desktop.content_box();
        let band = desktop.row_band(0);
        line.push_str("program: content box ")
            .push_u64(main.x as u64)
            .push_str(",")
            .push_u64(main.y as u64)
            .push_str(" ")
            .push_u64(main.w as u64)
            .push_str("x")
            .push_u64(main.h as u64)
            .push_str(", row 0 band ")
            .push_u64(band.x as u64)
            .push_str(",")
            .push_u64(band.y as u64)
            .push_str(" ")
            .push_u64(band.w as u64)
            .push_str("x")
            .push_u64(band.h as u64)
            .push_str(", row 2 band ")
            .push_u64(desktop.row_band(2).x as u64)
            .push_str(",")
            .push_u64(desktop.row_band(2).y as u64)
            .push_str(" ")
            .push_u64(desktop.row_band(2).w as u64)
            .push_str("x")
            .push_u64(desktop.row_band(2).h as u64)
            .push_str("\n");
        debug_write(line.as_str().as_bytes());
    }
    // The frame loop is the program's. Every turn it asks the machine what has
    // changed - the clock, the counters and the pointer, all read out of the
    // page the kernel keeps current - lets the desktop decide what that
    // damages, composes those regions and puts them on the screen. Then it
    // gives the rest of its turn back with YIELD, so the kernel's own threads
    // run: a program that spun here would keep the machine's work from
    // happening.
    let clock = PageClock { page: machine };
    let mut input = PageInput {
        page: machine,
        // Whatever was queued before this program started is not for it.
        seen: machine.read(abi::machine::KEY_COUNT),
    };
    let storage = PageStorage::new(machine);
    // The row's words, printed once so the number on the screen has a raw
    // source to be compared against.
    let mut said = abi::fmt::Buf::new();
    said.push_str("storage: ").push_str(storage.label()).push_str("\n");
    debug_write(said.as_str().as_bytes());
    let display = PageDisplay::new(machine);
    let network = PageNetwork::new(machine);
    let mut power = abi::service::mock::Mock::new();
    let mut damage = desktop::compositor::Damage::new();
    let mut frames = 0u64;
    let mut buttons: u8 = 0;
    // The numbers the right panel prints are the frame loop's own: it measures
    // what it costs, how much it damaged and how often it runs, and takes the
    // machine's counters from the page.
    let per_millisecond = machine.read(abi::machine::TICKS_PER_MILLISECOND).max(1);
    let boot_millis = machine.read(abi::machine::BOOT_MILLIS);
    if boot_millis > 0 {
        // The panel says power-on to this frame, so it gets the whole number:
        // the machine's boot plus this program own time to a frame.
        desktop.stats.boot_ms = Some(boot_millis.saturating_add(
            rdtsc().wrapping_sub(program_start)
                / machine.read(abi::machine::TICKS_PER_MILLISECOND).max(1),
        ));
    }
    let mut last = rdtsc();
    let mut last_millis = clock.millis();
    // The distribution the panel's one sample stands in for: every frame
    // counted into a bucket, so the rate can be read off the whole run.
    let mut buckets = [0u64; BUCKETS];
    let mut samples = 0u64;
    let mut frame_min = f32::MAX;
    let mut frame_max = 0.0f32;
    let loop_start = rdtsc();
    loop {
        crumb(50);
        // The numbers first: the panel prints what the desktop holds, and the
        // desktop only repaints a panel when a line of it changed. Setting the
        // figures after the paint is how every one of them stayed at zero.
        let now = rdtsc();
        let now_millis = clock.millis();
        let frame_millis = (now.wrapping_sub(last) as f64 / per_millisecond as f64) as f32;
        desktop.stats.frame_ms = frame_millis;
        desktop.stats.interval_ms = now_millis.wrapping_sub(last_millis) as f32;
        frames += 1;
        // The first turn is the distance from setting up to arriving, not a
        // frame period; a 0.01 ms sample at the bottom of the histogram would
        // be that artefact rather than a fast frame.
        if frames > 1 {
            buckets[bucket_of(frame_millis)] += 1;
            samples += 1;
            if frame_millis < frame_min {
                frame_min = frame_millis;
            }
            if frame_millis > frame_max {
                frame_max = frame_millis;
            }
        }
        desktop.stats.frames = frames;
        // The mean over every frame since the loop started, not the last one:
        // the panel has a row for the rate, and this is what it is 1000 over.
        desktop.stats.mean_frame_ms =
            (now.wrapping_sub(loop_start) as f64 / per_millisecond as f64 / frames as f64) as f32;
        desktop.stats.ticks = machine.read(abi::machine::TIMER_LINE);
        desktop.stats.interrupts = machine.read(abi::machine::INTERRUPTS);
        desktop.stats.memory_free = machine.read(abi::machine::MEMORY_FREE);
        desktop.stats.memory_used = machine.read(abi::machine::MEMORY_USED);
        desktop.stats.memory_reserved = machine.read(abi::machine::MEMORY_RESERVED);
        desktop.stats.push(frame_millis);
        last = now;
        last_millis = now_millis;
        // What one turn of the desktop costs: the input it took, the hit tests
        // it ran, the damage it decided and the state it moved. Timed here,
        // around the call, so the number is the whole turn and not a part of it
        // that happened to be easy to reach.
        let update_started = rdtsc();
        desktop.update(
            &mut input,
            &clock,
            &storage,
            &network,
            &display,
            &mut power,
            &mut damage,
        );
        let update_ticks = rdtsc().wrapping_sub(update_started);
        desktop.stats.update_ms =
            (update_ticks as f64 / per_millisecond as f64) as f32;
        if desktop.stats.update_max_ms < desktop.stats.update_ms {
            desktop.stats.update_max_ms = desktop.stats.update_ms;
        }
        // Whether any window is being dragged decides which frames are the ones a
        // drag is paying for; the drag maxima below are kept only for those.
        let dragging = desktop.window_moving(0) || desktop.window_moving(1);
        if dragging && desktop.stats.drag_update_ms < desktop.stats.update_ms {
            desktop.stats.drag_update_ms = desktop.stats.update_ms;
        }
        // The windows, every frame: the compositor's stack and the windows'
        // places follow the desktop's. Without this the model moves and the
        // screen does not - a drag updated the rectangle the panel printed and
        // left the pixels where they were born, which is a claim on screen
        // rather than a window.
        let windows_started = rdtsc();
        scene::window_frame(
            &mut windows,
            &mut desktop,
            &mut compositor,
            &mut slots,
            &mut last_rects,
            &mut damage,
            format,
        );
        desktop.stats.windows_ms =
            (rdtsc().wrapping_sub(windows_started) as f64 / per_millisecond as f64) as f32;
        if dragging && desktop.stats.drag_windows_ms < desktop.stats.windows_ms {
            desktop.stats.drag_windows_ms = desktop.stats.windows_ms;
        }

        // The other program's window: built the first frame one exists, and
        // refreshed when it says a new frame is ready. A client that ran before
        // this frame and one that runs beside it look the same here, which is
        // the point of the surface being shared rather than copied.
        if window_call(44, 0, 0) > 0 {
            // What the kernel says the surface is, before anything is built
            // against it: width and height first, and the frame count after
            // them. A compositor that keeps its own copy of the size draws a
            // window that is not the one the program is painting into.
            let (client_w, client_h) = if foreign_facts != 0
                && window_call(43, 0, foreign_facts as u64) == 0
            {
                // SAFETY: the kernel wrote three words into this buffer:
                // width, height and how many frames the program has presented.
                unsafe {
                    (
                        core::ptr::read_volatile(foreign_facts as *const u32) as usize,
                        core::ptr::read_volatile((foreign_facts + 4) as *const u32) as usize,
                    )
                }
            } else {
                (CLIENT_W, CLIENT_H)
            };
            match foreign.as_ref() {
                None => {
                    if let Some(built) = build_foreign(
                        &arena,
                        &mut compositor,
                        &desktop,
                        &canvas,
                        format,
                        client_w,
                        client_h,
                    ) {
                        damage.add(built.1.inset(-24));
                        foreign = Some(built);
                    }
                }
                Some((surface, rect, at, size_w, size_h)) => {
                    let (rect, at) = (*rect, *at);
                    let (client_w, client_h) = (*size_w, *size_h);
                    if foreign_facts != 0 && window_call(43, 0, foreign_facts as u64) == 0 {
                        // SAFETY: the kernel wrote three words into this
                        // buffer: width, height and how many frames the program
                        // has presented.
                        let count =
                            unsafe { core::ptr::read_volatile((foreign_facts + 8) as *const u32) };
                        if count != foreign_frames {
                            // SAFETY: the surface is mapped read-only into this
                            // space; reading it is what the mapping allows.
                            let client = unsafe {
                                abi::Surface::from_buffer(at as *mut u32, CLIENT_W, CLIENT_H, format)
                            };
                            surface.copy_rect(
                                abi::surface::Rect::new(
                                    PAD as i32,
                                    HEADER as i32,
                                    CLIENT_W as i32,
                                    CLIENT_H as i32,
                                ),
                                &client,
                                abi::surface::Rect::new(0, 0, CLIENT_W as i32, CLIENT_H as i32),
                            );
                            foreign_frames = count;
                            damage.add(rect);
                        }
                    }
                }
            }
        }
        crumb(51);
        let pointer = input.pointer();
        // The buttons, when they change: a pointer that moves but never
        // presses is the difference between a cursor and an input device, and
        // one line at the moment of the press says which of the two this is.
        if pointer.buttons != buttons {
            buttons = pointer.buttons;
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: buttons ")
                .push_u64(buttons as u64)
                .push_str(" at frame ")
                .push_u64(frames)
                .push_str(", pointer ")
                .push_u64(pointer.x as u64)
                .push_str(",")
                .push_u64(pointer.y as u64)
                .push_str("\n");
            debug_write(line.as_str().as_bytes());
        }
        let previous = compositor.cursor();
        let cursor = desktop::compositor::Cursor {
            x: pointer.x,
            y: pointer.y,
            visible: true,
        };
        if previous.x != cursor.x || previous.y != cursor.y {
            damage.add(previous.bounds().inset(-damage_margin::OVERLAY));
            damage.add_overlay(cursor.bounds().inset(-damage_margin::OVERLAY));
        }
        compositor.set_cursor(cursor);
        crumb(52);
        desktop.stats.damaged = damage.count();
        let present_started = rdtsc();
        // The area the regions add up to, in pixels: the panel prints it next
        // to the count, and a count with no area beside it was the one number
        // on that panel still reading zero.
        desktop.stats.damage_area = damage.area();
        // The regions, read before the present: the present consumes them, and
        // a scaled screen has to copy the rectangles the frame just damaged,
        // not all 1,024,000 pixels. A quiet frame rescales nothing and a busy
        // one rescales only what moved.
        let mut regions = [abi::surface::Rect::new(0, 0, 0, 0); 32];
        let mut region_count = 0usize;
        for region in damage.regions(canvas.bounds()) {
            if region_count < regions.len() {
                regions[region_count] = region;
                region_count += 1;
            }
        }
        {
            // The present is the biggest stage of a frame, and most of it is the
            // desktop painting its own panels through these two callbacks. Timing
            // them apart from the compositor's own work is what says whether the
            // panels or the windows are what a drag pays for.
            let layers = desktop.layers();
            let mut paint_ticks = 0u64;
            let mut overlay_ticks = 0u64;
            compositor.present(
                target,
                &mut damage,
                &layers,
                &mut |surface, region| {
                    crumb(61);
                    let started = rdtsc();
                    desktop.paint(surface, region);
                    paint_ticks = paint_ticks.wrapping_add(rdtsc().wrapping_sub(started));
                },
                &mut |surface, region| {
                    crumb(60);
                    let started = rdtsc();
                    desktop.paint_overlay(surface, region);
                    overlay_ticks = overlay_ticks.wrapping_add(rdtsc().wrapping_sub(started));
                },
            );
            {
                let stages = compositor.stages;
                let slot = &mut stage_dists[dragging as usize];
                let centi = |ticks: u64| -> u32 {
                    (ticks as f64 * 100.0 / per_millisecond as f64) as u32
                };
                // A frame the compositor returned from with nothing to do is
                // counted, not sampled: it is a fact about the frame rate and
                // nothing about what composing costs.
                slot.frames += 1;
                slot.damage_sum += desktop.stats.damage_area;
                if stages.pixels == 0 {
                    slot.empty += 1;
                } else {
                slot.stages[STAGE_BACKPLATE].push(centi(stages.backplate));
                slot.stages[STAGE_LAYERS].push(centi(stages.layers));
                slot.stages[STAGE_CONTENT].push(centi(stages.content));
                slot.stages[STAGE_BLIT].push(centi(stages.blit));
                slot.stages[STAGE_SHADOW].push(centi(stages.shadow));
                slot.stages[STAGE_CURSOR].push(centi(stages.cursor));
                slot.stages[STAGE_OVERLAY].push(centi(stages.overlay));
                slot.stages[STAGE_TOTAL].push(centi(stages.total));
                slot.pixels_sum += stages.pixels;
                if slot.pixels_max < stages.pixels {
                    slot.pixels_max = stages.pixels;
                }
                slot.shadow_calls += stages.shadow_calls as u64;
                slot.shadow_clip += stages.shadow_clip;
                slot.shadow_examined += stages.shadow_examined;
                slot.shadow_mask_reads += stages.shadow_mask_reads;
                slot.shadow_blended += stages.shadow_blended;
                slot.blits_sum += stages.blits as u64;
                slot.regions_sum += stages.regions as u64;
                }
            }
            desktop.stats.paint_ms = (paint_ticks as f64 / per_millisecond as f64) as f32;
            desktop.stats.overlay_ms = (overlay_ticks as f64 / per_millisecond as f64) as f32;
            if dragging && desktop.stats.drag_paint_ms < desktop.stats.paint_ms {
                desktop.stats.drag_paint_ms = desktop.stats.paint_ms;
            }
        }
        // What reaches the screen, once, after the frame is finished in the
        // canvas: one rectangle at 1:1, and the scaled regions when the screen
        // is another size. This is the only moment the display's own memory is
        // written, which is what stops it showing a frame half composed.
        desktop.stats.present_ms =
            (rdtsc().wrapping_sub(present_started) as f64 / per_millisecond as f64) as f32;
        if dragging && desktop.stats.drag_present_ms < desktop.stats.present_ms {
            desktop.stats.drag_present_ms = desktop.stats.present_ms;
        }
        let copy_started = rdtsc();
        if one_to_one {
            let mut union = abi::surface::Rect::new(0, 0, 0, 0);
            for region in regions.iter().take(region_count) {
                union = union.union(*region);
            }
            // The first frame is the whole screen, not the damage: the
            // background was composed into the canvas before the loop started,
            // and the damage of the first frame covers only the windows and the
            // cursor. Copying only the damage leaves the rest of the display
            // holding whatever was there before this program ran.
            // The canvas is 1280x800 and the screen may be larger, so the copy
            // is offset by where the composition lands - the same rectangle in
            // both surfaces was only right while the desktop sat at the origin.
            let union = if reported {
                union.intersect(canvas.bounds())
            } else {
                canvas.bounds()
            };
            if !union.is_empty() {
                // The first frame paints the whole screen: the margin around a
                // centred desktop is not the canvas's to fill, and leaving it
                // alone means it holds whatever was in that memory.
                if !reported && (dest.x > 0 || dest.y > 0) {
                    let corner = canvas.read_raw(0, 0);
                    for y in 0..screen.height as i32 {
                        for x in 0..screen.width as i32 {
                            screen.write_raw(x, y, corner);
                        }
                    }
                }
                let to = abi::surface::Rect::new(
                    union.x + dest.x,
                    union.y + dest.y,
                    union.w,
                    union.h,
                );
                screen.copy_rect(to, &canvas, union);
            }
            desktop.stats.copy_ms =
                (rdtsc().wrapping_sub(copy_started) as f64 / per_millisecond as f64) as f32;
            if dragging && desktop.stats.drag_copy_ms < desktop.stats.copy_ms {
                desktop.stats.drag_copy_ms = desktop.stats.copy_ms;
            }
            // The first frame, once it is on the screen: the numbers the boot
            // check asserts are read from the display's own memory, so they are
            // read after the frame has been copied there and not before.
            if !reported {
                reported = true;
                report_frame(
                    screen_width,
                    screen_height,
                    screen_stride,
                    dest,
                    window_count,
                    rim,
                    order[0],
                    arena.used(),
                    false,
                );
            }
        } else {
            for region in regions.iter().take(region_count) {
                scale_rect(&canvas, &screen, dest, *region);
            }
            desktop.stats.copy_ms =
                (rdtsc().wrapping_sub(copy_started) as f64 / per_millisecond as f64) as f32;
            if dragging && desktop.stats.drag_copy_ms < desktop.stats.copy_ms {
                desktop.stats.drag_copy_ms = desktop.stats.copy_ms;
            }
            // The same readback as the 1:1 path, and for the same reason: a
            // screen smaller than the composition was the one place where the
            // program never read the display back, so the claim "what the copy
            // put on the screen is what the canvas holds" was simply not made
            // there and no boot could assert it. The mapping is scale_rect's.
            if !reported {
                reported = true;
                report_frame(
                    screen_width,
                    screen_height,
                    screen_stride,
                    dest,
                    window_count,
                    rim,
                    order[0],
                    arena.used(),
                    true,
                );
            }
        }
        // The atlas and the file, side by side at the two sizes the panels use,
        // drawn after the frame is up so the panel's own repaint cannot cover
        // it: the same string on the same baseline grid, so the difference
        // between a glyph cut at build time and one rasterised from the font is
        // visible rather than argued about.
        crumb(53);
        // A rate, every hundred and twenty-eight frames, from the tick this
        // program started at. The histogram at eighteen hundred frames is four
        // minutes away at the rate this used to run, which is longer than any
        // boot check - so a number that only appears at the end is a number
        // nobody measures.
        if frames % 128 == 0 {
            let elapsed = rdtsc().wrapping_sub(program_start);
            let ms = elapsed / machine.read(abi::machine::TICKS_PER_MILLISECOND).max(1);
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: frame ")
                .push_u64(frames)
                .push_str(" at ")
                .push_u64(ms)
                .push_str(" ms, ")
                .push_fixed2(if ms > 0 {
                    (frames as f32 * 1000.0) / ms as f32
                } else {
                    0.0
                })
                .push_str(" fps\n");
            debug_write(line.as_str().as_bytes());
        }
        // The histogram, once, when there are enough frames behind it to be a
        // rate rather than an anecdote.
        if frames == 1800 {
            print_histogram(
                samples,
                &buckets,
                frame_min,
                frame_max,
                (now.wrapping_sub(loop_start) as f64 / per_millisecond as f64 / samples as f64)
                    as f32,
                (now.wrapping_sub(loop_start) as f64 / per_millisecond as f64) as f32,
            );
        }
        if frames % 128 == 0 {
            let mut line = gfx::fmt::Buf::new();
            line.push_str("program: frames ")
                .push_u64(frames)
                .push_str(", uptime ")
                .push_u64(clock.millis())
                .push_str(" ms, frame ")
                .push_fixed2(frame_millis)
                .push_str(" ms, interrupts ")
                .push_u64(machine.read(abi::machine::INTERRUPTS))
                .push_str(", keys ")
                .push_u64(machine.read(abi::machine::KEY_COUNT))
                .push_str(", pointer ")
                .push_u64(pointer.x as u64)
                .push_str(",")
                .push_u64(pointer.y as u64)
                // Read back out of the desktop, not out of the loop's own
                // locals: the panel prints what the desktop holds, so if these
                // two numbers differ from the pair above, the assignment is
                // not reaching the struct the paint reads.
                .push_str(", window ")
                .push_u64(desktop.window_rect(0).x as u64)
                .push_str(",")
                .push_u64(desktop.window_rect(0).y as u64)
                .push_str(" and ")
                .push_u64(desktop.window_rect(1).x as u64)
                .push_str(",")
                .push_u64(desktop.window_rect(1).y as u64)
                .push_str(", in the desktop ")
                .push_u64(desktop.stats.frames)
                .push_str(" frames, ")
                .push_fixed2(desktop.stats.frame_ms)
                .push_str(" ms, interval ")
                .push_fixed2(desktop.stats.interval_ms)
                .push_str(" ms\n");
            debug_write(line.as_str().as_bytes());
            // The interaction state on a line of its own: the line above is
            // already at the length a serial line can hold, and a number that is
            // cut off is a number nobody can quote.
            let mut state = gfx::fmt::Buf::new();
            state.push_str("desktop: focus ")
                .push_u64(match desktop.focused_window() {
                    Some(index) => index as u64,
                    None => 99,
                })
                .push_str(", keys per window ")
                .push_u64(desktop.window_keys(0) as u64)
                .push_str("/")
                .push_u64(desktop.window_keys(1) as u64)
                .push_str(", shown ")
                .push_u64(if desktop.window_shown(0) { 1 } else { 0 })
                .push_u64(if desktop.window_shown(1) { 1 } else { 0 })
                .push_str(", alive ")
                .push_u64(if desktop.window_alive(0) { 1 } else { 0 })
                .push_u64(if desktop.window_alive(1) { 1 } else { 0 })
                .push_str(", at ")
                .push_u64(desktop.window_rect(0).x as u64)
                .push_str(",")
                .push_u64(desktop.window_rect(0).y as u64)
                .push_str(" and ")
                .push_u64(desktop.window_rect(1).x as u64)
                .push_str(",")
                .push_u64(desktop.window_rect(1).y as u64)
                .push_str(", damaged ")
                .push_u64(desktop.stats.damaged as u64)
                .push_str("\n");
            debug_write(state.as_str().as_bytes());
            let mut stages = gfx::fmt::Buf::new();
            stages
                .push_str("desktop: stages update/windows/present/copy ")
                .push_fixed2(desktop.stats.update_ms)
                .push_str("/")
                .push_fixed2(desktop.stats.windows_ms)
                .push_str("/")
                .push_fixed2(desktop.stats.present_ms)
                .push_str("/")
                .push_fixed2(desktop.stats.copy_ms)
                .push_str(" ms, of which paint ")
                .push_fixed2(desktop.stats.paint_ms)
                .push_str(" overlay ")
                .push_fixed2(desktop.stats.overlay_ms)
                .push_str(" ms, worst update ")
                .push_fixed2(desktop.stats.update_max_ms)
                .push_str(" ms\n");
            debug_write(stages.as_str().as_bytes());
            // Short labels on purpose: a serial line holds about two hundred
            // characters, and the tail of a long line is where the numbers that
            // matter were being cut off.
            let names = ["idle", "drag"];
            let labels = ["b", "l", "c", "bl", "sh", "cu", "ov", "t"];
            for slot in 0..2 {
                let stages = &stage_dists[slot];
                for (which, pct) in [("med", 50u32), ("p95", 95u32)] {
                    let mut line = gfx::fmt::Buf::new();
                    line.push_str("desktop: stage ")
                        .push_str(names[slot])
                        .push_str(" ")
                        .push_str(which)
                        .push_str(" ");
                    for index in 0..STAGE_COUNT {
                        if index > 0 {
                            line.push_str("/");
                        }
                        line.push_str(labels[index]);
                    }
                    line.push_str(" ");
                    for index in 0..STAGE_COUNT {
                        if index > 0 {
                            line.push_str("/");
                        }
                        line.push_fixed2(stages.stages[index].percentile(pct));
                    }
                    line.push_str(" ms\n");
                    debug_write(line.as_str().as_bytes());
                }
                let frames = stages.frames.max(1);
                let mut work = gfx::fmt::Buf::new();
                work.push_str("desktop: stage ")
                    .push_str(names[slot])
                    .push_str(" work frames ")
                    .push_u64(stages.frames.saturating_sub(stages.empty))
                    .push_str("/")
                    .push_u64(stages.frames)
                    .push_str(" px ")
                    .push_u64(stages.pixels_sum / frames)
                    .push_str("/")
                    .push_u64(stages.pixels_max)
                    .push_str(" blits ")
                    .push_u64(stages.blits_sum / frames)
                    .push_str(" regions ")
                    .push_u64(stages.regions_sum / frames)
.push_str(" damaged ")
                    .push_u64((stages.damage_sum / frames as i64).max(0) as u64)
                    .push_str("\n");
                debug_write(work.as_str().as_bytes());
                let mut shadows = gfx::fmt::Buf::new();
                shadows
                    .push_str("desktop: stage ")
                    .push_str(names[slot])
                    .push_str(" shadow calls ")
                    .push_u64(stages.shadow_calls / frames)
                    .push_str(" clip ")
                    .push_u64(stages.shadow_clip / frames)
                    .push_str(" exam ")
                    .push_u64(stages.shadow_examined / frames)
                    .push_str(" mask ")
                    .push_u64(stages.shadow_mask_reads / frames)
                    .push_str(" blend ")
                    .push_u64(stages.shadow_blended / frames)
                    .push_str("\n");
                debug_write(shadows.as_str().as_bytes());
            }
            let mut drag = gfx::fmt::Buf::new();
            drag.push_str("desktop: drag worst update/windows/present/copy ")
                .push_fixed2(desktop.stats.drag_update_ms)
                .push_str("/")
                .push_fixed2(desktop.stats.drag_windows_ms)
                .push_str("/")
                .push_fixed2(desktop.stats.drag_present_ms)
                .push_str("/")
                .push_fixed2(desktop.stats.drag_copy_ms)
                .push_str(" ms, paint ")
                .push_fixed2(desktop.stats.drag_paint_ms)
                .push_str(" ms\n");
            debug_write(drag.as_str().as_bytes());
        }
        // Pace the frame and give the machine back between frames: a desktop
        // that redraws as fast as the processor allows burns a laptop for
        // nothing. Sixteen milliseconds is the interval the kernel's own loop
        // held, and each turn here is a YIELD, so the kernel's threads run
        // while this waits rather than being starved by it.
        while clock.millis().wrapping_sub(now_millis) < 16 {
            // SAFETY: YIELD is number 1, the call a thread with no handles
            // makes to give up its turn; it clobbers rcx and r11.
            unsafe {
                asm!(
                    "syscall",
                    inout("rax") 1u64 => _,
                    out("rcx") _,
                    out("r11") _,
                    out("rdi") _,
                    out("rsi") _,
                    out("rdx") _,
                    out("r8") _,
                    out("r9") _,
                    out("r10") _,
                );
            }
        }
    }
}


/// A window from another program: the kernel's surface, mapped read-only, put in
/// the same glass as the desktop's own. The pixels are the other program's; the
/// rim, corner, hairline, shadow, light and label are this desktop's, because a
/// window that looks different because it came from another process is a window
/// that has not been integrated.
/// What a client's surface was assumed to be before the kernel reported one.
/// The size is the kernel's to choose - it is the platform layer that knows how
/// big the screen is - so these two are only the floor a surface cannot go
/// below, and the numbers here agree with `MIN_WIDTH`/`MIN_HEIGHT` in the
/// kernel's `windows` module.
const CLIENT_W: usize = 320;
const CLIENT_H: usize = 200;
const PAD: usize = 16;
const HEADER: usize = 232;
const FRAME_MARGIN: usize = 22;

fn build_foreign(
    arena: &Bump,
    compositor: &mut desktop::compositor::Compositor,
    desktop: &desktop::Desktop,
    screen: &abi::Surface,
    format: abi::surface::PixelFormat,
    client_w: usize,
    client_h: usize,
) -> Option<(abi::Surface, abi::surface::Rect, usize, usize, usize)> {
    let at = window_call(41, 0, 0);
    if at <= 0 {
        return None;
    }
    let (client_w, client_h) = (client_w.max(1), client_h.max(1));
    let w = client_w + 2 * PAD;
    let h = HEADER + client_h + PAD;
    // Where it goes is the screen's business too: the first version of this
    // placed it at (760, 120), which is inside a 1280x800 screen and hangs off
    // the right of a 1024x768 one - the client's frame was there and the edge
    // of it was not. A margin in from the top right, clamped so a window can
    // never be placed where the screen is not.
    const MARGIN: i32 = 24;
    let x = (screen.width as i32 - w as i32 - MARGIN).max(MARGIN);
    let y = MARGIN;
    let rect = abi::surface::Rect::new(x, y, w as i32, h as i32);
    let canvas_words = arena.words(w * h)?;
    let backdrop_words = arena.words((w / scene::WINDOW_DOWN) * (h / scene::WINDOW_DOWN))?;
    let band_words = arena.words((w + 2 * FRAME_MARGIN) * (h + 2 * FRAME_MARGIN))?;
    let (shadow_width, shadow_height) = glass::glass::shadow_size(w as i32, h as i32);
    let shadow_bytes = arena.bytes(shadow_width * shadow_height, 1)?;
    let alpha_bytes = arena.bytes(shadow_width * shadow_height * 16, 1)?;
    let surface = unsafe { abi::Surface::from_buffer(canvas_words.as_mut_ptr(), w, h, format) };
    let backdrop = unsafe {
        abi::Surface::from_buffer(
            backdrop_words.as_mut_ptr(),
            w / scene::WINDOW_DOWN,
            h / scene::WINDOW_DOWN,
            format,
        )
    };
    // The slot this window will occupy: the desktop's two are 1 and 2, and the
    // backdrop and the bevel band have to be built against the number
    // add_window will hand back.
    let slot = 3;
    compositor.window_backdrop(slot, screen, rect, &backdrop);
    let raw = unsafe {
        abi::Surface::from_buffer(
            band_words.as_mut_ptr(),
            w + 2 * FRAME_MARGIN,
            h + 2 * FRAME_MARGIN,
            format,
        )
    };
    raw.copy_rect(
        abi::surface::Rect::new(
            0,
            0,
            (w + 2 * FRAME_MARGIN) as i32,
            (h + 2 * FRAME_MARGIN) as i32,
        ),
        screen,
        abi::surface::Rect::new(
            rect.x - FRAME_MARGIN as i32,
            rect.y - FRAME_MARGIN as i32,
            (w + 2 * FRAME_MARGIN) as i32,
            (h + 2 * FRAME_MARGIN) as i32,
        ),
    );
    compositor.stamp_below(
        slot,
        &raw,
        (rect.x - FRAME_MARGIN as i32, rect.y - FRAME_MARGIN as i32),
    );
    let band = raw.with_origin(-(FRAME_MARGIN as i32), -(FRAME_MARGIN as i32));
    let label = desktop::WindowLabel {
        title: "Nafidha",
        subtitle: "a window from another program",
        rows: [
            ("size", "half the screen"),
            ("frame", "shared, read only"),
            ("drawn by", "not this desktop"),
            ("glass", "this desktop's"),
        ],
    };
    desktop::paint_window(
        &surface,
        abi::surface::Rect::new(0, 0, w as i32, h as i32),
        scene::WINDOW_RADIUS,
        &backdrop,
        (0, 0),
        1.0,
        0.0,
        desktop.window_lift(0),
        desktop.scene_light(),
        Some((&band, desktop.panel_tint(1))),
        &label,
    );
    // The other program's frame, inside this desktop's frame.
    let client = unsafe { abi::Surface::from_buffer(at as usize as *mut u32, client_w, client_h, format) };
    surface.copy_rect(
        abi::surface::Rect::new(PAD as i32, HEADER as i32, client_w as i32, client_h as i32),
        &client,
        abi::surface::Rect::new(0, 0, client_w as i32, client_h as i32),
    );
    let mut shadow = glass::glass::Shadow::new(shadow_bytes, shadow_width, shadow_height, rect)
        .with_alpha(alpha_bytes);
    shadow.build(&gfx::shape::Shape::RoundedRect {
        rect,
        radius: scene::WINDOW_RADIUS,
    });
    if compositor
        .add_window(rect, surface, (rect.x, rect.y), scene::WINDOW_RADIUS, shadow)
        .is_none()
    {
        debug_write(b"program: DEFECT, no room for the program's window\n");
        return None;
    }
    let mut line = gfx::fmt::Buf::new();
    line.push_str("program: the program's window is in the stack at ")
        .push_u64(rect.x as u64)
        .push_str(", ")
        .push_u64(rect.y as u64)
        .push_str("\n");
    debug_write(line.as_str().as_bytes());
    // The compositor owns the canvas now; the caller gets a view of the same
    // words so it can copy a new frame into it without asking the compositor.
    let view = unsafe { abi::Surface::from_buffer(canvas_words.as_mut_ptr(), w, h, format) };
    let mut line = gfx::fmt::Buf::new();
    line.push_str("program: the program's surface is ")
        .push_u64(client_w as u64)
        .push_str("x")
        .push_u64(client_h as u64)
        .push_str(" - the size the kernel gave it for this screen, not a number this desktop knows\n");
    debug_write(line.as_str().as_bytes());
    Some((view, rect, at as usize, client_w, client_h))
}


#[panic_handler]
fn panicked(_: &core::panic::PanicInfo) -> ! {
    // Which step, not just that: the breadcrumb is the only thing that survives
    // a panic in a program with no debugger.
    let step = unsafe { core::ptr::read_volatile(BREADCRUMB as *const u64) };
    let mut line = gfx::fmt::Buf::new();
    line.push_str("desktop: panicked at crumb ")
        .push_u64(step)
        .push_str("\n");
    debug_write(line.as_str().as_bytes());
    unsafe {
        asm!("syscall", in("rax") 0u64, in("rdi") 1u64, out("rcx") _, out("r11") _);
        asm!("ud2", options(noreturn));
    }
}
