# Android port

A sideloaded Android build of the Sqyre runner. It uses the same macro YAML, executor and detection as desktop. Android provides new backends for the existing `sqyre-ports` traits. When the OS cannot do something, the call fails with `AutomationError::Unsupported`, so a desktop macro never silently does something else.

**Status:** `make android` builds a runtime APK (`native-runtime,overlay-buttons`, ocrs ONNX models bundled) and `make android-check` compiles both the editor and runtime surfaces. Capture, input, focus, OCR, the app picker, the notification Stop/Continue actions, document picks, and overlay buttons are in the tree. None of it has been exercised on a device yet; the phases below say what each one still has to prove.

## Parity contract

| Surface | On Android |
|---------|------------|
| Macro YAML, variables, flow (loop, while, if, for-each, run macro, wait) | Same executor |
| Image search, find pixel | Same `sqyre-match` / `sqyre-vision`, once a frame exists |
| OCR | Same ocrs engine as the desktop; the ONNX models are embedded into `libsqyre_app.so` at compile time |
| Capture | Accessibility screenshots for detections whose gap is at least 333 ms (the unset poll interval is 500 ms). A faster loop uses `MediaProjection` frames at the real display size. That frame is the whole virtual desktop: one monitor at (0, 0). API 29 always uses `MediaProjection` |
| Move | Records the point. There is no hover |
| Left click | Tap at the last point. Down then up with a move in between is a swipe. A long hold keeps its duration |
| Right click | Long-press at the last point (at least 600 ms) |
| Middle click, scroll-wheel click | `Unsupported` |
| Scroll | Quarter-screen swipe at the pointer (screen center before any move) |
| Key down / key up | `Unsupported` for every key name. Android cannot inject hardware keys into other apps |
| Type | Appends to the focused editable field with `ACTION_SET_TEXT`. Custom views that only listen for key events will not see it |
| Clipboard | `ClipboardManager` |
| Focus window | `process_path` is the app package. A non-empty `window_title` must equal the app label. The app is launched with an `Intent`. The window picker lists launchable apps (label as title, package as path, launcher icon as the process icon, saved with the program like desktop icons); the active window is the foreground package seen by the accessibility service. The Data Editor folder on a bound program opens that package's system App info screen |
| Pause continue-key, macro hotkeys, failsafe chord | The process cannot hear global keys. Stop and Continue are actions on the screen-recording notification (Continue ends a single-key Pause; multi-key Pause waits are `Unsupported`), plus the in-app Stop button |
| Overlay buttons | Accessibility-overlay windows (`TYPE_ACCESSIBILITY_OVERLAY`), one per button. A tap runs the macro while Sqyre is in the background. Program focus and image-search gates still apply. The tray is desktop-only |
| Selection grab, ScreenCap, MatchCheck | Crop or sample the projection frame (phase 5 for the selection UI) |
| Coordinate previews, desktop outline | Sqyre covers the screen, so previews crop the *backdrop*: the last frame seen while Sqyre was in the background (`MainActivity` reports `onStart`/`onStop` through `nativeOnShellVisible`). There is no on-screen outline; the tooltip preview shows the location. When no backdrop has been saved, the preview shows an app dropdown instead of an error; picking one opens that app, takes a still, and returns |
| Point and search-area recording | Sqyre cannot see touches in other apps, so recording shows a still of another app (`screen_pick.rs`). The still is the backdrop. When none is saved, Sqyre shows an app dropdown and screenshots the one the user picks (`SqyreBridge.launch`, then `showShell`). Retake still sends Sqyre to the back (`SqyreBridge.showPrevious`); if no app comes forward, the same dropdown is shown. For a point, a tap places it, a drag nudges it, and a loupe magnifies it; for a search area, a drag draws it from corner to corner. Sqyre is never hidden for recording on Android |
| Color and macro recording | Not yet (phase 5) |
| Data dir, zip backups, import / export | App-private storage: `internal_data_path()` is the home for `~/.sqyre` and `~/.config/sqyre`. Image and zip picks use the Storage Access Framework; the chosen document is copied into the app cache first. Folder picks are not offered |
| Self-update | Desktop-only. A new version is a new APK |
| Settings → Permissions | Screen recording, the accessibility service and notifications, each with a button that opens the matching prompt or system settings. Accessibility and notifications are rechecked when the page opens and when Sqyre returns to the front (`nativeOnShellVisible`); screen recording state is read live |
| Editor | Current egui shell. A later pass fixes layouts that are unusable with touch |

