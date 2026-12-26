# Licence texts that a crate doesn't bring

[`licences.py`](../scripts/licences.py) puts them into `LICENSES.txt` ([ADR-0023](../../docs/decisions/0023-ready-made-programs.md)). A file is named after the repository in the crate's `Cargo.toml`, `<owner>-<name>.txt`, and is a copy of the text there, never one written here: the general MIT text names no author.

| File | For | Copied from |
|---|---|---|
| `Nugine-simd.txt` | `uuid-simd`, `vsimd` 0.8.0 | [`LICENSE`](https://github.com/Nugine/simd/blob/d74c030d9dc4f3cae02146d1f497ff62726ef09a/LICENSE) at the commit of the crates |
| `Stranger6667-jsonschema.txt` | `jsonschema-graph`, `-regex`, `-value` 0.65.0 | [`LICENSE`](https://github.com/Stranger6667/jsonschema/blob/37f9b146aef84fc790b8482a0d24fbeadfe12933/LICENSE) at the commit of the crates |
| `rust-lang-rust.txt` | the Rust standard library | `LICENSE-MIT` in the [`rust-src` archive of 1.100.1](https://static.rust-lang.org/dist/rust-src-1.100.1.tar.xz); rustup leaves it out |
| `musl.txt` | the programs for Linux | [`COPYRIGHT` of 1.2.6](https://git.musl-libc.org/cgit/musl/tree/COPYRIGHT?h=v1.2.6). Rust links its own 1.2.5: the same people, one of them by an earlier name |
