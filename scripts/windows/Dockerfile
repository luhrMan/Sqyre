# Sqyre Windows cross-compile image (Linux → x86_64-pc-windows-gnu).
# The OCR stack is pure Rust (ocrs/rten); the MinGW toolchain only provides the
# C toolchain for deps like ring and the static C++ runtime link.
FROM debian:trixie-slim

ARG DEBIAN_FRONTEND=noninteractive
ARG RUST_VERSION=1.100.0

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates curl git \
    build-essential \
    gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 \
    gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix \
    && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH="/usr/local/cargo/bin:${PATH}"
# Components match repo rust-toolchain.toml so cargo does not try to download them at build time.
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y \
        --default-toolchain "${RUST_VERSION}" \
        --profile minimal \
        --target x86_64-pc-windows-gnu \
        --component rustfmt,clippy,rust-src \
    && chmod -R a+rwX /usr/local/rustup /usr/local/cargo \
    && rustc --version && rustup target list --installed \
    && rustup component list --installed

# Host-mounted SCCACHE_DIR reuses rustc outputs across clean target/ trees and CI runners.
ARG SCCACHE_VERSION=0.19.0
RUN set -eux \
 && curl -fsSL "https://github.com/mozilla/sccache/releases/download/v${SCCACHE_VERSION}/sccache-v${SCCACHE_VERSION}-x86_64-unknown-linux-musl.tar.gz" \
    | tar -xz -C /usr/local/bin --strip-components=1 \
      "sccache-v${SCCACHE_VERSION}-x86_64-unknown-linux-musl/sccache" \
 && chmod 755 /usr/local/bin/sccache \
 && sccache --version

# Where `g++ -B` finds rust-lld under the names it looks for.
RUN mkdir -p /usr/local/libexec/mingw-rust-lld \
 && ln -sfn /usr/local/cargo/bin/rust-lld /usr/local/libexec/mingw-rust-lld/ld.lld \
 && ln -sfn /usr/local/cargo/bin/rust-lld /usr/local/libexec/mingw-rust-lld/x86_64-w64-mingw32-ld.lld \
 && ln -sfn /usr/local/cargo/bin/rust-lld /usr/local/libexec/mingw-rust-lld/ld \
 && chmod -R a+rX /usr/local/libexec/mingw-rust-lld

# Stable path to MinGW libstdc++.a so RUSTFLAGS can -L it (static=stdc++ must find the .a).
RUN set -eux \
 && LIBSTDCPP_DIR="$(dirname "$(x86_64-w64-mingw32-g++-posix -print-file-name=libstdc++.a)")" \
 && test -f "${LIBSTDCPP_DIR}/libstdc++.a" \
 && ln -sfn "${LIBSTDCPP_DIR}" /usr/local/mingw-libstdcpp \
 && ls -la /usr/local/mingw-libstdcpp/libstdc++.a /usr/local/mingw-libstdcpp/libgcc*.a 2>/dev/null || true

# g++ links with rust-lld: GNU ld segfaults on Rust ≥1.92 COFF. The arguments after
# rustc's own put the C++, pthread and GCC runtimes inside sqyre.exe, so it needs no
# MinGW DLLs, and then the Windows libraries those runtimes call. `-l:` names the
# static file, where `-l` could find the DLL's import library.
ENV CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-g++-posix \
    CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix \
    CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix \
    AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
    CXXSTDLIB_x86_64_pc_windows_gnu=static=stdc++ \
    RUSTFLAGS="-L/usr/local/mingw-libstdcpp \
-Clink-arg=-B/usr/local/libexec/mingw-rust-lld -Clink-arg=-fuse-ld=lld \
-Clink-arg=-static-libgcc -Clink-arg=-static-libstdc++ \
-Clink-arg=-Wl,-Bstatic -Clink-arg=-l:libstdc++.a -Clink-arg=-l:libpthread.a \
-Clink-arg=-lgcc -Clink-arg=-lgcc_eh -Clink-arg=-Wl,-Bdynamic \
-Clink-arg=-lmingwex -Clink-arg=-lmoldname -Clink-arg=-lmingw32 \
-Clink-arg=-lm -Clink-arg=-lmsvcrt -Clink-arg=-lkernel32 \
-Clink-arg=-luser32 -Clink-arg=-ladvapi32 -Clink-arg=-lshell32"

WORKDIR /workspace
