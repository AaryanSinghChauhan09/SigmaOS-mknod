use sigmaos_mknod::{mknod, Kind};
use std::fs;

#[test]
fn creates_fifo_via_mknod() {
    let p = std::env::temp_dir().join(format!("sigmknod-{}", std::process::id()));
    let _ = fs::remove_file(&p);
    mknod(p.to_str().unwrap(), Kind::Fifo, 0o644, None).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        assert!(fs::metadata(&p).unwrap().file_type().is_fifo());
    }
    let _ = fs::remove_file(&p);
}

#[test]
fn fails_if_exists() {
    let p = std::env::temp_dir().join(format!("sigmknod2-{}", std::process::id()));
    fs::write(&p, b"x").unwrap();
    assert!(mknod(p.to_str().unwrap(), Kind::Fifo, 0o644, None).is_err());
    let _ = fs::remove_file(&p);
}
