//! Files, as Rust types.
//!
//! A `File` is a handle that closes itself, `read` fills a slice and returns how
//! many bytes arrived, and a failure is an `Error` rather than a negative number
//! left in a register. The syscalls are underneath, behind the `Backend` trait,
//! which is what lets the same code run against the kernel in a program and
//! against a fake volume in a host test.

use crate::io::{Error, Result};

/// Where a seek starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Whence {
    Start,
    Current,
    End,
}

/// The calls a filesystem has to answer. The system's implementation is the
/// kernel's own file interface; a test's implementation is whatever the test
/// needs it to be.
pub trait Backend {
    /// Opens a name for reading and returns its handle.
    fn open(&mut self, path: &str) -> Result<i64>;
    /// Reads into the slice, at the handle's position. Zero means the end.
    fn read(&mut self, handle: i64, buffer: &mut [u8]) -> Result<usize>;
    /// Writes at the handle's position.
    fn write(&mut self, handle: i64, data: &[u8]) -> Result<usize>;
    /// Moves the handle's position, and answers where it now is.
    fn seek(&mut self, handle: i64, offset: i64, whence: Whence) -> Result<u64>;
    /// Gives the handle back.
    fn close(&mut self, handle: i64);
    /// Creates a file with these bytes in it, and returns a handle to it.
    fn create(&mut self, path: &str, data: &[u8]) -> Result<i64>;
    /// Writes the volume's listing into the buffer, as lines.
    fn list(&mut self, buffer: &mut [u8]) -> Result<usize>;
}

/// An open file. Dropping it closes it, which is the one thing a C program has
/// to remember and a Rust program should not.
pub struct File<'a, B: Backend> {
    backend: &'a mut B,
    handle: i64,
    closed: bool,
}

impl<'a, B: Backend> File<'a, B> {
    /// Opens a name on this backend.
    pub fn open(backend: &'a mut B, path: &str) -> Result<File<'a, B>> {
        let handle = backend.open(path)?;
        Ok(File {
            backend,
            handle,
            closed: false,
        })
    }

    /// Creates a file with these bytes in it, and opens it.
    pub fn create(backend: &'a mut B, path: &str, data: &[u8]) -> Result<File<'a, B>> {
        let handle = backend.create(path, data)?;
        Ok(File {
            backend,
            handle,
            closed: false,
        })
    }

    /// Reads into the slice. Zero means the end of the file, which is what a
    /// reader loops on.
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        self.backend.read(self.handle, buffer)
    }

    /// Writes from the slice.
    pub fn write(&mut self, data: &[u8]) -> Result<usize> {
        self.backend.write(self.handle, data)
    }

    /// Moves the position and answers where it now is.
    pub fn seek(&mut self, offset: i64, whence: Whence) -> Result<u64> {
        self.backend.seek(self.handle, offset, whence)
    }

    /// Reads the whole file into `out`, returning how many bytes it holds. A
    /// file larger than the buffer is refused rather than cut short: a caller
    /// that asked for all of it should hear that it did not get all of it.
    pub fn read_to_end(&mut self, out: &mut [u8]) -> Result<usize> {
        let mut total = 0usize;
        loop {
            if total == out.len() {
                // The buffer is full: is there more?
                let mut probe = [0u8; 1];
                if self.read(&mut probe)? != 0 {
                    return Err(Error::NoSpace);
                }
                return Ok(total);
            }
            let read = self.read(&mut out[total..])?;
            if read == 0 {
                return Ok(total);
            }
            total += read;
        }
    }

    /// Closes the file. Dropping it does this too; calling it is how a caller
    /// that wants to know it happened says so.
    pub fn close(mut self) {
        if !self.closed {
            self.backend.close(self.handle);
            self.closed = true;
        }
    }
}

impl<'a, B: Backend> Drop for File<'a, B> {
    fn drop(&mut self) {
        if !self.closed {
            self.backend.close(self.handle);
        }
    }
}
