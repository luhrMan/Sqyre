//! `make android-emulator`: Sqyre on an x86_64 Android emulator.
//!
//! The emulator never opens its own window, which drops input and trips GNOME's
//! "not responding" check under XWayland. scrcpy shows the screen instead.
//!
//! It runs here when the SDK and a usable `/dev/kvm` are present, else in the Android
//! image, with the host's `/dev/kvm` and X display.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::docker::{self, docker};
use super::{android, bin_dir, create_dir, tool, BuildError};
use crate::files::FileContext;

const AVD: &str = "sqyre";
const SYSTEM_IMAGE: &str = "system-images;android-35;google_apis;x86_64";
const PACKAGE: &str = "com.sqyre.app";
const CONTAINER: &str = "sqyre-android-emulator";
const APK: &str = "bin/sqyre-debug.apk";
/// The container's Android settings, in the checkout so they outlive it.
const USER_HOME: &str = "target/android-user-home";
const BOOT_TIMEOUT: Duration = Duration::from_secs(300);
const SERVICE_TIMEOUT: Duration = Duration::from_secs(60);
const RENDER_NODE: &str = "/dev/dri/renderD128";

fn unusable<T>(why: impl Into<String>) -> Result<T, BuildError> {
    Err(BuildError::Unusable(why.into()))
}

/// Where the emulator and its tools run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Here,
    Container,
}

impl Place {
    fn find() -> Self {
        let kvm = File::options().read(true).write(true).open("/dev/kvm");
        if tool::installed("emulator") && kvm.is_ok() {
            Place::Here
        } else {
            Place::Container
        }
    }

    /// `program`, to run where the emulator does.
    fn command(self, program: &str) -> Command {
        match self {
            Place::Here => Command::new(program),
            Place::Container => {
                let mut command = docker();
                command.args(["exec", CONTAINER, program]);
                command
            }
        }
    }

    fn adb<const N: usize>(self, args: [&str; N]) -> Command {
        let mut command = self.command("adb");
        command.args(args);
        command
    }
}

/// Boots the emulator, installs and opens the APK, and shows the screen unless
/// `headless`.
pub(crate) fn start(root: &Path, headless: bool) -> Result<(), BuildError> {
    create_dir(&root.join("target"))?;
    let place = Place::find();
    match place {
        Place::Here => start_here(root)?,
        Place::Container => start_container(root, headless)?,
    }
    wait_for_boot(place)?;
    install_apk(root, place)?;
    if headless {
        return Ok(());
    }
    open_view(root, place)
}

/// Opens the screen's window again.
pub(crate) fn view(root: &Path) -> Result<(), BuildError> {
    open_view(root, Place::find())
}

/// Installs the APK again after a rebuild, and opens it.
pub(crate) fn install(root: &Path) -> Result<(), BuildError> {
    install_apk(root, Place::find())
}

/// Saves the screen as a PNG.
pub(crate) fn screenshot(root: &Path, file: Option<&str>) -> Result<(), BuildError> {
    let file = match file {
        Some(file) => PathBuf::from(file),
        None => bin_dir(root)?.join("emulator.png"),
    };
    let image = File::create(&file).during("create", &file)?;
    tool::run(
        Place::find()
            .adb(["exec-out", "screencap", "-p"])
            .stdout(image),
    )?;
    println!("{}", file.display());
    Ok(())
}

/// Runs adb against the emulator.
pub(crate) fn adb(args: &[&str]) -> Result<(), BuildError> {
    tool::run(Place::find().adb([]).args(args))
}

pub(crate) fn stop() -> Result<(), BuildError> {
    match Place::find() {
        Place::Here => tool::run(&mut Place::Here.adb(["emu", "kill"]))?,
        Place::Container if container_state().is_some() => {
            tool::text(docker().args(["rm", "-f", CONTAINER]))?;
        }
        Place::Container => {}
    }
    println!("Emulator stopped");
    Ok(())
}

/// Creates the virtual device, unless it exists. `tool` makes the commands.
fn ensure_avd(tool: impl Fn(&str) -> Command) -> Result<(), BuildError> {
    let devices = tool::text(tool("avdmanager").args(["list", "avd", "-c"]))?;
    if devices.lines().any(|device| device == AVD) {
        return Ok(());
    }
    println!("Creating the virtual device {AVD}");
    // Its one question, a custom hardware profile, defaults to no.
    tool::run(
        tool("avdmanager")
            .args(["create", "avd", "-n", AVD, "-k", SYSTEM_IMAGE])
            .args(["-d", "pixel_6", "--force"])
            .stdin(Stdio::null()),
    )
}

/// The emulator's arguments. Rendering on the GPU needs an X display even without
/// a window; `SQYRE_EMULATOR_GPU` overrides the choice.
fn arguments(gpu: bool) -> Vec<String> {
    let default = if gpu { "host" } else { "swangle_indirect" };
    let gpu = std::env::var("SQYRE_EMULATOR_GPU").unwrap_or_else(|_| default.to_owned());
    let fixed = "-no-snapshot-save -no-boot-anim -memory 4096 -cores 4 -no-window -no-audio";
    ["-avd", AVD]
        .into_iter()
        .chain(fixed.split(' '))
        .chain(["-gpu", &gpu])
        .map(str::to_owned)
        .collect()
}

