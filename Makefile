# Sqyre build helpers. Default output: ./bin
# Binary is Rust (sqyre-app). Linux AppImage packaging uses the same stack.
# Windows: Docker MinGW cross from Linux, or native on Windows.
.PHONY: all sqyre probe overlay-hold-check release release-bundle dev windows test test-windows x11-test doctest smoke bench \
	coverage coverage-floors check check-fmt diff-quality agent-review fmt clippy deny machete \
	clean-sweep release-gate run ocr-models appimage flatpak install-desktop docs-media android android-check android-image android-emulator android-emulator-headless android-emulator-stop help

ROOT := $(abspath .)
BIN := $(abspath bin)

CARGO ?= cargo
CARGO_FLAGS ?=
export CARGO_FLAGS
# The commands behind the build targets (crates/sqyre-dev).
DEV = $(CARGO) run -q -p sqyre-dev --
# Honor CARGO_TARGET_DIR when set (CI / local); otherwise ./target.
# A sandbox-injected tmpfs target under /tmp/cursor-sandbox-cache is not usable
# here; drop it so cargo uses the home volume.
ifneq (,$(findstring cursor-sandbox-cache,$(CARGO_TARGET_DIR)))
  unexport CARGO_TARGET_DIR
  override CARGO_TARGET_DIR :=
endif
TARGET_DIR := $(if $(CARGO_TARGET_DIR),$(CARGO_TARGET_DIR),$(ROOT)/target)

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
# skips the download entirely when both models are already present.
# Separate file targets (not a `&:` grouped rule — unsupported before GNU make
# 4.3, including GNU make 3.81). One command downloads both, each renamed into
# place, so concurrent `make -j` runs of the two rules are safe.
OCR_MODELS := $(ROOT)/assets/ocr-models/text-detection.onnx $(ROOT)/assets/ocr-models/text-recognition.onnx

$(OCR_MODELS):
	$(DEV) ocr-models

all: sqyre

help:
	@echo "Targets:"
	@echo "  all / sqyre  - cargo build (debug) -> $(BIN)/sqyre$(BIN_EXT)  [default]"
	@echo "  probe        - cargo build (debug) -> $(BIN)/sqyre-probe$(BIN_EXT)"
	@echo "  overlay-hold-check - live Wayland hold regression (ignored test; needs DISPLAY)"
	@echo "  release      - fmt + check, then cargo build --release (thin LTO) -> $(BIN)/sqyre$(BIN_EXT)"
	@echo "  release-bundle - Linux: dist profile + OCR embedded -> $(BIN)/sqyre-bundle/ (shipping)"
	@echo "  dev          - Linux: fast release-bundle prototype -> $(BIN)/sqyre-dev/ (no LTO / no check gate)"
	@echo "  windows      - fmt + check, then Windows release -> $(BIN)/sqyre.exe"
	@echo "                 (Docker MinGW cross on Linux; native on Windows)"
	@echo "  test         - cargo nextest (fallback: cargo test) + x11-test (needs xvfb-run) + doctest"
	@echo "  x11-test     - X11 input recording test under Xvfb (Desktop devcontainer)"
	@echo "  doctest      - cargo test --doc (nextest skips doctests)"
	@echo "  smoke        - debug build then ./bin/sqyre --version"
	@echo "  bench        - criterion benches (match, vision, serialize; not run in CI)"
	@echo "  android-check - cargo ndk check sqyre-app for arm64-v8a (devcontainer)"
	@echo "  check-fmt    - cargo fmt --check"
	@echo "  fmt          - cargo fmt --all (write)"
	@echo "  clippy       - cargo clippy --workspace --all-targets (-D warnings)"
	@echo "  deny         - cargo deny check (licenses / advisories / bans / sources)"
	@echo "  machete      - cargo machete (unused path/crate deps)"
	@echo "  diff-quality - diff-scoped floor, budget and citation checks"
	@echo "  agent-review - local read-only review of commits since main (fails on Block)"
	@echo "  check        - diff-quality + check-fmt + clippy + deny + machete"
	@echo "  release-gate - fmt then check (used by release/packaging targets)"
	@echo "  coverage     - llvm-cov nextest → HTML + lcov + summary.json (install: cargo-llvm-cov)"
	@echo "  coverage-floors - line-coverage gates for pure crates (see scripts/coverage-floors.json)"
	@echo "  clean-sweep  - delete superseded sqyre-* builds, keeping the current and previous; ends every check"
	@echo "  run          - cargo run -p sqyre-app --bin sqyre"
	@echo "  ocr-models   - download the OCR models that are missing"
	@echo "  docs-media   - render the audit scenes -> target/audit"
	@echo "  appimage     - fmt + check, then AppImage -> $(BIN)/ (RELEASE_VERSION=…)"
	@echo "  flatpak      - fmt + check, then Flatpak bundle -> $(BIN)/com.sqyre.app.flatpak"
	@echo "  install-desktop - install .desktop + icon for GNOME/Wayland (Linux dev builds)"
	@echo "  android      - fmt + check, then sideload APK -> $(BIN)/sqyre-debug.apk"
	@echo "                 (arm64-v8a + x86_64; ANDROID_ABIS=…; ANDROID_PROFILE=release;"
	@echo "                 see docs/ANDROID.md)"
	@echo "  android-image - rebuild the sqyre-dev-android image when its Dockerfile has changed"
	@echo "  android-emulator - boot an x86_64 emulator (KVM), install + launch the APK, open scrcpy"
	@echo "                 (Docker fallback without the SDK)"
	@echo "  android-emulator-headless - same without a window"
	@echo "  android-emulator-stop - shut the emulator down"

