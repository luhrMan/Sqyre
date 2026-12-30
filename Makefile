# Sqyre build helpers. Default output: ./bin
# Binary is Rust (sqyre-app). Linux AppImage packaging uses the same stack.
# Windows: Docker MinGW cross from Linux, or native on Windows.
# `make help` lists every target that has a `##` description.
.DEFAULT_GOAL := all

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

# Host OS for native binary targets.
UNAME_S := $(shell uname -s 2>/dev/null)
ifneq (,$(filter Windows_NT MINGW% MSYS% CYGWIN%,$(OS) $(UNAME_S)))
  HOST_OS := windows
  BIN_EXT := .exe
else
  HOST_OS := $(if $(filter Linux,$(UNAME_S)),linux,unknown)
  BIN_EXT :=
endif

# Recipe line: stop unless the host is Linux.
define require-linux
@if [ "$(HOST_OS)" != "linux" ]; then \
	echo "make $@ requires a Linux host (got $(HOST_OS))"; \
	exit 1; \
fi
endef

# Recipe line: stop unless `cargo $(1)` exists. $(2) is a command to run before
# installing it, if any.
define require-cargo-tool
@if ! $(CARGO) $(1) --version >/dev/null 2>&1; then \
	echo "cargo-$(1) not found. Install with:"; \
	$(if $(2),echo "  $(2)";) \
	echo "  cargo install cargo-$(1) --locked"; \
	exit 1; \
fi
endef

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

# Share sccache hits across worktrees. Cargo's trim-paths remaps name this
# checkout's target dir; stripping the git root keeps those keys the same.
ifeq ($(origin SCCACHE_BASEDIRS_GIT_ROOT),undefined)
  export SCCACHE_BASEDIRS_GIT_ROOT := 1
endif

# Debug builds use every CPU, Cargo's default. Optimized ones get 16 jobs on hosts with
# ≥16 CPUs, else 4 (keeps release/LTO peak RAM sane). Env/CLI override wins.
ifeq ($(origin CARGO_BUILD_JOBS),undefined)
  HOST_CPUS := $(shell nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo $(NUMBER_OF_PROCESSORS))
  LIMIT_JOBS := CARGO_BUILD_JOBS=$(shell [ "$(HOST_CPUS)" -ge 16 ] 2>/dev/null && echo 16 || echo 4)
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

.PHONY: help
help: ## list the targets
	@awk -F ':.*## ' '/^[a-z][a-z0-9-]*:.*## / { printf "  %-26s %s\n", $$1, $$2 }' $(firstword $(MAKEFILE_LIST))

.PHONY: all
all: sqyre ## same as sqyre [default]

$(BIN):
	mkdir -p $(BIN)

# Each of these uses every CPU, so one runs at a time over all the worktrees of a
# repository. What they do is in their `-now` targets.
check test test-windows coverage coverage-floors:
	@$(DEV) queued $(MAKE) --no-print-directory $@-now

# `windows`, `flatpak`, `android` and `android-check` fetch the models themselves.
sqyre probe release dev release-bundle test test-windows x11-test doctest coverage \
	coverage-floors bench run docs-media appimage clippy: $(OCR_MODELS)

# `--workspace` gives the dependencies the features they have in `test` and `clippy`;
# `-p` would compile about 200 crates again with others.
DEBUG_BINS = $(CARGO) build --workspace --bins $(CARGO_FLAGS)

.PHONY: sqyre
sqyre: $(BIN) ## debug build -> bin/sqyre
	$(DEBUG_BINS)
	cp -f $(TARGET_DIR)/debug/sqyre$(BIN_EXT) $(BIN)/sqyre$(BIN_EXT)

.PHONY: probe
probe: $(BIN) ## debug build of the probe -> bin/sqyre-probe
	$(DEBUG_BINS)
	cp -f $(TARGET_DIR)/debug/sqyre-probe$(BIN_EXT) $(BIN)/sqyre-probe$(BIN_EXT)

# Live Mutter/XWayland regression: held Button1 must survive the overlay stall-raise
# window while click-through is armed. Not run in CI (needs a graphical session).
.PHONY: overlay-hold-check
overlay-hold-check: ## live Wayland hold regression (ignored test; needs DISPLAY)
	$(CARGO) test -p sqyre-overlay --lib live_click_through_hold -- --ignored --nocapture $(CARGO_FLAGS)

# Sequential fmt → check so release/packaging stays gated under make -j.
# SQYRE_SKIP_GATE=1 skips it: CI release builds set it because the check job
# already gated the exact same commit on push.
.PHONY: release-gate
release-gate: ## fmt then check (used by release/packaging targets)
ifeq ($(SQYRE_SKIP_GATE),)
	$(MAKE) fmt
	$(MAKE) check
else
	@echo "release-gate: skipped (SQYRE_SKIP_GATE set)"
endif

.PHONY: release
release: release-gate $(BIN) ## fmt + check, then release build (thin LTO) -> bin/sqyre
	$(LIMIT_JOBS) $(CARGO) build -p sqyre-app --bin sqyre --release $(CARGO_FLAGS)
	cp -f $(TARGET_DIR)/release/sqyre$(BIN_EXT) $(BIN)/sqyre$(BIN_EXT)

