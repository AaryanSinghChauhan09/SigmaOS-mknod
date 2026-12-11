//! mknod — create special files (fifo, char/block devices).
#![forbid(unsafe_code)]

use rustix::fs::{mknodat, FileType, Mode, CWD};
use std::ffi::CString;
use std::io;

/// Node kinds supported by mknod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fifo,
    Char,
    Block,
}

fn dev(durdev: Option<(u32, u32)>) -> rustix::fs::Dev {
    match durdev {
        Some((major, minor)) => rustix::fs::makedev(major, minor),
        None => rustix::fs::makedev(0, 0),
    }
}

/// Create node `path` of `kind` with `mode`; devices need `durdev=(major,minor)`.
pub fn mknod(path: &str, kind: Kind, mode: u32, durdev: Option<(u32, u32)>) -> io::Result<()> {
    let c = CString::new(path).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let ft = match kind {
        Kind::Fifo => FileType::Fifo,
        Kind::Char => FileType::CharacterDevice,
        Kind::Block => FileType::BlockDevice,
    };
    let m = Mode::from_raw_mode(mode);
    mknodat(CWD, &c, ft, m, dev(durdev)).map_err(io::Error::from)
}
