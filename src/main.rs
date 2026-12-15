// SPDX-License-Identifier: GPL-3.0-or-later
//! CLI for the SigmaOS `mknod` port — faithful to GNU coreutils
//! mknod: getopt_long "m:Z" (permuting), --context optional arg,
//! -m via modechange, TYPE first-char dispatch (b/c/u/p),
//! base-0 xstrtoumax major/minor parsing, verbatim argv[0]
//! diagnostics, GNU-exact --help/--version.
#![forbid(unsafe_code)]

use sigmaos_mknod::{
    compute_newmode, create_node, lc_messages_is_en, parse_dev_num, NodeErr, NodeType,
};
use std::env;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::ExitCode;

fn prog() -> Vec<u8> {
    env::args_os()
        .next()
        .map(|s| s.as_bytes().to_vec())
        .unwrap_or_else(|| b"mknod".to_vec())
}

fn stderr_write(b: &[u8]) {
    let _ = std::io::stderr().write_all(b);
}

const HELP: &str = r#"Usage: %s [OPTION]... NAME TYPE [MAJOR MINOR]
Create the special file NAME of the given TYPE.

Mandatory arguments to long options are mandatory for short options too.
  -m, --mode=MODE    set file permission bits to MODE, not a=rw - umask
  -Z                   set the SELinux security context to default type
      --context[=CTX]  like -Z, or if CTX is specified then set the SELinux
                         or SMACK security context to CTX
      --help        display this help and exit
      --version     output version information and exit

Both MAJOR and MINOR must be specified when TYPE is b, c, or u, and they
must be omitted when TYPE is p.  If MAJOR or MINOR begins with 0x or 0X,
it is interpreted as hexadecimal; otherwise, if it begins with 0, as octal;
otherwise, as decimal.  TYPE may be:

  b      create a block (buffered) special file
  c, u   create a character (unbuffered) special file
  p      create a FIFO

NOTE: your shell may have its own version of mknod, which usually supersedes
the version described here.  Please refer to your shell's documentation
for details about the options it supports.

GNU coreutils online help: <https://www.gnu.org/software/coreutils/>
Full documentation <https://www.gnu.org/software/coreutils/mknod>
or available locally via: info '(coreutils) mknod invocation'
"#;

const TRANSLATION_BUGS: &str =
    "Report any translation bugs to <https://translationproject.org/team/>\n";

const VERSION: &str = "mknod (GNU coreutils) 9.4\n\
Copyright (C) 2023 Free Software Foundation, Inc.\n\
License GPLv3+: GNU GPL version 3 or later <https://gnu.org/licenses/gpl.html>.\n\
This is free software: you are free to change and redistribute it.\n\
There is NO WARRANTY, to the extent permitted by law.\n\
\n\
Written by David MacKenzie.\n";

fn usage_success() -> ! {
    let p = prog();
    let mut out = Vec::new();
    let mut rest = HELP.as_bytes();
    if let Some(i) = rest.windows(2).position(|w| w == b"%s") {
        out.extend_from_slice(&rest[..i]);
        out.extend_from_slice(&p);
        rest = &rest[i + 2..];
    }
    out.extend_from_slice(rest);
    if !lc_messages_is_en() {
        let marker = b"\nFull documentation";
        if let Some(i) = out.windows(marker.len()).position(|w| w == marker) {
            let tail: Vec<u8> = out.split_off(i + 1);
            out.extend_from_slice(TRANSLATION_BUGS.as_bytes());
            out.extend_from_slice(&tail);
        } else {
            out.extend_from_slice(TRANSLATION_BUGS.as_bytes());
        }
    }
    let _ = std::io::stdout().write_all(&out);
    std::process::exit(0);
}

fn try_help() -> ! {
    let mut m = b"Try '".to_vec();
    m.extend_from_slice(&prog());
    m.extend_from_slice(b" --help' for more information.\n");
    stderr_write(&m);
    std::process::exit(1);
}

fn usage_error(msg: &[u8]) -> ! {
    let mut m = prog();
    m.extend_from_slice(b": ");
    m.extend_from_slice(msg);
    m.push(b'\n');
    stderr_write(&m);
    try_help();
}

/// is_smack_enabled(3)-equivalent probe used by mknod.c's -Z handling.
fn smack_enabled() -> bool {
    Path::new("/sys/fs/smackfs").exists()
}

/// is_selinux_enabled(3)-equivalent probe.
fn selinux_enabled() -> bool {
    Path::new("/sys/fs/selinux").exists()
}

#[derive(Clone, Copy, PartialEq)]
enum HasArg {
    None,
    Required,
}

struct LongOpt {
    name: &'static [u8],
    code: i32,
    has_arg: HasArg,
}