# Portable Linux directory with bundled .so deps (needs patchelf).
# Skips release-gate (clippy/deny): local packaging only; run `make check` before shipping.
.PHONY: release-bundle
release-bundle: $(BIN) ## Linux: dist profile + OCR embedded -> bin/sqyre-bundle/ (shipping)
	$(require-linux)
	$(LIMIT_JOBS) $(CARGO) build -p sqyre-app --bin sqyre --profile dist $(CARGO_FLAGS)
	$(DEV) bundle dist sqyre-bundle

# Fast prototyping twin of release-bundle: proto profile (release without LTO), separate output dir.
.PHONY: dev
dev: $(BIN) ## Linux: fast release-bundle prototype -> bin/sqyre-dev/ (no LTO / no check gate)
	$(require-linux)
	$(LIMIT_JOBS) $(CARGO) build -p sqyre-app --bin sqyre --profile proto $(CARGO_FLAGS)
	$(DEV) bundle proto sqyre-dev

# Windows release binary (no MSI). Docker MinGW cross from Linux; native on Windows.
.PHONY: windows
windows: release-gate ## fmt + check, then Windows release -> bin/sqyre.exe (Docker MinGW cross on Linux; native on Windows)
	$(LIMIT_JOBS) $(DEV) windows

.PHONY: test test-now
test: ## cargo nextest (fallback: cargo test) + x11-test (needs xvfb-run) + doctest
test-now:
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

# The Windows build's lint, tests and launch, under Wine (Desktop devcontainer). Wine's folder
# is made first: tests starting together would race to make it.
# The launch has a display, so it waits for the Wine that ran without one to end. It draws
# with Vulkan: Wine cannot compile DirectX 12's shaders.
# `--tests` gives the launched binaries the features, and so the build, of the tests.
WINDOWS_TARGET = --target x86_64-pc-windows-gnu
WINDOWS_BIN = $(TARGET_DIR)/x86_64-pc-windows-gnu/debug
.PHONY: test-windows test-windows-now
test-windows: ## clippy, the tests and a launch for Windows, under Wine (Desktop devcontainer)
test-windows-now:
	$(CARGO) clippy --workspace --all-targets $(WINDOWS_TARGET) $(CARGO_FLAGS) -- -D warnings
	wineboot --init
	$(CARGO) nextest run --workspace --profile wine $(WINDOWS_TARGET) $(CARGO_FLAGS)
	$(CARGO) build --workspace --bins --tests $(WINDOWS_TARGET) $(CARGO_FLAGS)
	wineserver -w
	WGPU_BACKEND=vulkan xvfb-run -a wine $(WINDOWS_BIN)/sqyre-dev.exe windows-smoke $(WINDOWS_BIN)/sqyre.exe $(WINDOWS_BIN)/sqyre-probe.exe

# The ignored tests that need only an X server, on a virtual one. `--workspace`
# keeps the features, and so the build, of `test`. Not run in CI.
.PHONY: x11-test
x11-test: ## X11 input recording and connection tests under Xvfb (Desktop devcontainer)
	xvfb-run -a $(CARGO) nextest run --workspace --run-ignored only \
		-E 'package(sqyre-capture) & test(/::(watch_sees_xtest_input_and_stops|connections_using_extensions_close_together)$$/)' $(CARGO_FLAGS)

# nextest skips doctests; run them separately.
.PHONY: doctest
doctest: ## cargo test --doc (nextest skips doctests)
	$(CARGO) test --doc --workspace $(CARGO_FLAGS)

.PHONY: smoke
smoke: sqyre ## debug build then bin/sqyre --version
	$(BIN)/sqyre$(BIN_EXT) --version

# Local-only: do not add to CI. Name each [[bench]] so cargo never runs `--lib`
# (libtest rejects Criterion CLI flags). Short times are set in the bench sources.
.PHONY: bench
bench: ## criterion benches (match, capture, vision, serialize; not run in CI)
	$(LIMIT_JOBS) $(CARGO) bench -p sqyre-match --bench template_match $(CARGO_FLAGS)
	$(LIMIT_JOBS) $(CARGO) bench -p sqyre-capture --bench pixel_swizzle $(CARGO_FLAGS)
	$(LIMIT_JOBS) $(CARGO) bench -p sqyre-vision --bench vision_hot_paths $(CARGO_FLAGS)
	$(LIMIT_JOBS) $(CARGO) bench -p sqyre-serialize --bench macro_codec $(CARGO_FLAGS)

# Compile-only Android check (devcontainer): sqyre-app and platform crates.
.PHONY: android-check
android-check: ## cargo ndk check sqyre-app for arm64-v8a (Android devcontainer)
	$(DEV) android-check

# Rebuild sqyre-dev-android when .devcontainer/Dockerfile has changed.
.PHONY: android-image
android-image: ## rebuild the sqyre-dev-android image when its Dockerfile has changed
	$(DEV) android-image