$(BIN):
	mkdir -p $(BIN)

sqyre probe release dev release-bundle test doctest coverage bench run \
	windows appimage flatpak clippy: $(OCR_MODELS)

sqyre: $(BIN)
	$(CARGO) build -p sqyre-app --bin sqyre $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/debug/sqyre$(BIN_EXT) $(BIN)/sqyre$(BIN_EXT)

probe: $(BIN)
	$(CARGO) build -p sqyre-probe $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/debug/sqyre-probe$(BIN_EXT) $(BIN)/sqyre-probe$(BIN_EXT)

# Live Mutter/XWayland regression: held Button1 must survive the overlay stall-raise
# window while click-through is armed. Not run in CI (needs a graphical session).
overlay-hold-check:
	$(CARGO) test -p sqyre-overlay --lib live_click_through_hold -- --ignored --nocapture $(CARGO_FLAGS)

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
	$(CARGO) build -p sqyre-app --bin sqyre --release $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/release/sqyre$(BIN_EXT) $(BIN)/sqyre$(BIN_EXT)

# Portable Linux directory with bundled .so deps (needs patchelf).
# Skips release-gate (clippy/deny): local packaging only; run `make check` before shipping.
release-bundle: $(BIN)
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make release-bundle requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	$(CARGO) build -p sqyre-app --bin sqyre --profile dist $(CARGO_FLAGS)
	$(DEV) bundle dist sqyre-bundle

# Fast prototyping twin of release-bundle: proto profile (release without LTO), separate output dir.
dev: $(BIN)
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make dev requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	$(CARGO) build -p sqyre-app --bin sqyre --profile proto $(CARGO_FLAGS)
	$(DEV) bundle proto sqyre-dev

# Windows release binary (no MSI). Docker MinGW cross from Linux; native on Windows.
windows: release-gate
	$(DEV) windows

test:
	@if $(CARGO) nextest --version >/dev/null 2>&1; then \
		$(CARGO) nextest run --workspace $(CARGO_FLAGS); \
	else \
		echo "cargo-nextest not found; falling back to cargo test"; \
		echo "  Install: cargo install cargo-nextest --locked"; \
		$(CARGO) test --workspace $(CARGO_FLAGS); \
	fi
	@if command -v xvfb-run >/dev/null 2>&1; then \
		$(MAKE) x11-test; \
	else \
		echo "xvfb-run not found; x11-test not run (rebuild the Desktop devcontainer)"; \
	fi
	$(MAKE) doctest

