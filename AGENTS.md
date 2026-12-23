# AGENTS.md — SigmaOS-mknod

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; feature branches only for work needing tests.
- Tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.
- Fidelity target: byte-identical observable behaviour vs the reference
  tool where applicable.

## Component notes

- mknod(1)-compatible special-file creation
- Faithful port of GNU coreutils mknod.c: getopt_long "m:Z" emulation,
  --context optional arg with SELinux/SMACK probing, -m via the shared
  modechange engine (mode_compile/mode_adjust) + post-create lchmod,
  TYPE first-char dispatch (b/c/u/p), base-0 xstrtoumax major/minor
  parsing (0x=hex, 0=octal, else decimal), GNU-exact operand-count
  diagnostics ("Special files require..." / "Fifos do not have...").
- Differential contract: stdout/stderr/exit + resulting node
  type/mode byte-identical to GNU mknod 9.4.

## Repository Skill

- Read `.agents/skills/sigmaos-mknod-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
