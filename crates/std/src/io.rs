//! What can go wrong, as one type.
//!
//! The kernel answers a failed call with a negative number, because that is what
//! a syscall can return. A program should not have to remember which numbers
//! mean what, so the boundary converts them once, here, and everything above
//! this point speaks in these.

/// Why an operation did not happen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The name is not on the volume.
    NotFound,
    /// The handle is not one this program holds.
    BadHandle,
    /// The request does not make sense: a name that cannot be a short name, a
    /// seek outside the file, a length that is not one call.
    Invalid,
    /// The volume has no room for what was asked.
    NoSpace,
    /// The name is already taken.
    Exists,
    /// The disk refused a sector.
    Device,
    /// The kernel has no such call, or this program is not allowed to make it.
    Unsupported,
}

impl Error {
    /// The errno a call returned, as this type.
    pub fn from_errno(value: i64) -> Error {
        match value {
            -2 => Error::NotFound,
            -5 => Error::Device,
            -9 => Error::BadHandle,
            -12 => Error::NoSpace,
            -17 => Error::Exists,
            -22 => Error::Invalid,
            -28 => Error::NoSpace,
            -38 => Error::Unsupported,
            _ => Error::Device,
        }
    }
}

/// The result of an operation.
pub type Result<T> = core::result::Result<T, Error>;