# The Windows build's lint and tests, under Wine (Desktop devcontainer). Wine's folder
# is made first: tests starting together would race to make it.
WINDOWS_TARGET = --target x86_64-pc-windows-gnu
test-windows:
	$(CARGO) clippy --workspace --all-targets $(WINDOWS_TARGET) $(CARGO_FLAGS) -- -D warnings
	wineboot --init
	$(CARGO) nextest run --workspace --profile wine $(WINDOWS_TARGET) $(CARGO_FLAGS)

# The ignored test that needs only an X server, on a virtual one. `--workspace`
# keeps the features, and so the build, of `test`. Not run in CI.
x11-test:
	xvfb-run -a $(CARGO) nextest run --workspace --run-ignored only \
		-E 'package(sqyre-capture) & test(/::watch_sees_xtest_input_and_stops$$/)' $(CARGO_FLAGS)

# nextest skips doctests; run them separately.
doctest:
	$(CARGO) test --doc --workspace $(CARGO_FLAGS)

smoke: sqyre
	$(BIN)/sqyre$(BIN_EXT) --version

# Local-only: do not add to CI. Name each [[bench]] so cargo never runs `--lib`
# (libtest rejects Criterion CLI flags). Short times are set in the bench sources.
bench:
	$(CARGO) bench -p sqyre-match --bench template_match $(CARGO_FLAGS)
	$(CARGO) bench -p sqyre-capture --bench pixel_swizzle $(CARGO_FLAGS)
	$(CARGO) bench -p sqyre-vision --bench vision_hot_paths $(CARGO_FLAGS)
	$(CARGO) bench -p sqyre-serialize --bench macro_codec $(CARGO_FLAGS)

# Compile-only Android check (devcontainer): sqyre-app and platform crates.
android-check:
	$(DEV) android-check

# Rebuild sqyre-dev-android when .devcontainer/Dockerfile has changed.
android-image:
	$(DEV) android-image

android: release-gate
	$(DEV) android

android-emulator:
	$(DEV) emulator start

android-emulator-headless:
	$(DEV) emulator start --headless

android-emulator-stop:
	$(DEV) emulator stop

check-fmt:
	$(CARGO) fmt --all -- --check

fmt:
	$(CARGO) fmt --all

clippy:
	$(CARGO) clippy --workspace --all-targets $(CARGO_FLAGS) -- -D warnings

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

# Delete superseded builds of our own crates; the current and previous copies stay.
clean-sweep:
	@$(CARGO) run -q -p sqyre-dev -- clean-sweep "$(TARGET_DIR)"

# DIFF_BASE overrides the base; CI sets it.
diff-quality:
	$(CARGO) run -q -p sqyre-dev -- diff-quality "$(DIFF_BASE)"

# Local only. Not part of check or CI.
agent-review:
	$(CARGO) run -q -p sqyre-dev -- agent-review "$(AGENT_REVIEW_BASE)"

check: diff-quality check-fmt clippy deny machete
	@$(MAKE) --no-print-directory clean-sweep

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
	$(CARGO) run -q -p sqyre-dev -- coverage-floors $(if $(COVERAGE_REPORT_LCOV),--report "$(COVERAGE_REPORT_LCOV)")

run:
	$(CARGO) run -p sqyre-app --bin sqyre $(CARGO_FLAGS)

ocr-models:
	$(DEV) ocr-models

# Needs a working wgpu device (lavapipe in the devcontainer and CI image).
docs-media:
	SQYRE_AUDIT=1 $(CARGO) test -p sqyre-ui -p sqyre-app -- --nocapture

appimage: release-gate
	$(CARGO) build -p sqyre-app --bin sqyre --profile dist $(CARGO_FLAGS)
	$(DEV) appimage

flatpak: release-gate
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make flatpak requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	$(DEV) flatpak

# GNOME/Wayland dock icons need a matching .desktop file (see sqyre-app app_id).
install-desktop: release $(BIN)
	@if [ "$(HOST_OS)" != "linux" ]; then \
		echo "make install-desktop requires a Linux host (got $(HOST_OS))"; \
		exit 1; \
	fi
	$(DEV) install-desktop
