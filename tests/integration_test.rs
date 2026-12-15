use sigmaos_mknod::{
    compute_newmode, create_node, mode_adjust, mode_compile, parse_dev_num, NodeErr, NodeType,
};
use std::fs;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::process::Command;

fn tmp(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("sigmknod-{}-{}", std::process::id(), name));
    let _ = fs::remove_file(&p);
    p
}

#[test]
fn creates_fifo_with_default_mode() {
    let p = tmp("fifo");
    create_node(
        p.as_os_str().as_encoded_bytes(),
        0o666,
        NodeType::Fifo,
        None,
        false,
    )
    .unwrap();
    let md = fs::metadata(&p).unwrap();
    assert!(md.file_type().is_fifo());
    // mode = 0666 & ~umask
    let u = rustix::process::umask(rustix::fs::Mode::empty()).as_raw_mode();
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(u));
    assert_eq!(md.permissions().mode() & 0o7777, 0o666 & !u);
    let _ = fs::remove_file(&p);
}

#[test]
fn specified_mode_is_lchmod_applied() {
    let p = tmp("mode");
    let newmode = compute_newmode(Some(b"600"), b"mknod").unwrap();
    create_node(
        p.as_os_str().as_encoded_bytes(),
        newmode,
        NodeType::Fifo,
        None,
        true,
    )
    .unwrap();
    let md = fs::metadata(&p).unwrap();
    assert!(md.file_type().is_fifo());
    assert_eq!(md.permissions().mode() & 0o7777, 0o600);
    let _ = fs::remove_file(&p);
}

#[test]
fn create_fails_when_path_exists() {
    let p = tmp("exists");
    fs::write(&p, b"x").unwrap();
    let r = create_node(
        p.as_os_str().as_encoded_bytes(),
        0o666,
        NodeType::Fifo,
        None,
        false,
    );
    assert!(matches!(r, Err(NodeErr::Create(_))));
    let _ = fs::remove_file(&p);
}

#[test]
fn parse_dev_num_base0_semantics() {
    assert_eq!(parse_dev_num(b"42"), Some(42));
    assert_eq!(parse_dev_num(b"052"), Some(42));
    assert_eq!(parse_dev_num(b"0x2A"), Some(42));
    assert_eq!(parse_dev_num(b"0X2a"), Some(42));
    assert_eq!(parse_dev_num(b"08"), None);
    assert_eq!(parse_dev_num(b"5x"), None);
    assert_eq!(parse_dev_num(b""), None);
    assert_eq!(parse_dev_num(b"+5"), Some(5));
    assert_eq!(parse_dev_num(b"4294967296"), None); // > u32::MAX
}

#[test]
fn mode_compile_rejects_special_bits() {
    // 4777 includes setuid — rejected by compute_newmode.
    assert!(compute_newmode(Some(b"4777"), b"mknod").is_err());
    assert!(compute_newmode(Some(b"1777"), b"mknod").is_err());
    assert!(compute_newmode(Some(b"bad"), b"mknod").is_err());
    assert!(compute_newmode(None, b"mknod").unwrap() == 0o666);
}

#[test]
fn mode_adjust_matches_gnu_engine() {
    // Spot-check the shared modechange engine.
    let c = mode_compile(b"u=rw,g=r,o=").unwrap();
    let (m, _) = mode_adjust(0o666, false, 0o022, &c);
    assert_eq!(m & 0o777, 0o640);
}

// Binary-level differential matrix vs GNU mknod (argv[0] normalized
// by invoking both through PATH so argv[0] is literally "mknod").
#[test]
fn binary_differential_matrix() {
    let gn = std::env::temp_dir().join("sigmk-gn");
    let so = std::env::temp_dir().join("sigmk-so");
    let _ = fs::remove_dir_all(&gn);
    let _ = fs::remove_dir_all(&so);
    fs::create_dir_all(&gn).unwrap();
    fs::create_dir_all(&so).unwrap();
    #[cfg(unix)]
    {
        // Prefer the pinned GNU coreutils 9.4 provider installed by CI;
        // fall back to the host binary for local runs.
        let gnu = ["/opt/gnu94/usr/bin/mknod", "/usr/bin/mknod"]
            .iter()
            .find(|p| std::path::Path::new(p).exists())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "mknod".to_string());
        std::os::unix::fs::symlink(gnu, gn.join("mknod")).unwrap();
        let exe = env!("CARGO_BIN_EXE_mknod");
        std::os::unix::fs::symlink(exe, so.join("mknod")).unwrap();
    }
    #[cfg(not(unix))]
    return;

    let cases: Vec<Vec<&str>> = vec![
        vec!["f", "p"],
        vec!["f", "p", "-m", "600"],
        vec!["f", "p", "--mode=640"],
        vec!["f", "p", "-m", "g=u"],
        vec!["f", "p", "1", "2"],
        vec!["f", "p", "extra"],
        vec!["f", "c", "1"],
        vec!["f", "c", "1", "2", "3"],
        vec!["f", "bogus"],
        vec!["f", "bogus", "1", "2"],
        vec!["f", "c", "0x10", "020"],
        vec!["f", "c", "08", "9"],
        vec!["f", "c", "99999999999", "1"],
        vec!["--help"],
        vec!["--version"],
        vec!["--mode=600", "f", "p"],
        vec!["--bogus", "f", "p"],
        vec!["--", "f", "p"],
        vec!["-Zm600", "f", "p"],
    ];
    for args in cases {
        let g = Command::new("mknod")
            .args(&args)
            .current_dir(&gn)
            .env("PATH", format!("{}:/usr/bin", gn.display()))
            .output()
            .unwrap();
        let s = Command::new("mknod")
            .args(&args)
            .current_dir(&so)
            .env("PATH", format!("{}:/usr/bin", so.display()))
            .output()
            .unwrap();
        assert_eq!(g.status.code(), s.status.code(), "rc {:?}", args);
        let norm = |b: &[u8]| -> Vec<u8> {
            let mut v = b.to_vec();
            for pat in [
                b"/tmp/sigmk-gn/mknod".as_slice(),
                b"/tmp/sigmk-so/mknod".as_slice(),
            ] {
                if let Some(i) = v.windows(pat.len()).position(|w| w == pat) {
                    v.splice(i..i + pat.len(), b"mknod".iter().copied());
                }
            }
            v
        };
        assert_eq!(norm(&g.stdout), norm(&s.stdout), "stdout {:?}", args);
        assert_eq!(norm(&g.stderr), norm(&s.stderr), "stderr {:?}", args);
    }
    let _ = fs::remove_dir_all(&gn);
    let _ = fs::remove_dir_all(&so);
}
