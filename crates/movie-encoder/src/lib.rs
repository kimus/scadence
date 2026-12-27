//! In-process H.264/MP4 output. The public interface uses ordinary Rust values.

#![deny(unsafe_code)]

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos;

#[cfg(target_os = "macos")]
pub use macos::Encoder;

#[cfg(not(target_os = "macos"))]
pub struct Encoder(std::convert::Infallible);

#[cfg(not(target_os = "macos"))]
impl Encoder {
    pub fn new(_: &std::path::Path, _: u32, _: u32, _: u32) -> Result<Self, String> {
        Err("Native movie export is currently available only on macOS".into())
    }

    pub fn write_rgba(&mut self, _: &[u8]) -> Result<(), String> {
        match self.0 {}
    }

    pub fn finish(self) -> Result<(), String> {
        match self.0 {}
    }
}
