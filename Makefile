# Sqyre build helpers. Default output: ./bin
# Binary is Rust (sqyre-next-app). Linux AppImage packaging uses the same stack.
# Windows: Docker MinGW cross from Linux (scripts/windows/), or native on Windows.
.PHONY: all sqyre probe next overlay-hold-check release release-bundle release-bundle-dhat dev windows test doctest smoke bench \
	coverage coverage-floors check check-fmt check-no-test-support diff-quality agent-review fmt clippy deny machete \
	clean-sweep release-gate run ocr-models appimage flatpak install-desktop docs-media android android-check android-emulator android-emulator-headless android-emulator-stop help

ROOT := $(abspath .)
BIN := $(abspath bin)

CARGO ?= cargo
CARGO_FLAGS ?=
# Honor CARGO_TARGET_DIR when set (CI / local); otherwise ./target.
# A sandbox-injected tmpfs target under /tmp/cursor-sandbox-cache is not usable
# here; drop it so cargo uses the home volume.
ifneq (,$(findstring cursor-sandbox-cache,$(CARGO_TARGET_DIR)))
  unexport CARGO_TARGET_DIR
  override CARGO_TARGET_DIR :=
endif
TARGET_DIR := $(if $(CARGO_TARGET_DIR),$(CARGO_TARGET_DIR),$(ROOT)/target)
# cargo-sweep --maxsize unit default is MB; prefer an explicit unit (e.g. 20GB).
SWEEP_MAXSIZE ?= 20GB

# Host OS for native binary targets (Windows_NT / Linux / MinGW / MSYS).
ifeq ($(OS),Windows_NT)
  HOST_OS := windows
  BIN_EXT := .exe
else
  UNAME_S := $(shell uname -s 2>/dev/null)
  ifeq ($(UNAME_S),Linux)
    HOST_OS := linux
    BIN_EXT :=
  else ifneq (,$(findstring MINGW,$(UNAME_S)))
    HOST_OS := windows
    BIN_EXT := .exe
  else ifneq (,$(findstring MSYS,$(UNAME_S)))
    HOST_OS := windows
    BIN_EXT := .exe
  else ifneq (,$(findstring CYGWIN,$(UNAME_S)))
    HOST_OS := windows
    BIN_EXT := .exe
  else
    HOST_OS := unknown
    BIN_EXT :=
  endif
endif

# Prefer env/devcontainer cargo; fall back to workspace-local, then ~/.cargo.
# Docker/CI use .cache/cargo (or inherit CARGO_HOME when Make exports .cargo-home).
ifeq ($(origin CARGO_HOME),undefined)
  ifneq ($(wildcard $(ROOT)/.cargo-home/bin/cargo),)
    export CARGO_HOME := $(ROOT)/.cargo-home
  else ifneq ($(wildcard $(HOME)/.cargo/bin/cargo),)
    export CARGO_HOME := $(HOME)/.cargo
  endif
endif
ifeq ($(origin RUSTUP_HOME),undefined)
  ifneq ($(wildcard $(ROOT)/.rustup-home),)
    export RUSTUP_HOME := $(ROOT)/.rustup-home
  else ifneq ($(wildcard $(HOME)/.rustup),)
    export RUSTUP_HOME := $(HOME)/.rustup
  endif
endif
ifneq ($(wildcard $(CARGO_HOME)/bin/cargo),)
  export PATH := $(CARGO_HOME)/bin:$(PATH)
  CARGO := $(CARGO_HOME)/bin/cargo
endif

# 16 jobs on hosts with ≥16 CPUs, else 4 (keeps release/LTO peak RAM sane). Env/CLI override wins.
ifeq ($(origin CARGO_BUILD_JOBS),undefined)
  HOST_CPUS := $(shell nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo $(NUMBER_OF_PROCESSORS))
  export CARGO_BUILD_JOBS := $(shell [ "$(HOST_CPUS)" -ge 16 ] 2>/dev/null && echo 16 || echo 4)
endif

# OCR models are embedded into the binary via include_bytes! — a compile-time
# input. Any target that compiles sqyre-vision needs them; the file prereq
# skips the download script entirely when both models are already present.
# Separate file targets (not a `&:` grouped rule — unsupported before GNU make
# 4.3, including GNU make 3.81). The script downloads both and locks on a mkdir,
# so concurrent `make -j` runs of the two rules serialize safely.
OCR_MODELS := $(ROOT)/assets/ocr-models/text-detection.onnx $(ROOT)/assets/ocr-models/text-recognition.onnx

