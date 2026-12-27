# Windows packaging / cross-build

Sqyre ships a bare `sqyre.exe` (no MSI). Build it with:

```bash
make windows          # Docker MinGW cross from Linux; native on Windows
```

## Cross image

[`Dockerfile`](./Dockerfile) (based on the former Go fyne-cross Windows image) produces `sqyre-windows-cross:latest` with:

- Debian trixie + MinGW-w64 posix
- Rust `1.100.0` + `x86_64-pc-windows-gnu` (plus `rustfmt`/`clippy` to match `rust-toolchain.toml`)
- `sccache`, which CI uses
- Linker: MinGW g++ driver + `rust-lld` via `-fuse-ld=lld` — Debian GNU ld historically segfaults on Rust ≥1.92 COFF
- Shipped `sqyre.exe` statically links MinGW `libstdc++` / `libgcc` / `winpthread` (no sidecar MinGW DLLs such as `libstdc++-6.dll`); OS DLLs like `msvcrt.dll` / `KERNEL32.dll` remain dynamic. The image's `RUSTFLAGS` add `-l:libstdc++.a` / `-l:libpthread.a` / `-lgcc` after rustc's `-nodefaultlibs` objects, with `CXXSTDLIB_x86_64_pc_windows_gnu=static=stdc++` for C++ deps.

`make windows` builds the image when there is none, or when `Dockerfile` has changed since. CI builds its own and shares it between jobs through GHCR.

### Compile caches

| Path | Role |
|------|------|
| `.cache/cargo/` | Crate registry/git |
| `target/x86_64-pc-windows-gnu/` | Cargo artifacts |

`make windows` builds with `CARGO_INCREMENTAL=1`, best for a warm `target/`; `CARGO_FLAGS` adds cargo arguments. CI compiles through sccache instead, without `make windows`: `build-windows` in [`main.yml`](../../.github/workflows/main.yml) runs cargo in the same image.

Output: `bin/sqyre.exe`.

`make windows` embeds the version and writes it into the file details. Without `RELEASE_VERSION` it is a `-dev` build, which never updates itself ([Versions](../../docs/DEVELOPING.md#versions)).
