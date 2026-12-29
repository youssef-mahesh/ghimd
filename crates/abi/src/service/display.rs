//! Display: the screen the compositor draws on.

#[derive(Clone, Copy)]
pub struct DisplayInfo {
    pub width: i32,
    pub height: i32,
    pub bits_per_pixel: u8,
    /// Which firmware handed the framebuffer over.
    pub firmware: &'static str,
    /// The words the panel's Display row prints: the mode, the stride and the
    /// pixel size as this machine reports them.
    pub detail: &'static str,
}

pub trait DisplayService {
    fn info(&self) -> DisplayInfo;
}