$(OCR_MODELS):
	./scripts/download-ocr-models.sh

all: sqyre

help:
	@echo "Targets:"
	@echo "  all / sqyre  - cargo build (debug) -> $(BIN)/sqyre-next$(BIN_EXT)  [default]"
	@echo "  probe        - cargo build (debug) -> $(BIN)/sqyre-probe$(BIN_EXT)"
	@echo "  next         - cargo build sqyre-next -> $(BIN)/sqyre-next$(BIN_EXT)"
	@echo "  overlay-hold-check - live Wayland hold regression (ignored test; needs DISPLAY)"
	@echo "  release      - fmt + check, then cargo build --release (thin LTO) -> $(BIN)/sqyre-next$(BIN_EXT)"
	@echo "  release-bundle - Linux: dist profile + OCR embedded -> $(BIN)/sqyre-bundle/ (shipping)"
	@echo "  dev          - Linux: fast release-bundle prototype -> $(BIN)/sqyre-dev/ (no LTO / no check gate)"
	@echo "  release-bundle-dhat - same + dhat-heap profiler -> $(BIN)/sqyre-bundle-dhat/ (local leak hunts)"
	@echo "  windows      - fmt + check, then Windows release -> $(BIN)/sqyre.exe"
	@echo "                 (Docker MinGW cross on Linux; native on Windows)"
	@echo "  test         - cargo nextest (fallback: cargo test) + doctest"
	@echo "  doctest      - cargo test --doc (nextest skips doctests)"
	@echo "  smoke        - debug build then ./bin/sqyre-next --version"
	@echo "  bench        - criterion benches (match, vision, serialize; not run in CI)"
	@echo "  android-check - cargo ndk check sqyre-next-app for arm64-v8a (devcontainer)"
	@echo "  check-fmt    - cargo fmt --check"
	@echo "  fmt          - cargo fmt --all (write)"
	@echo "  clippy       - cargo clippy --workspace --all-targets (-D warnings; + portal-capture on Linux)"
	@echo "  deny         - cargo deny check (licenses / advisories / bans / sources)"
	@echo "  machete      - cargo machete (unused path/crate deps)"
	@echo "  diff-quality - diff-scoped architecture and gate checks"
	@echo "  agent-review - local read-only review of commits since main (fails on Block)"
	@echo "  check        - diff-quality + check-fmt + clippy + deny + machete + test-support"
	@echo "  release-gate - fmt then check (used by release/packaging targets)"
	@echo "  coverage     - llvm-cov nextest → HTML + lcov + summary.json (install: cargo-llvm-cov)"
	@echo "  coverage-floors - line-coverage gates for pure crates (see scripts/coverage-floors.json)"
	@echo "  clean-sweep  - cargo-sweep target dirs down to SWEEP_MAXSIZE ($(SWEEP_MAXSIZE))"
	@echo "  run          - cargo run -p sqyre-next-app --bin sqyre-next"
	@echo "  ocr-models   - scripts/download-ocr-models.sh"
	@echo "  docs-media   - regenerate docs/images screenshots"
	@echo "  appimage     - fmt + check, then AppImage -> $(BIN)/ (Docker fallback if tools missing)"
	@echo "  flatpak      - fmt + check, then Flatpak bundle -> $(BIN)/com.sqyre.app.flatpak"
	@echo "                 (RELEASE_VERSION=…; SQYRE_APPIMAGE_FORCE_NATIVE=1)"
	@echo "  install-desktop - install .desktop + icon for GNOME/Wayland (Linux dev builds)"
	@echo "  android      - fmt + check, then sideload APK -> $(BIN)/sqyre-next-debug.apk"
	@echo "                 (arm64-v8a + x86_64; ANDROID_ABIS=…; ANDROID_PROFILE=release;"
	@echo "                 ANDROID_FLAVOR=next builds the com.sqyre.next APK; see docs/ANDROID.md)"
	@echo "  android-emulator - boot an x86_64 emulator (KVM), install + launch the APK, open scrcpy"
	@echo "                 (Docker fallback without the SDK)"
	@echo "  android-emulator-headless - same without a window (scripts/android/emulator.sh screenshot|adb)"
	@echo "  android-emulator-stop - shut the emulator down"