// Order matches mknod.c longopts[] (SELinux context option first).
const LONGOPTS: &[LongOpt] = &[
    LongOpt {
        name: b"context",
        code: b'Z' as i32,
        has_arg: HasArg::Required, // placeholder — fixed below
    },
    LongOpt {
        name: b"mode",
        code: b'm' as i32,
        has_arg: HasArg::Required,
    },
    LongOpt {
        name: b"help",
        code: -2,
        has_arg: HasArg::None,
    },
    LongOpt {
        name: b"version",
        code: -3,
        has_arg: HasArg::None,
    },
];

struct Parsed {
    mode_spec: Option<Vec<u8>>,
    operands: Vec<Vec<u8>>,
}

fn parse_args(args: &[Vec<u8>]) -> Parsed {
    let mut p = Parsed {
        mode_spec: None,
        operands: Vec::new(),
    };
    let posix = env::var_os("POSIXLY_CORRECT").is_some();
    let mut options = true;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if options && a.as_slice() == b"--" {
            options = false;
        } else if options && a.len() > 2 && a[0] == b'-' && a[1] == b'-' {
            let body = &a[2..];
            let eq = body.iter().position(|&b| b == b'=');
            let (name, inline_arg) = match eq {
                Some(p) => (&body[..p], Some(&body[p + 1..])),
                None => (body, None),
            };
            if name.is_empty() {
                usage_error(b"unrecognized option '--'");
            }
            let mut found: Option<&LongOpt> = LONGOPTS.iter().find(|o| o.name == name);
            if found.is_none() {
                let matches: Vec<&LongOpt> = LONGOPTS
                    .iter()
                    .filter(|o| o.name.len() > name.len() && o.name.starts_with(name))
                    .collect();
                if !matches.is_empty() && matches.iter().all(|m| m.code == matches[0].code) {
                    found = Some(matches[0]);
                } else if matches.len() > 1 {
                    let mut msg = b"option '--".to_vec();
                    msg.extend_from_slice(name);
                    msg.extend_from_slice(b"' is ambiguous; possibilities:");
                    for m in &matches {
                        msg.extend_from_slice(b" '--");
                        msg.extend_from_slice(m.name);
                        msg.push(b'\'');
                    }
                    usage_error(&msg);
                }
            }
            match found {
                None => {
                    let mut msg = b"unrecognized option '--".to_vec();
                    msg.extend_from_slice(name);
                    msg.push(b'\'');
                    usage_error(&msg);
                }
                Some(lo) => match lo.has_arg {
                    HasArg::None => {
                        if inline_arg.is_some() {
                            let mut msg = b"option '--".to_vec();
                            msg.extend_from_slice(lo.name);
                            msg.extend_from_slice(b"' doesn't allow an argument");
                            usage_error(&msg);
                        }
                        apply_long(&mut p, lo.code, None);
                    }
                    HasArg::Required => {
                        // --context has an OPTIONAL arg in GNU; our table
                        // marks it Required only as a sentinel — handle
                        // 'Z' specially: inline arg or none.
                        if lo.code == b'Z' as i32 {
                            apply_z(inline_arg);
                        } else {
                            let arg: Vec<u8> = match inline_arg {
                                Some(v) => v.to_vec(),
                                None => {
                                    i += 1;
                                    if i >= args.len() {
                                        let mut msg = b"option '--".to_vec();
                                        msg.extend_from_slice(lo.name);
                                        msg.extend_from_slice(b"' requires an argument");
                                        usage_error(&msg);
                                    }
                                    args[i].clone()
                                }
                            };
                            apply_long(&mut p, lo.code, Some(&arg));
                        }
                    }
                },
            }
        } else if options && a.len() > 1 && a[0] == b'-' {
            let mut j = 1;
            while j < a.len() {
                let c = a[j];
                match c {
                    b'Z' => {
                        apply_z(None);
                        j += 1;
                    }
                    b'm' => {
                        let arg: Vec<u8> = if j + 1 < a.len() {
                            a[j + 1..].to_vec()
                        } else {
                            i += 1;
                            if i >= args.len() {
                                usage_error(b"option requires an argument -- 'm'");
                            }
                            args[i].clone()
                        };
                        p.mode_spec = Some(arg);
                        j = a.len();
                    }
                    _ => {
                        let mut msg = b"invalid option -- '".to_vec();
                        msg.push(c);
                        msg.push(b'\'');
                        usage_error(&msg);
                    }
                }
            }
        } else {
            p.operands.push(a.clone());
            if posix {
                options = false;
            }
        }
        i += 1;
    }
    p
}

fn apply_long(p: &mut Parsed, code: i32, arg: Option<&[u8]>) {
    match code {
        c if c == b'm' as i32 => p.mode_spec = arg.map(|a| a.to_vec()),
        -2 => usage_success(),
        -3 => {
            let _ = io::stdout().write_all(VERSION.as_bytes());
            std::process::exit(0);
        }
        _ => unreachable!(),
    }
}

