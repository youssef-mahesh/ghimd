//! Network: the address this machine holds, said as one line for the panel.

pub trait NetworkService {
    /// What the panel's Network row prints: the address and the gateway, or
    /// that there is no lease.
    fn label(&self) -> &'static str;
}