$(BIN):
	mkdir -p $(BIN)

# New crates carry no features but test-support/sandbox. Portal capture
# is enabled on the kept crates selected alongside the app.
ifeq ($(HOST_OS),linux)
  SQYRE_NEXT_PACKAGES := -p sqyre-next-app -p sqyre-capture -p sqyre-probe -p sqyre-hotkeys
  SQYRE_APP_FEATURES := --features portal-capture,portal-shortcuts
else
  SQYRE_NEXT_PACKAGES := -p sqyre-next-app
  SQYRE_APP_FEATURES :=
endif

sqyre probe release dev release-bundle release-bundle-dhat test doctest coverage bench run \
	windows appimage flatpak clippy: $(OCR_MODELS)

sqyre: $(BIN)
	$(CARGO) build $(SQYRE_NEXT_PACKAGES) --bin sqyre-next $(SQYRE_APP_FEATURES) $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/debug/sqyre-next$(BIN_EXT) $(BIN)/sqyre-next$(BIN_EXT)

probe: $(BIN)
	$(CARGO) build -p sqyre-probe --features portal-capture $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/debug/sqyre-probe$(BIN_EXT) $(BIN)/sqyre-probe$(BIN_EXT)

next: $(BIN)
	$(CARGO) build -p sqyre-next-app --bin sqyre-next $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/debug/sqyre-next$(BIN_EXT) $(BIN)/sqyre-next$(BIN_EXT)

# Live Mutter/XWayland regression: held Button1 must survive the overlay stall-raise
# window while click-through is armed. Not run in CI (needs a graphical session).
overlay-hold-check:
	$(CARGO) test -p sqyre-next-overlay --lib live_click_through_hold -- --ignored --nocapture $(CARGO_FLAGS)

# Sequential fmt → check so release/packaging stays gated under make -j.
# SQYRE_SKIP_GATE=1 skips it: CI release builds set it because the check job
# already gated the exact same commit on push.
release-gate:
ifeq ($(SQYRE_SKIP_GATE),)
	$(MAKE) fmt
	$(MAKE) check
else
	@echo "release-gate: skipped (SQYRE_SKIP_GATE set)"
endif

release: release-gate $(BIN)
	$(CARGO) build $(SQYRE_NEXT_PACKAGES) --bin sqyre-next --release $(SQYRE_APP_FEATURES) $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/release/sqyre-next$(BIN_EXT) $(BIN)/sqyre-next$(BIN_EXT)

# Portable Linux directory with bundled .so deps (needs patchelf).
# Skips release-gate (clippy/deny): local packaging only; run `make check` before shipping.
release-bundle: $(BIN)
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make release-bundle requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	$(CARGO) build $(SQYRE_NEXT_PACKAGES) --bin sqyre-next --profile dist $(SQYRE_APP_FEATURES) $(CARGO_FLAGS)
	SQYRE_BUNDLE_SKIP_BUILD=1 SQYRE_CARGO_PROFILE=dist ./scripts/linux/packaging/bundle-release.sh

# Fast prototyping twin of release-bundle: proto profile (release without LTO), separate output dir.
dev: $(BIN)
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make dev requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	$(CARGO) build $(SQYRE_NEXT_PACKAGES) --bin sqyre-next --profile proto $(SQYRE_APP_FEATURES) $(CARGO_FLAGS)
	SQYRE_BUNDLE_SKIP_BUILD=1 \
		SQYRE_CARGO_PROFILE=proto \
		SQYRE_BUNDLE_NAME=sqyre-dev \
		./scripts/linux/packaging/bundle-release.sh

# Same layout as release-bundle, but with dhat-heap (allocation stacks → dhat-heap.json on quit).
# Uses a separate Cargo target dir so it does not overwrite the normal release binary.
# Local leak hunts use --release (thin LTO, faster than dist); not a shipping profile.
release-bundle-dhat: $(BIN)
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make release-bundle-dhat requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	$(CARGO) build $(SQYRE_NEXT_PACKAGES) --bin sqyre-next --release $(SQYRE_APP_FEATURES) \
		--target-dir $(TARGET_DIR)-dhat $(CARGO_FLAGS)
	SQYRE_BUNDLE_SKIP_BUILD=1 \
		CARGO_TARGET_DIR=$(TARGET_DIR)-dhat \
		SQYRE_CARGO_PROFILE=release \
		SQYRE_BUNDLE_NAME=sqyre-bundle-dhat \
		./scripts/linux/packaging/bundle-release.sh