/// case 'Z' in mknod.c: context handling gated on kernel LSM support.
fn apply_z(arg: Option<&[u8]>) {
    if smack_enabled() || selinux_enabled() {
        let _ = arg;
    } else if arg.is_some() {
        let mut m = prog();
        m.extend_from_slice(
            b": warning: ignoring --context; it requires an SELinux/SMACK-enabled kernel\n",
        );
        stderr_write(&m);
    }
}

fn quote_locale(b: &[u8]) -> Vec<u8> {
    sigmaos_mknod::quote_locale(b)
}

fn main() -> ExitCode {
    let args: Vec<Vec<u8>> = env::args_os()
        .skip(1)
        .map(|s| s.as_bytes().to_vec())
        .collect();
    let pr = prog();
    let p = parse_args(&args);
    let operands = &p.operands[..];
    let n = operands.len();

    // -m is compiled before the operand-count checks (mknod.c order).
    let newmode = match compute_newmode(p.mode_spec.as_deref(), &pr) {
        Ok(m) => m,
        Err(()) => return ExitCode::from(1),
    };
    let specified_mode = p.mode_spec.is_some();

    // expected_operands: 2 when no operands, or when the second
    // operand's TYPE starts with 'p'; otherwise 4.
    let expected_operands: usize = if n == 0 || (n >= 2 && operands[1].first() == Some(&b'p')) {
        2
    } else {
        4
    };

    if n < expected_operands {
        if n == 0 {
            usage_error(b"missing operand");
        } else {
            let mut m = pr.clone();
            m.extend_from_slice(b": missing operand after ");
            m.extend_from_slice(&quote_locale(&operands[n - 1]));
            m.push(b'\n');
            stderr_write(&m);
            if expected_operands == 4 && n == 2 {
                // GNU prints this hint WITHOUT the prog: prefix.
                stderr_write(b"Special files require major and minor device numbers.\n");
            }
            try_help();
        }
    }

    if n > expected_operands {
        let mut m = pr.clone();
        m.extend_from_slice(b": extra operand ");
        m.extend_from_slice(&quote_locale(&operands[expected_operands]));
        m.push(b'\n');
        stderr_write(&m);
        if expected_operands == 2 && n == 4 {
            stderr_write(b"Fifos do not have major and minor device numbers.\n");
        }
        try_help();
    }

    let name = &operands[0];
    let type_op = &operands[1];

    // TYPE dispatch on first character only.
    let node_type = match type_op.first() {
        Some(b'b') => NodeType::Block,
        Some(b'c') | Some(b'u') => NodeType::Char,
        Some(b'p') => NodeType::Fifo,
        _ => {
            let mut m = pr.clone();
            m.extend_from_slice(b": invalid device type ");
            m.extend_from_slice(&quote_locale(type_op));
            m.push(b'\n');
            stderr_write(&m);
            try_help();
        }
    };

    let dev = if node_type == NodeType::Fifo {
        None
    } else {
        let s_major = &operands[2];
        let s_minor = &operands[3];
        let maj = match parse_dev_num(s_major) {
            Some(v) => v,
            None => {
                let mut m = pr.clone();
                m.extend_from_slice(b": invalid major device number ");
                m.extend_from_slice(&quote_locale(s_major));
                m.push(b'\n');
                stderr_write(&m);
                return ExitCode::from(1);
            }
        };
        let min = match parse_dev_num(s_minor) {
            Some(v) => v,
            None => {
                let mut m = pr.clone();
                m.extend_from_slice(b": invalid minor device number ");
                m.extend_from_slice(&quote_locale(s_minor));
                m.push(b'\n');
                stderr_write(&m);
                return ExitCode::from(1);
            }
        };
        Some((maj, min))
    };

    match create_node(name, newmode, node_type, dev, specified_mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(NodeErr::Create(e)) => {
            // error(EXIT_FAILURE, errno, "%s", quotef(name))
            let mut m = pr.clone();
            m.extend_from_slice(b": ");
            m.extend_from_slice(&sigmaos_mknod::quotef(name));
            m.extend_from_slice(b": ");
            m.extend_from_slice(&sigmaos_mknod::errno_str(e));
            m.push(b'\n');
            stderr_write(&m);
            ExitCode::from(1)
        }
        Err(NodeErr::Chmod(e)) => {
            // error(EXIT_FAILURE, errno, "cannot set permissions of %s")
            let mut m = pr.clone();
            m.extend_from_slice(b": cannot set permissions of ");
            m.extend_from_slice(&sigmaos_mknod::quoteaf(name));
            m.extend_from_slice(b": ");
            m.extend_from_slice(&sigmaos_mknod::errno_str(e));
            m.push(b'\n');
            stderr_write(&m);
            ExitCode::from(1)
        }
    }
}
