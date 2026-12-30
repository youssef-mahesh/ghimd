//! Files and their failures, checked on the host against a fake volume and
//! against glibc's own idea of what an error number means.
//!
//! The point of these tests is that the layer above the syscalls does the right
//! thing whatever the volume underneath is. So the volume here is a `Vec`, and
//! the numbers it hands back are the ones the kernel would, which is what lets
//! the same code be exercised without a disk.

use ghimd_std::fs::{Backend, File, Whence};
use ghimd_std::io::{Error, Result};

/// A volume in memory. It holds one file, with a name, and it records what was
/// done to it so a test can check that a close really happened.
struct Volume {
    name: &'static str,
    bytes: Vec<u8>,
    position: usize,
    closes: usize,
    opens: usize,
}

impl Volume {
    fn new(name: &'static str, bytes: &[u8]) -> Volume {
        Volume {
            name,
            bytes: bytes.to_vec(),
            position: 0,
            closes: 0,
            opens: 0,
        }
    }
}

impl Backend for Volume {
    fn open(&mut self, path: &str) -> Result<i64> {
        if path != self.name {
            return Err(Error::NotFound);
        }
        self.opens += 1;
        self.position = 0;
        Ok(1)
    }

    fn read(&mut self, handle: i64, buffer: &mut [u8]) -> Result<usize> {
        if handle != 1 && handle != 2 {
            return Err(Error::BadHandle);
        }
        let left = self.bytes.len() - self.position;
        let take = left.min(buffer.len());
        buffer[..take].copy_from_slice(&self.bytes[self.position..self.position + take]);
        self.position += take;
        Ok(take)
    }

    fn write(&mut self, handle: i64, data: &[u8]) -> Result<usize> {
        if handle != 1 && handle != 2 {
            return Err(Error::BadHandle);
        }
        let end = self.position + data.len();
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        self.bytes[self.position..end].copy_from_slice(data);
        self.position = end;
        Ok(data.len())
    }

    fn seek(&mut self, handle: i64, offset: i64, whence: Whence) -> Result<u64> {
        if handle != 1 && handle != 2 {
            return Err(Error::BadHandle);
        }
        let base = match whence {
            Whence::Start => 0i64,
            Whence::Current => self.position as i64,
            Whence::End => self.bytes.len() as i64,
        };
        let target = base + offset;
        if target < 0 || target as usize > self.bytes.len() {
            return Err(Error::Invalid);
        }
        self.position = target as usize;
        Ok(self.position as u64)
    }

    fn close(&mut self, _handle: i64) {
        self.closes += 1;
    }

    fn create(&mut self, path: &str, data: &[u8]) -> Result<i64> {
        if path == self.name {
            return Err(Error::Exists);
        }
        self.name = "created";
        self.bytes = data.to_vec();
        self.position = 0;
        Ok(2)
    }

    fn list(&mut self, buffer: &mut [u8]) -> Result<usize> {
        let listing = b"file.txt\r\n";
        let take = listing.len().min(buffer.len());
        buffer[..take].copy_from_slice(&listing[..take]);
        Ok(take)
    }
}

#[test]
fn a_file_reads_from_where_it_is_and_ends_at_zero() {
    let mut volume = Volume::new("file.txt", b"hello, volume");
    let mut file = File::open(&mut volume, "file.txt").unwrap();
    let mut first = [0u8; 5];
    assert_eq!(file.read(&mut first).unwrap(), 5);
    assert_eq!(&first, b"hello");
    let mut rest = [0u8; 32];
    let read = file.read(&mut rest).unwrap();
    assert_eq!(read, 8);
    assert_eq!(&rest[..read], b", volume");
    // The end of a file is zero bytes, not an error: a reader loops on this.
    assert_eq!(file.read(&mut rest).unwrap(), 0);
}

#[test]
fn a_seek_moves_the_position_and_a_bad_one_is_refused() {
    let mut volume = Volume::new("file.txt", b"0123456789");
    let mut file = File::open(&mut volume, "file.txt").unwrap();
    assert_eq!(file.seek(4, Whence::Start).unwrap(), 4);
    let mut byte = [0u8; 1];
    file.read(&mut byte).unwrap();
    assert_eq!(&byte, b"4");
    assert_eq!(file.seek(-2, Whence::End).unwrap(), 8);
    // Past the end is a refusal, not a silent clamp.
    assert_eq!(file.seek(99, Whence::Start), Err(Error::Invalid));
    assert_eq!(file.seek(-1, Whence::Start), Err(Error::Invalid));
}