fn log_file(path: &Path) -> Result<(File, File), BuildError> {
    let log = File::create(path).during("create", path)?;
    let copy = log.try_clone().during("open", path)?;
    Ok((log, copy))
}

fn spawn(command: &mut Command) -> Result<(), BuildError> {
    let program = command.get_program().to_string_lossy().into_owned();
    match command.spawn() {
        Ok(_) => Ok(()),
        Err(source) => Err(BuildError::Start { program, source }),
    }
}

fn start_here(root: &Path) -> Result<(), BuildError> {
    ensure_avd(|program| Command::new(program))?;
    let log = root.join("target/emulator.log");
    let (out, err) = log_file(&log)?;
    let render_node = File::options().read(true).write(true).open(RENDER_NODE);
    let gpu = std::env::var_os("DISPLAY").is_some() && render_node.is_ok();
    spawn(
        Command::new("emulator")
            .args(arguments(gpu))
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err),
    )?;
    println!("Emulator log: {}", log.display());
    Ok(())
}

/// `running`, `exited` and so on, or `None` without a container.
fn container_state() -> Option<String> {
    tool::answer(docker().args(["inspect", "-f", "{{.State.Status}}", CONTAINER]))
}

fn start_container(root: &Path, headless: bool) -> Result<(), BuildError> {
    match container_state().as_deref() {
        Some("running") => {
            return unusable("the emulator is already running (make android-emulator-stop)")
        }
        // Kept until now for its log.
        Some(_) => drop(tool::text(docker().args(["rm", CONTAINER]))?),
        None => {}
    }
    // An image the caller names is used as it is.
    let image = match std::env::var("SQYRE_ANDROID_IMAGE") {
        Ok(image) => image,
        Err(_) => {
            android::IMAGE.ensure(root)?;
            android::IMAGE.name.to_owned()
        }
    };
    let device_home = root.join(USER_HOME).join("avd");
    create_dir(&device_home)?;
    let mut settings = docker::mount(root, docker::WORKSPACE).to_vec();
    settings.extend([
        "-w".to_owned(),
        docker::WORKSPACE.to_owned(),
        "-e".to_owned(),
        format!("ANDROID_USER_HOME={}/{USER_HOME}", docker::WORKSPACE),
        "-e".to_owned(),
        format!("ANDROID_AVD_HOME={}/{USER_HOME}/avd", docker::WORKSPACE),
    ]);
    ensure_avd(|program| {
        let mut command = docker();
        command
            .args(["run", "--rm"])
            .args(&settings)
            .args([&image, program]);
        command
    })?;
    // No other emulator can be using the device, so a lock is from a crashed one.
    delete_locks(&device_home.join(format!("{AVD}.avd")))?;

    let Some(kvm) = host_device_group(&image, "kvm") else {
        return unusable("the emulator needs KVM, and this machine has no /dev/kvm");
    };
    let mut run = docker();
    run.args(["run", "-d", "--name", CONTAINER, "--network", "host"])
        .args(["--security-opt", "label=disable"])
        .args(["--device", "/dev/kvm", "--group-add", &kvm])
        .args(&settings);
    let mut gpu = false;
    if !headless {
        if let Some(render) = host_device_group(&image, "dri/renderD128") {
            run.args(["--device", "/dev/dri", "--group-add", &render]);
            gpu = true;
        }
        run.args(display_settings());
    }
    tool::text(run.args([&image, "emulator"]).args(arguments(gpu)))?;
    println!("Emulator log: docker logs -f {CONTAINER}");
    Ok(())
}

fn delete_locks(device: &Path) -> Result<(), BuildError> {
    let Ok(entries) = std::fs::read_dir(device) else {
        return Ok(()); // the device has never run
    };
    for entry in entries {
        let path = entry.during("read", device)?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "lock")
        {
            // The emulator makes some locks directories.
            if path.is_dir() {
                super::remove_dir(&path)?;
            } else {
                std::fs::remove_file(&path).during("delete", &path)?;
            }
        }
    }
    Ok(())
}

/// The group that owns a device on the Docker host, which a devcontainer cannot see.
fn host_device_group(image: &str, device: &str) -> Option<String> {
    tool::answer(docker().args([
        "run",
        "--rm",
        "--mount",
        "type=bind,source=/dev,target=/hostdev,readonly",
        image,
        "stat",
        "-c",
        "%g",
        &format!("/hostdev/{device}"),
    ]))
}

