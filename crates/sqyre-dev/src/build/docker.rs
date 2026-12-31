//! Containers, on the Docker daemon a devcontainer shares with its host.

use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};
use sqyre_update::sha256_hex;

use super::{tool, BuildError};
use crate::files::read;

/// Where every container, a devcontainer included, has the checkout.
pub(super) const WORKSPACE: &str = "/workspace";

/// The label with the hash of the Dockerfile an image was built from.
const SOURCES: &str = "sqyre.dockerfile-sha256";

pub(super) fn docker() -> Command {
    Command::new("docker")
}

/// The path the daemon knows `path` by. A devcontainer's `/workspace` is the
/// host's `LOCAL_WORKSPACE_FOLDER`, which devcontainer.json sets.
pub(crate) fn host_path(path: &Path) -> PathBuf {
    on_host(
        path,
        crate::env::var_os("LOCAL_WORKSPACE_FOLDER").as_deref(),
    )
}

fn on_host(path: &Path, workspace: Option<&std::ffi::OsStr>) -> PathBuf {
    match (workspace, path.strip_prefix(WORKSPACE)) {
        (Some(host), Ok(inside)) => Path::new(host).join(inside),
        _ => path.to_path_buf(),
    }
}

/// `-v` mounting `path` as `inside`. SELinux hosts need the shared `z` label.
pub(super) fn mount(path: &Path, inside: &str) -> [String; 2] {
    let path = host_path(path);
    ["-v".to_owned(), format!("{}:{inside}:z", path.display())]
}

/// `docker run` in the checkout, as the user running this, removed when done.
pub(super) fn run_in_checkout(root: &Path) -> Result<Command, BuildError> {
    let user = tool::text(Command::new("id").arg("-u"))?;
    let group = tool::text(Command::new("id").arg("-g"))?;
    let mut command = docker();
    command
        .args(["run", "--rm", "-u", &format!("{user}:{group}")])
        .args(mount(root, WORKSPACE))
        .args(["-w", WORKSPACE]);
    Ok(command)
}

#[derive(Debug)]
pub(super) struct Image<'a> {
    pub(super) name: &'a str,
    /// The directory with its Dockerfile, which copies nothing in.
    pub(super) context: &'a str,
    pub(super) stage: Option<&'a str>,
}

impl Image<'_> {
    /// Builds the image, unless it was built from this same Dockerfile.
    pub(super) fn ensure(&self, root: &Path) -> Result<(), BuildError> {
        let context = root.join(self.context);
        let dockerfile = read(&context.join("Dockerfile"))?;
        let sources = sha256_hex(Sha256::new_with_prefix(dockerfile));
        let built_from = tool::answer(docker().args([
            "image",
            "inspect",
            "-f",
            &format!("{{{{index .Config.Labels \"{SOURCES}\"}}}}"),
            self.name,
        ]));
        if built_from.as_ref() == Some(&sources) {
            return Ok(());
        }
        println!("Building the image {} from {}", self.name, self.context);
        let mut build = docker();
        build.args(["build", "-t", self.name]);
        build.args(["--label", &format!("{SOURCES}={sources}")]);
        if let Some(stage) = self.stage {
            build.args(["--target", stage]);
        }
        tool::run(build.arg(context))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn a_devcontainer_path_is_mapped_to_the_host() {
        let host = Some(OsStr::new("/home/me/Sqyre"));
        for (path, expected) in [
            ("/workspace", "/home/me/Sqyre"),
            ("/workspace/target", "/home/me/Sqyre/target"),
            ("/tmp/x", "/tmp/x"),
        ] {
            assert_eq!(on_host(Path::new(path), host), Path::new(expected));
        }
        assert_eq!(
            on_host(Path::new("/workspace"), None),
            Path::new("/workspace")
        );
    }
}