# Windows release binary (no MSI). Docker MinGW cross from Linux; native on Windows.
windows: release-gate $(BIN)
	./scripts/windows/build.sh

test:
	@if $(CARGO) nextest --version >/dev/null 2>&1; then \
		$(CARGO) nextest run --workspace $(CARGO_FLAGS); \
	else \
		echo "cargo-nextest not found; falling back to cargo test"; \
		echo "  Install: cargo install cargo-nextest --locked"; \
		$(CARGO) test --workspace $(CARGO_FLAGS); \
	fi
ifeq ($(HOST_OS),linux)
	@# Portal FrameCache release/refill unit tests need the portal-capture feature
	@# (not on by default for the capture crate alone).
	@if $(CARGO) nextest --version >/dev/null 2>&1; then \
		$(CARGO) nextest run -p sqyre-capture --features portal-capture $(CARGO_FLAGS); \
	else \
		$(CARGO) test -p sqyre-capture --features portal-capture $(CARGO_FLAGS); \
	fi
	@# OsHooks tests live in sqyre-hotkeys; the crate's default features omit hooks.
	@if $(CARGO) nextest --version >/dev/null 2>&1; then \
		$(CARGO) nextest run -p sqyre-hotkeys --features hooks $(CARGO_FLAGS); \
	else \
		$(CARGO) test -p sqyre-hotkeys --features hooks $(CARGO_FLAGS); \
	fi
endif
	$(MAKE) doctest

# nextest skips doctests; run them separately.
doctest:
	$(CARGO) test --doc --workspace $(CARGO_FLAGS)

smoke: sqyre
	$(BIN)/sqyre-next$(BIN_EXT) --version

# Local-only: do not add to CI. Name each [[bench]] so cargo never runs `--lib`
# (libtest rejects Criterion CLI flags). Short times are set in the bench sources.
bench:
	$(CARGO) bench -p sqyre-match --bench template_match $(CARGO_FLAGS)
	$(CARGO) bench -p sqyre-capture --bench pixel_swizzle $(CARGO_FLAGS)
	$(CARGO) bench -p sqyre-vision --bench vision_hot_paths $(CARGO_FLAGS)
	$(CARGO) bench -p sqyre-next-serialize --bench macro_codec $(CARGO_FLAGS)

# Compile-only Android check (devcontainer): sqyre-next-app and platform crates.
android-check:
	@CARGO_FLAGS="$(CARGO_FLAGS)" bash scripts/android/check.sh

android: release-gate
	@bash scripts/android/build-apk.sh

android-emulator:
	@bash scripts/android/emulator.sh start

android-emulator-headless:
	@bash scripts/android/emulator.sh start --headless

android-emulator-stop:
	@bash scripts/android/emulator.sh stop

check-fmt:
	$(CARGO) fmt --all -- --check

check-no-test-support:
	./scripts/check-no-test-support.sh

fmt:
	$(CARGO) fmt --all

clippy:
	$(CARGO) clippy --workspace --all-targets $(CARGO_FLAGS) -- -D warnings
ifeq ($(HOST_OS),linux)
	@# Shipped Linux builds enable portal-capture; lint that code too.
	$(CARGO) clippy -p sqyre-capture -p sqyre-probe -p sqyre-hotkeys --all-targets \
		--features portal-capture,portal-shortcuts $(CARGO_FLAGS) -- -D warnings
endif

deny:
	@if ! $(CARGO) deny --version >/dev/null 2>&1; then \
		echo "cargo-deny not found. Install with:"; \
		echo "  cargo install cargo-deny --locked"; \
		exit 1; \
	fi
	$(CARGO) deny check

machete:
	@if ! $(CARGO) machete --version >/dev/null 2>&1; then \
		echo "cargo-machete not found. Install with:"; \
		echo "  cargo install cargo-machete --locked"; \
		exit 1; \
	fi
	$(CARGO) machete