.PHONY: android
android: release-gate ## fmt + check, then sideload APK -> bin/sqyre-debug.apk (ANDROID_ABIS=…; ANDROID_PROFILE=release; see docs/ANDROID.md)
	$(if $(filter release,$(ANDROID_PROFILE)),$(LIMIT_JOBS)) $(DEV) android

.PHONY: android-emulator
android-emulator: ## boot an x86_64 emulator (KVM), install + launch the APK, open scrcpy (Docker fallback without the SDK)
	$(DEV) emulator start

.PHONY: android-emulator-headless
android-emulator-headless: ## same without a window
	$(DEV) emulator start --headless

.PHONY: android-emulator-stop
android-emulator-stop: ## shut the emulator down
	$(DEV) emulator stop

.PHONY: check-fmt
check-fmt: ## cargo fmt --check
	$(CARGO) fmt --all -- --check

.PHONY: fmt
fmt: ## cargo fmt --all (write)
	$(CARGO) fmt --all

.PHONY: clippy
clippy: ## cargo clippy --workspace --all-targets (-D warnings)
	$(CARGO) clippy --workspace --all-targets $(CARGO_FLAGS) -- -D warnings

.PHONY: deny
deny: ## cargo deny check (licenses / advisories / bans / sources)
	$(call require-cargo-tool,deny)
	$(CARGO) deny check

.PHONY: machete
machete: ## cargo machete (unused path/crate deps)
	$(call require-cargo-tool,machete)
	$(CARGO) machete

# Delete superseded builds of our own crates; the copy built last stays.
.PHONY: clean-sweep
clean-sweep: ## delete superseded sqyre-* builds, keeping the newest; ends every check
	@$(DEV) clean-sweep "$(TARGET_DIR)"

# DIFF_BASE overrides the base; CI sets it.
.PHONY: diff-quality
diff-quality: ## diff-scoped floor, budget and citation checks
	$(DEV) diff-quality "$(DIFF_BASE)"

# Local only. Not part of check or CI.
.PHONY: agent-review
agent-review: ## local read-only review of commits since main (fails on Block)
	$(DEV) agent-review "$(AGENT_REVIEW_BASE)"

# Claude Code's logs. The desktop devcontainer mounts the host's and sets this.
AGENT_LOGS ?= $(HOME)/.claude/projects
.PHONY: agent-tokens
agent-tokens: ## tokens each agent in .claude/agents has used on this checkout
	@$(DEV) agent-tokens "$(AGENT_LOGS)"

.PHONY: check check-now
check: ## diff-quality + check-fmt + clippy + deny + machete
check-now: diff-quality check-fmt clippy deny machete
	@$(MAKE) --no-print-directory clean-sweep

# Report-only coverage (no % gate). Requires cargo-llvm-cov + llvm-tools-preview.
# One instrumented nextest (fallback: cargo test) run; HTML + LCOV + JSON summary.
# CI uses this instead of a separate `make test` to avoid compiling twice.
# --no-report already keeps old builds; cargo-llvm-cov rejects --no-clean beside it.
.PHONY: coverage coverage-now
coverage: ## llvm-cov nextest -> HTML + lcov + summary.json (install: cargo-llvm-cov)
coverage-now:
	$(call require-cargo-tool,llvm-cov,rustup component add llvm-tools-preview)
	@mkdir -p $(TARGET_DIR)/coverage
	# Keep the instrumented sqyre-* builds; only last run's counters would mix in.
	$(CARGO) llvm-cov clean --profraw-only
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
.PHONY: coverage-floors coverage-floors-now
coverage-floors: ## line-coverage gates for pure crates (see scripts/coverage-floors.json)
coverage-floors-now:
	$(DEV) coverage-floors $(if $(COVERAGE_REPORT_LCOV),--report "$(COVERAGE_REPORT_LCOV)")

.PHONY: run
run: sqyre ## debug build, then run bin/sqyre
	$(BIN)/sqyre$(BIN_EXT)

.PHONY: ocr-models
ocr-models: ## download the OCR models that are missing
	$(DEV) ocr-models

# Needs a working wgpu device (lavapipe in the devcontainer and CI image).
.PHONY: docs-media
docs-media: ## render the audit scenes -> target/audit
	SQYRE_AUDIT=1 $(CARGO) test -p sqyre-ui -p sqyre-app -- --nocapture

.PHONY: appimage
appimage: release-gate ## Linux: fmt + check, then AppImage -> bin/ (RELEASE_VERSION=…)
	$(require-linux)
	$(LIMIT_JOBS) $(CARGO) build -p sqyre-app --bin sqyre --profile dist $(CARGO_FLAGS)
	$(DEV) appimage

.PHONY: flatpak
flatpak: release-gate ## Linux: fmt + check, then Flatpak bundle -> bin/com.sqyre.app.flatpak
	$(require-linux)
	$(DEV) flatpak

# GNOME/Wayland dock icons need a matching .desktop file (see sqyre-app app_id).
.PHONY: install-desktop
install-desktop: release ## install .desktop + icon for GNOME/Wayland (Linux dev builds)
	$(require-linux)
	$(DEV) install-desktop