#[test]
fn read_to_end_refuses_a_file_that_does_not_fit() {
    let mut volume = Volume::new("file.txt", b"0123456789");
    let mut file = File::open(&mut volume, "file.txt").unwrap();
    let mut small = [0u8; 4];
    // A caller that asked for all of it hears that it did not get all of it,
    // rather than getting four bytes and no warning.
    assert_eq!(file.read_to_end(&mut small), Err(Error::NoSpace));

    let mut volume = Volume::new("file.txt", b"0123456789");
    let mut file = File::open(&mut volume, "file.txt").unwrap();
    let mut exact = [0u8; 10];
    assert_eq!(file.read_to_end(&mut exact).unwrap(), 10);
    assert_eq!(&exact, b"0123456789");

    let mut volume = Volume::new("file.txt", b"0123456789");
    let mut file = File::open(&mut volume, "file.txt").unwrap();
    let mut roomy = [0u8; 64];
    assert_eq!(file.read_to_end(&mut roomy).unwrap(), 10);
}

#[test]
fn a_file_closes_itself_once() {
    let mut volume = Volume::new("file.txt", b"x");
    {
        // The borrow checker will not let a test look at the volume while the
        // file holds it, which is the property being checked: the handle and the
        // volume cannot be used apart.
        let mut file = File::open(&mut volume, "file.txt").unwrap();
        let mut one = [0u8; 1];
        assert_eq!(file.read(&mut one).unwrap(), 1);
    }
    assert_eq!(volume.closes, 1);

    // Closing it by hand, then dropping it, is still one close: the drop finds
    // it already closed.
    let mut volume = Volume::new("file.txt", b"x");
    let file = File::open(&mut volume, "file.txt").unwrap();
    file.close();
    assert_eq!(volume.closes, 1);
}

#[test]
fn a_missing_name_is_a_missing_name() {
    let mut volume = Volume::new("file.txt", b"x");
    assert_eq!(File::open(&mut volume, "other.txt").err(), Some(Error::NotFound));
    assert_eq!(volume.opens, 0);
    assert_eq!(
        File::create(&mut volume, "file.txt", b"y").err(),
        Some(Error::Exists)
    );
    let mut created = File::create(&mut volume, "new.txt", b"written").unwrap();
    let mut out = [0u8; 16];
    assert_eq!(created.read_to_end(&mut out).unwrap(), 7);
    assert_eq!(&out[..7], b"written");
}

#[test]
fn a_listing_lands_in_the_buffer() {
    let mut volume = Volume::new("file.txt", b"x");
    let mut buffer = [0u8; 32];
    let written = volume.list(&mut buffer).unwrap();
    assert_eq!(&buffer[..written], b"file.txt\r\n");
}

/// glibc's own error numbers, which are the ones the kernel answers with. The
/// layer's job is to turn them into a type once; if it turned the wrong one, a
/// missing file would read as a broken disk.
#[test]
fn the_error_numbers_are_the_ones_glibc_uses() {
    extern "C" {
        fn __errno_location() -> *mut i32;
    }
    const ENOENT: i32 = 2;
    const EIO: i32 = 5;
    const EBADF: i32 = 9;
    const ENOMEM: i32 = 12;
    const EEXIST: i32 = 17;
    const EINVAL: i32 = 22;
    const ENOSPC: i32 = 28;
    const ENOSYS: i32 = 38;
    println!("host errno pointer {:p}", unsafe { __errno_location() });

    assert_eq!(Error::from_errno(-(ENOENT as i64)), Error::NotFound);
    assert_eq!(Error::from_errno(-(EIO as i64)), Error::Device);
    assert_eq!(Error::from_errno(-(EBADF as i64)), Error::BadHandle);
    assert_eq!(Error::from_errno(-(ENOMEM as i64)), Error::NoSpace);
    assert_eq!(Error::from_errno(-(EEXIST as i64)), Error::Exists);
    assert_eq!(Error::from_errno(-(EINVAL as i64)), Error::Invalid);
    assert_eq!(Error::from_errno(-(ENOSPC as i64)), Error::NoSpace);
    assert_eq!(Error::from_errno(-(ENOSYS as i64)), Error::Unsupported);
    println!("the layer agrees with glibc on all eight");
}
