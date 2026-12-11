#![forbid(unsafe_code)]
use sigmaos_mknod::{mknod, Kind};
use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

fn usage() -> &'static str {
    "Usage: mknod [OPTION]... NAME TYPE [MAJOR MINOR]\n\nCreate the special file NAME of the given TYPE.\nTYPE may be: p (fifo), c/u (char), b (block).\n\n  -m, --mode=MODE   set file mode (not a+rw - umask)\n      --help        display this help and exit\n      --version     output version information and exit"
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "--version") {
        if args.iter().any(|a| a == "--help") {
            println!("{}", usage());
        } else {
            println!("mknod (SigmaOS) 0.1.0\nLicense GPLv3+: GNU GPL version 3 or later.\nThis is free software: you are free to change and redistribute it.\nThere is NO WARRANTY, to the extent permitted by law.\n\nWritten by David MacKenzie.");
        }
        return ExitCode::SUCCESS;
    }
    // positional: NAME TYPE [MAJOR MINOR], options -m MODE
    let mut pos: Vec<String> = Vec::new();
    let mut mode = 0o666u32;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "-m" | "--mode" => {
                i += 1;
                if i < args.len() {
                    mode = u32::from_str_radix(args[i].trim_start_matches('0'), 8).unwrap_or(0o666);
                }
            }
            s if s.starts_with("--mode=") => {
                mode = u32::from_str_radix(s[7..].trim_start_matches('0'), 8).unwrap_or(0o666);
            }
            s if s.starts_with("-m") && s.len() > 2 => {
                mode = u32::from_str_radix(s[2..].trim_start_matches('0'), 8).unwrap_or(0o666);
            }
            s if s.starts_with('-') && s.len() > 1 => {
                eprintln!("mknod: invalid option -- '{}'", &s[1..2]);
                eprintln!("Try 'mknod --help' for more information.");
                return ExitCode::from(1);
            }
            _ => pos.push(a.clone()),
        }
        i += 1;
    }
    if pos.len() < 2 {
        eprintln!("mknod: missing operand");
        eprintln!("Try 'mknod --help' for more information.");
        return ExitCode::from(1);
    }
    let name = &pos[0];
    let ty = pos[1].as_str();
    let kind = match ty {
        "p" => Kind::Fifo,
        "c" | "u" => Kind::Char,
        "b" => Kind::Block,
        _ => {
            eprintln!("mknod: invalid type '{ty}'");
            eprintln!("Try 'mknod --help' for more information.");
            return ExitCode::from(1);
        }
    };
    let durdev = if pos.len() >= 4 {
        match (pos[2].parse::<u32>(), pos[3].parse::<u32>()) {
            (Ok(ma), Ok(mi)) => Some((ma, mi)),
            _ => {
                eprintln!("mknod: invalid major/minor device numbers");
                return ExitCode::from(1);
            }
        }
    } else {
        None
    };
    if kind != Kind::Fifo && durdev.is_none() {
        eprintln!("mknod: missing major/minor device numbers");
        return ExitCode::from(1);
    }
    match mknod(name, kind, mode, durdev) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(
                io::stderr(),
                "mknod: cannot create special file '{name}': {e}"
            );
            ExitCode::from(1)
        }
    }
}