Multi-monitor desktops, global hooks (X11 RECORD, evdev, Win32 low-level hooks), X11 overlays and replacing the running binary are desktop-only.

## Shape

```
executor (unchanged)
  AutomationBackend  → sqyre_input::OsAutomation      (crates/sqyre-input/src/android.rs)
  ScreenCapturer     → sqyre_capture::OsCapturer      (crates/sqyre-capture/src/android.rs)
  WindowFocuser      → sqyre_capture::OsWindowFocuser (same file)
  OcrEngine          → existing OcrsEngine

crates/sqyre-android (the only JNI boundary)
  FrameStore         latest projection frame + projection state (pure, host-tested)
  PointerPlanner     mouse calls → gestures (pure, host-tested)
  status             Kotlin status codes → AndroidError
  bridge             JNI calls out, natives in (android only)

android/ (Kotlin shell; these APIs are not reachable from Rust)
  MainActivity              NativeActivity hosting eframe; screen-recording consent
  ProjectionService         foreground service, MediaProjection → ImageReader → nativeOnFrame
  SqyreAccessibilityService gestures, text edits, and overlay button windows
  SqyreBridge               static methods Rust calls; status codes
```

Platform code lives in `#[cfg(target_os = "android")]` modules behind the same OS-neutral names desktop uses (`OsCapturer`, `OsWindowFocuser`, `OsAutomation`). Android is not `target_os = "linux"`, so Linux-only modules stay out without extra gating.

### Lifecycle

winit 0.30 ignores `onDestroy` and cannot create a second event loop in one process, while `NativeActivity.onDestroy` waits for `android_main` to return. The manifest declares every config change it can, so rotation, font scale, locale and similar changes reach the running UI. Android still recreates the activity on some changes that cannot be declared, such as theme overlay updates. For those, `MainActivity.onDestroy` starts a fresh task and kills the process; a real finish just kills it. Anything running in the process stops, including a macro run and the projection.

### Frames

On API 30 and later, a screen-reading run uses `AccessibilityService.takeScreenshot` (`android:canTakeScreenshot`) and does not ask for screen-recording permission. That covers a one-shot Image Search, OCR, or Find Pixel, and a wait, repeat, or until loop whose gap between captures is at least 333 ms. The unset poll interval is 500 ms on Android, so a default loop stays on screenshots. An explicit interval under 333 ms, or a wait timeout that pulls the first sleep under 333 ms, asks for `MediaProjection` before the run. API 29 has no accessibility screenshot, so every screen-reading macro asks. After an upgrade that adds the screenshot capability, turn the accessibility service off and on so Android grants it. Screenshots are about 3 per second; a second call sooner than that waits, and Android 11's one-second cap is retried once.

While recording is already running, every capture reads that stream, including a one-shot beside a fast loop. The shell offers every `ImageReader` frame to Rust. Rust copies a frame only while a capture asked within the last 2 s, so an idle projection costs nothing. The first capture after an idle gap drops the stale frame and waits up to 500 ms for a new one. `capture_rect_rgb` crops straight out of the packed RGBA frame. There is no RGBA round-trip. A screenshot is published into the same store without marking recording as granted.