/// The host's X display. A devcontainer gets it as `HOST_DISPLAY` and
/// `HOST_XAUTHORITY` from devcontainer.json.
fn display_settings() -> Vec<String> {
    let variable = |names: [&str; 2]| {
        names
            .into_iter()
            .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
    };
    let display = variable(["HOST_DISPLAY", "DISPLAY"]).unwrap_or_else(|| ":0".to_owned());
    let mut settings = vec![
        "-e".to_owned(),
        format!("DISPLAY={display}"),
        "-v".to_owned(),
        "/tmp/.X11-unix:/tmp/.X11-unix".to_owned(),
    ];
    match variable(["HOST_XAUTHORITY", "XAUTHORITY"]) {
        // `--mount` fails on a missing file, where `-v` would make a directory.
        Some(file) => settings.extend([
            "-e".to_owned(),
            "XAUTHORITY=/tmp/.Xauthority".to_owned(),
            "--mount".to_owned(),
            format!("type=bind,source={file},target=/tmp/.Xauthority,readonly"),
        ]),
        None => eprintln!("No XAUTHORITY: the window may be refused (try a headless start)"),
    }
    settings
}

fn wait_for_boot(place: Place) -> Result<(), BuildError> {
    let deadline = Instant::now() + BOOT_TIMEOUT;
    loop {
        let booted = tool::answer(&mut place.adb(["shell", "getprop", "sys.boot_completed"]));
        if booted.as_deref() == Some("1") {
            println!("Emulator booted");
            return Ok(());
        }
        if place == Place::Container && container_state().as_deref() != Some("running") {
            tool::run(docker().args(["logs", "--tail", "30", CONTAINER]))?;
            return unusable("the emulator stopped while it booted");
        }
        if Instant::now() > deadline {
            return unusable(format!(
                "the emulator did not boot in {} seconds",
                BOOT_TIMEOUT.as_secs()
            ));
        }
        sleep(Duration::from_secs(2));
    }
}

fn install_apk(root: &Path, place: Place) -> Result<(), BuildError> {
    let apk = match place {
        Place::Here => root.join(APK),
        Place::Container => Path::new(docker::WORKSPACE).join(APK),
    };
    let apk = apk.to_string_lossy();
    if !root.join(APK).is_file() {
        return unusable(format!("no {APK} (run make android)"));
    }
    let output = place
        .adb(["install", "-r", "-g", &apk])
        .output()
        .map_err(|source| BuildError::Start {
            program: "adb".to_owned(),
            source,
        })?;
    if !output.status.success() {
        let why = String::from_utf8_lossy(&output.stderr);
        if why.contains("INSTALL_FAILED_NO_MATCHING_ABIS") {
            return unusable(format!(
                "{APK} has no x86_64 library (run make android without ANDROID_ABIS)"
            ));
        }
        if !why.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE") {
            return unusable(format!("adb install failed: {}", why.trim()));
        }
        // Every new container signs debug builds with a new key.
        println!("The signature changed: installing {PACKAGE} anew, without its data");
        tool::run(&mut place.adb(["uninstall", PACKAGE]))?;
        tool::run(&mut place.adb(["install", "-g", &apk]))?;
    }
    // On a phone, the user turns the accessibility service on in Settings.
    let service = format!("{PACKAGE}/{PACKAGE}.SqyreAccessibilityService");
    for (setting, value) in [
        ("enabled_accessibility_services", service.as_str()),
        ("accessibility_enabled", "1"),
    ] {
        tool::run(&mut place.adb(["shell", "settings", "put", "secure", setting, value]))?;
    }
    wait_for_service(place)?;
    let activity = format!("{PACKAGE}/.MainActivity");
    tool::text(&mut place.adb(["shell", "am", "start", "-n", &activity]))?;
    println!("Installed and opened {PACKAGE}");
    Ok(())
}

/// Waits until Android has connected the accessibility service: the app quits when
/// it opens before that.
fn wait_for_service(place: Place) -> Result<(), BuildError> {
    let deadline = Instant::now() + SERVICE_TIMEOUT;
    loop {
        let state = tool::text(&mut place.adb(["shell", "dumpsys", "accessibility"]))?;
        if is_connected(&state) {
            return Ok(());
        }
        if Instant::now() > deadline {
            return unusable("Android did not start Sqyre's accessibility service");
        }
        sleep(Duration::from_millis(500));
    }
}

/// Whether `dumpsys accessibility` lists the service as bound, not only enabled.
fn is_connected(state: &str) -> bool {
    state
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Bound services:"))
        .any(|services| services.contains("Sqyre"))
}

fn open_view(root: &Path, place: Place) -> Result<(), BuildError> {
    let log = root.join("target/scrcpy.log");
    let (out, err) = log_file(&log)?;
    // The guest encodes in software: 1200 px holds 60 fps, full size about 45.
    spawn(
        place
            .command("scrcpy")
            .args(["--window-title=Sqyre emulator", "--no-audio"])
            .arg("--max-size=1200")
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err),
    )?;
    println!("Opened the screen (log: {})", log.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_enabled_service_is_not_connected_until_it_is_bound() {
        let enabled =
            "     Enabled services:{{com.sqyre.app/com.sqyre.app.SqyreAccessibilityService}}";
        let bound = "     Bound services:{Service[label=Sqyre, feedbackType[FEEDBACK_GENERIC]]}";
        assert!(!is_connected(&format!(
            "     Bound services:{{}}\n{enabled}"
        )));
        assert!(is_connected(&format!("{bound}\n{enabled}")));
    }
}