# Shrink Cargo target dirs without a full `cargo clean`. Requires cargo-sweep.
# Default cap: 20GB (override with SWEEP_MAXSIZE=…). Also sweeps target-dhat/ when present.
clean-sweep:
	@if ! $(CARGO) sweep --help >/dev/null 2>&1; then \
		echo "cargo-sweep not found. Install with:"; \
		echo "  cargo install cargo-sweep --locked"; \
		exit 1; \
	fi
	@echo "Sweeping $(TARGET_DIR) to $(SWEEP_MAXSIZE)…"
	CARGO_TARGET_DIR=$(TARGET_DIR) $(CARGO) sweep --maxsize $(SWEEP_MAXSIZE) $(ROOT)
	@if [ -d "$(TARGET_DIR)-dhat" ]; then \
		echo "Sweeping $(TARGET_DIR)-dhat to $(SWEEP_MAXSIZE)…"; \
		CARGO_TARGET_DIR=$(TARGET_DIR)-dhat $(CARGO) sweep --maxsize $(SWEEP_MAXSIZE) $(ROOT); \
	fi
	@du -sh $(TARGET_DIR) $(TARGET_DIR)-dhat 2>/dev/null || true

diff-quality:
	./scripts/diff-quality-test.sh
	./scripts/diff-quality.sh

# Local only. Not part of check or CI.
agent-review:
	./scripts/agent-review.sh

check: diff-quality check-fmt clippy deny machete check-no-test-support

# Report-only coverage (no % gate). Requires cargo-llvm-cov + llvm-tools-preview.
# One instrumented nextest (fallback: cargo test) run; HTML + LCOV + JSON summary.
# CI uses this instead of a separate `make test` to avoid compiling twice.
coverage:
	@if ! $(CARGO) llvm-cov --version >/dev/null 2>&1; then \
		echo "cargo-llvm-cov not found. Install with:"; \
		echo "  rustup component add llvm-tools-preview"; \
		echo "  cargo install cargo-llvm-cov --locked"; \
		exit 1; \
	fi
	@mkdir -p $(TARGET_DIR)/coverage
	$(CARGO) llvm-cov clean --workspace
	@if $(CARGO) nextest --version >/dev/null 2>&1; then \
		$(CARGO) llvm-cov nextest --workspace --no-report $(CARGO_FLAGS); \
	else \
		echo "cargo-nextest not found; falling back to cargo llvm-cov (cargo test)"; \
		$(CARGO) llvm-cov --workspace --no-report $(CARGO_FLAGS); \
	fi
ifeq ($(HOST_OS),linux)
	@# Portal FrameCache tests need portal-capture (mirrors `make test`).
	@if $(CARGO) nextest --version >/dev/null 2>&1; then \
		$(CARGO) llvm-cov nextest -p sqyre-capture --features portal-capture --no-report $(CARGO_FLAGS); \
	else \
		$(CARGO) llvm-cov -p sqyre-capture --features portal-capture --no-report $(CARGO_FLAGS); \
	fi
endif
	$(CARGO) llvm-cov report --html --output-dir $(TARGET_DIR)/coverage
	$(CARGO) llvm-cov report --lcov --output-path $(TARGET_DIR)/coverage/lcov.info
	$(CARGO) llvm-cov report --json --summary-only --output-path $(TARGET_DIR)/coverage/summary.json
	@echo "HTML report: $(TARGET_DIR)/coverage/html/index.html"
	@echo "LCOV:        $(TARGET_DIR)/coverage/lcov.info"
	@echo "JSON:        $(TARGET_DIR)/coverage/summary.json"
ifdef COVERAGE_FLOORS
	COVERAGE_REPORT_LCOV=$(TARGET_DIR)/coverage/lcov.info $(MAKE) coverage-floors
endif

# Optional floors for pure crates/modules only (not OS crates). Requires cargo-llvm-cov.
# Set COVERAGE_REPORT_LCOV to a prior `llvm-cov report --lcov` file to skip re-instrumenting.
coverage-floors:
	./scripts/check-coverage-floors.sh

run:
	$(CARGO) run -p sqyre-next-app --bin sqyre-next $(CARGO_FLAGS)

ocr-models:
	./scripts/download-ocr-models.sh

docs-media:
	./scripts/generate-docs-media.sh

appimage: release-gate
	./scripts/linux/packaging/appimage/build-appimage.sh

flatpak: release-gate
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make flatpak requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	./scripts/linux/packaging/flatpak/build-flatpak.sh

# GNOME/Wayland dock icons need a matching .desktop file (see sqyre-next-app app_id).
install-desktop: release $(BIN)
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make install-desktop requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	./scripts/linux/packaging/install-desktop.sh $(BIN)/sqyre-next