The shared capturer always opens. A fast loop with no projection asks the shell for consent and returns `NotReady::AwaitingProjection`, so search retries until the user answers. A denial, a revoke or the shell tearing down marks the projection stopped, and captures fail with `CaptureError::Projection`. Each new macro run re-arms a stopped projection so the next capture can ask again. A screenshot failure is that same error and does not open the consent dialog.

### Input

An accessibility gesture is dispatched whole, so a press cannot stay open while other steps run. Down records the press. Up turns it into one gesture: a tap, a long-press as long as the hold (capped at 60 s), or a swipe if the pointer moved in between. A release with no press is a no-op.

`OsAutomation::new` fails while the accessibility service is off and opens Android's accessibility settings, so Run surfaces the error instead of dropping input.

### Overlay buttons

Each enabled button is a small accessibility-overlay window owned by `SqyreAccessibilityService`, not a `TYPE_APPLICATION_OVERLAY`. From Android 12 an ordinary overlay more opaque than 0.8 does not receive touches unless it is trusted; an accessibility overlay is trusted, and Sqyre already requires that service for taps. The windows are not focusable, and touches outside them pass through, so the game stays the foreground app.

The activity stops drawing while another app is in front, so a host thread (not the egui frame) shows and hides buttons from the foreground package and the image-gate map. A tap starts the macro on that thread. If the macro needs a capture faster than a screenshot and recording consent is missing, Sqyre comes forward and shows the same consent gate as Run. While a macro is running, a press stops it when **Overlay buttons stop the running macro** is on (the default, under Settings → Macros → Playback). When that setting is off, a busy button ignores the tap. Drag-to-relocate works while the Overlay editor is open. Image Search, Find Pixel, and OCR include the buttons unless **Overlay buttons appear in detection** is off. While that is off, the buttons stay hidden for the whole macro and a press cannot stop it; the notification Stop still can. There is no hover tip.

### Stop and Continue

The screen-recording notification has Continue and Stop macro actions. Stop calls `nativeOnStopRequested`, which reaches the same `StopFlag` the desktop Esc hook uses (`sqyre_android::set_stop_handler`, installed in `SqyreApp::load`). Continue calls `nativeOnContinueRequested`, which signals `ContinueWaitBridge` (`ContinueSource::Signal`) and ends a waiting Pause step.

### File picks

Desktop and Android share one async path in `crates/sqyre-app/src/services/file_dialogs.rs`: a UI action calls `request(purpose, …)`, and `apply_picked_file` routes the finished pick by purpose on a later frame. Desktop answers synchronously with `rfd`. Android starts `ACTION_OPEN_DOCUMENT` and never blocks the egui thread, which would deadlock `NativeActivity` lifecycle callbacks. The shell copies the document to `cache/picked/` and calls `nativeOnDocumentPicked`; `sqyre_android::DocumentPicks` drops stale or cancelled answers.

### OCR

