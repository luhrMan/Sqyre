//! `make android` and `make android-check`. Both need the Android devcontainer's
//! SDK, NDK and cargo-ndk.

use std::path::Path;
use std::process::Command;

use super::docker::Image;
use super::{bin_dir, copy, ocr_models, remove_dir, tool, BuildError};

/// The `android` stage of the devcontainers' own Dockerfile.
pub(super) const IMAGE: Image = Image {
    name: "sqyre-dev-android",
    context: ".devcontainer",
    stage: Some("android"),
};
const MIN_SDK: &str = "29";

/// `make android-image`.
pub(crate) fn image(root: &Path) -> Result<(), BuildError> {
    IMAGE.ensure(root)
}

/// `cargo ndk` for the ABIs in `ANDROID_ABIS`, or the default ones.
fn cargo_ndk(root: &Path, abis: &[String]) -> Command {
    let mut command = tool::cargo(root);
    command.arg("ndk");
    for abi in abis {
        command.args(["-t", abi]);
    }
    command.args(["--platform", MIN_SDK]);
    command
}

fn abis(default: &str) -> Vec<String> {
    let abis = crate::env::var("ANDROID_ABIS").unwrap_or_default();
    let abis = if abis.trim().is_empty() {
        default
    } else {
        &abis
    };
    abis.split_whitespace().map(str::to_owned).collect()
}

/// `cargo check` of the app, and of the platform crates on their own.
pub(crate) fn check(root: &Path) -> Result<(), BuildError> {
    ocr_models::ensure(root)?;
    let abis = abis("arm64-v8a");
    for packages in [
        &["-p", "sqyre-capture", "-p", "sqyre-input"][..],
        &["-p", "sqyre-app"],
    ] {
        tool::run(
            cargo_ndk(root, &abis)
                .arg("check")
                .args(packages)
                .args(tool::cargo_flags()),
        )?;
    }
    Ok(())
}

/// The APK, debug unless `ANDROID_PROFILE` is `release`.
pub(crate) fn apk(root: &Path) -> Result<(), BuildError> {
    for name in ["ANDROID_HOME", "ANDROID_NDK_HOME"] {
        crate::env::var_os(name).ok_or(BuildError::NoVariable(name))?;
    }
    ocr_models::ensure(root)?;
    let (profile, gradle_task) = match crate::env::var("ANDROID_PROFILE").as_deref() {
        Some("release") => ("release", "assembleRelease"),
        Some("debug" | "") | None => ("debug", "assembleDebug"),
        Some(other) => {
            return Err(BuildError::Unusable(format!(
                "ANDROID_PROFILE is debug or release, not {other}"
            )))
        }
    };
    // x86_64 is for the emulator.
    let abis = abis("arm64-v8a x86_64");
    let libraries = root.join("android/app/src/main/jniLibs");
    remove_dir(&libraries)?;
    let mut build = cargo_ndk(root, &abis);
    build.arg("-o").arg(&libraries).args([
        "rustc",
        "-p",
        "sqyre-app",
        "--lib",
        "--crate-type",
        "cdylib",
        "--no-default-features",
    ]);
    if profile == "release" {
        build.arg("--release");
    }
    tool::run(&mut build)?;

    let shell = root.join("android");
    tool::run(
        Command::new("gradle")
            .current_dir(&shell)
            .args(["--no-daemon", gradle_task]),
    )?;
    let apk = bin_dir(root)?.join(format!("sqyre-{profile}.apk"));
    let outputs = shell.join(format!("app/build/outputs/apk/{profile}"));
    // Without a signing key, Gradle adds `-unsigned` to a release's name.
    let built = ["", "-unsigned"]
        .map(|suffix| outputs.join(format!("app-{profile}{suffix}.apk")))
        .into_iter()
        .find(|built| built.is_file());
    let Some(built) = built else {
        return Err(BuildError::Unusable(format!(
            "Gradle left no APK in {}",
            outputs.display()
        )));
    };
    copy(&built, &apk)?;
    println!("APK: {}", apk.display());
    Ok(())
}