OCR is pure Rust via [ocrs](https://github.com/robertknight/ocrs) — no NDK C libraries to cross-build. The two ONNX models are embedded into `libsqyre_app.so` via `include_bytes!` (`assets/ocr-models/`, fetched by `make ocr-models` / `build-apk.sh` if missing) — nothing is extracted or downloaded at runtime.

## Phases

Each phase keeps `make fmt && make check && make test` green on the desktop host.

### 1. Editor APK

`ANDROID_FEATURES= make android` (empty) builds `sqyre-app` with `--no-default-features` (editor-only; no native runtime features) for `arm64-v8a` and `x86_64`, then the Gradle shell, and copies `bin/sqyre-debug.apk`. `android_main` in `crates/sqyre-app/src/lib.rs` sets the home dir before any persist call.

Exit: the APK installs on an emulator, opens the editor, and persists `db.yaml` across restarts.

### 2. Capture

Exit: with `ANDROID_FEATURES=native-runtime,overlay-buttons`, ScreenCap saves a PNG of another app's screen after the user accepts the system dialog, and MatchCheck reads a pixel from that frame. Rotation produces frames at the new size.

### 3. Detection

Done in the build: see [OCR](#ocr). `native-runtime,overlay-buttons` is the default `ANDROID_FEATURES`.

Exit: an image-search step and an OCR step run against the live projection.

### 4. Pointer, text, clipboard

Exit: a macro moves, taps, swipes, long-presses, scrolls, and types into another app's focused text field. Middle click and any key action end the step with `Unsupported`. Clipboard writes work.

### 5. Launch, overlay, record

Done: Focus Window launches a package, the window picker lists launchable apps, Continue is on the notification, image/zip picks use the Storage Access Framework, and overlay buttons are accessibility-overlay windows. Still to do:
- color and macro recording. The accessibility service cannot see another app's touch points (point and search-area recording already use the backdrop still).

Exit: an overlay button runs a macro, Stop on the notification halts it, and Pause ends on Continue. That exit is implemented; it still has to be proven on a device.

### 6. Touch layout

Fix only the layouts that fail on a phone: toolbar overflow, pickers that assume a mouse drag, and dialogs that ratchet off-screen.

Done: API 35 draws the window edge to edge. `MainActivity` reports the system bar and cutout insets (`nativeOnInsets`), `SqyreApp::raw_input_hook` hands them to egui as safe-area insets, and the main panels lay out inside `content_rect`. The activity uses a no-action-bar theme, because the native surface hides the action bar while its height still counts toward the insets. The UI scale setting multiplies the screen density on every platform, so phones get density-sized controls by default.

Exit: create a macro, add an image search, run it, and stop it on a phone-sized emulator with no hardware keyboard.

## Build and packaging

| Target | Output |
|--------|--------|
| `aarch64-linux-android` (`arm64-v8a`) | The APK that ships |
| `x86_64-linux-android` | Emulator library, also built by default (`ANDROID_ABIS=arm64-v8a` skips it) |

- **SDK levels:** min SDK 29, target and compile SDK 35.
- **Activity:** one `singleTask` `NativeActivity` subclass.
- **Toolchain:** the Android devcontainer (`.devcontainer/android/`) carries JDK 17, the SDK, NDK r28c, Gradle 9 and `cargo-ndk` (OCR is pure-Rust ocrs — no C/C++ deps to build). The Desktop devcontainer does not.
- **Features:** `ANDROID_FEATURES` defaults to `native-runtime,overlay-buttons`; set it empty for an editor-only APK without the runtime build.
- **Flavors:** `default` (`com.sqyre.app` over `libsqyre_app.so`) is the shipped app. `next` (`com.sqyre.next` over the new tree's `libsqyre_next_app.so`, `sqyre-next-app`) sideloads beside it with app-private data in its own sandbox, so the two never share a data dir: `ANDROID_FLAVOR=next make android` → `bin/sqyre-next-debug.apk`. The Kotlin shell is shared; only the application id, the `android.app.lib_name` meta-data and `BuildConfig.NATIVE_LIB` differ. The `next` flavor goes away at the switch-over (`structure/README.md`).
- **Stripping:** Gradle reads `ANDROID_NDK_HOME` and its `source.properties` so AGP strips `libsqyre_app.so` with the NDK `cargo-ndk` linked against.
- **Releases:** CI builds and signs `sqyre-v<version>-android-arm64.apk` on each release (`build-android` in `.github/workflows/main.yml`, arm64-v8a only). It needs the `SQYRE_ANDROID_KEYSTORE` (base64 `.jks` — encode with `base64 -w0 release.keystore`), `SQYRE_ANDROID_KEYSTORE_PASSWORD`, `SQYRE_ANDROID_KEY_ALIAS` and `SQYRE_ANDROID_KEY_PASSWORD` secrets — the release fails without them, like `SQYRE_UPDATE_SIGNING_KEY`. Locally `ANDROID_PROFILE=release make android` signs when `ANDROID_KEYSTORE_FILE` (+ `ANDROID_KEYSTORE_PASSWORD`/`_ALIAS`/`_KEY_PASSWORD`) is set and stays unsigned otherwise. A store listing is out of scope.
- **Renderer:** eframe is pinned to Glow (GLES) on Android. wgpu would pick Vulkan, which crashes the emulator's SwiftShader host renderer.

## Emulator

Build the APK first with `make android`; it includes the x86_64 library by default.

| Command | Effect |
|---------|--------|
| `make android-emulator` | Boots the `sqyre` AVD (Pixel 6, API 35 `google_apis` x86_64), installs `bin/sqyre-debug.apk`, enables the accessibility service, launches the app and opens a scrcpy window |
| `make android-emulator-headless` | Same without the scrcpy window, for agents and scripted checks |
| `make android-emulator-stop` | Stops the emulator |
| `scripts/android/emulator.sh view` | Reopens the scrcpy window after it was closed (the emulator keeps running) |
| `scripts/android/emulator.sh install` | Reinstalls and relaunches after a rebuild |
| `scripts/android/emulator.sh screenshot [FILE]` | Saves the screen to `FILE` (default `bin/emulator.png`) |
| `scripts/android/emulator.sh adb ARGS...` | Runs `adb` against the emulator, e.g. `adb logcat -b crash` |

- **Window:** the emulator always runs with `-no-window`; [scrcpy](https://github.com/Genymobile/scrcpy) (installed in the Android devcontainer image) shows the screen and forwards input over adb. The emulator's own Qt window drops input for seconds at a time under XWayland, which GNOME reports as "not responding". Closing the scrcpy window leaves the emulator running. The scrcpy log is `target/scrcpy.log`. An image built before scrcpy was added needs `docker rmi sqyre-dev-android` to rebuild.
- **Where it runs:** directly when `emulator` is on `PATH` and `/dev/kvm` is usable; otherwise in a `sqyre-android-emulator` container from the Android image (built on first use), with `--network host`, `/dev/kvm` and, for scrcpy, `/dev/dri`, the host X socket and `XAUTHORITY`. From the Android devcontainer scrcpy uses `HOST_DISPLAY` and `HOST_XAUTHORITY`, which `.devcontainer/android/devcontainer.json` captures when the container is created; rebuild that container after logging in again, or the auth file path is stale.
- **GPU:** `SQYRE_EMULATOR_GPU` overrides the mode. With an X display and a `/dev/dri` render node it defaults to `host` (scrcpy holds 60 fps at its 1200 px `--max-size`); headless runs and hosts without a render node use `swangle_indirect`, which tops out around 20 fps. `swiftshader_indirect` segfaults during boot on this image.
- **Failures:** a boot failure prints the end of the emulator log. The container is kept until the next `start` or `stop`, so `docker logs sqyre-android-emulator` still works.
- **Signing:** each fresh build container makes a new debug key, so `install` uninstalls first when the signature changed. App data is reset when that happens.
- **Logs:** the emulator log is `target/emulator.log` (local) or `docker logs sqyre-android-emulator`.

## Tests

- **Desktop:** `make fmt`, `make check` and `make test`. The pure `sqyre-android` modules (frame packing, frame store, gesture planning, status codes, app-list parsing, document picks, notification handlers) and the crop kernels in `sqyre-capture` run here.
- **Android compile:** `make android-check` — in the Android devcontainer and the CI `test` job — checks the editor and runtime `sqyre-app` plus `sqyre-capture` and `sqyre-input`. `sqyre-probe` checks desktop sessions and is not built for Android. It fetches the embedded OCR models on first run.
- **Device or emulator:** by hand, at each phase's exit criteria, with `make android-emulator` or `make android-emulator-headless` plus `scripts/android/emulator.sh screenshot`. Emulators are not in CI yet.

## Out of scope

- iOS
- A Play Store build
- ML Kit or any OCR engine other than ocrs
- Remapping desktop key names onto Back, Home, or volume keys
- An Android-specific macro YAML schema
