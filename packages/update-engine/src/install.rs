//! Replacing the running launcher with a downloaded installer.
//!
//! - **Windows**: the NSIS installer runs by itself, with only a progress bar, over the installed copy.
//! - **macOS**: the `.app` inside the `.dmg` takes the place of this one.
//! - **Linux**: the AppImage file is swapped. Packages (`.deb`) belong to the system's package manager.
//!
//! On macOS and Linux the new version is copied next to the old one and then renamed over it, so an interrupted
//! update leaves a launcher that still works.

use crate::UpdateResult;
use std::path::{Path, PathBuf};

/// How this copy of the launcher was installed, when it is one the launcher can replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installation {
    /// Installed by the NSIS installer.
    Setup,
    /// The `.app` bundle this launcher runs from.
    MacApp(PathBuf),
    /// The `.AppImage` file this launcher runs from.
    AppImage(PathBuf),
}

impl Installation {
    /// `None` for a development build, a portable copy or a `.deb`: those are updated by hand.
    pub fn current() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        if cfg!(windows) {
            is_nsis_install(&exe).then_some(Self::Setup)
        } else if cfg!(target_os = "macos") {
            mac_bundle(&exe).map(Self::MacApp)
        } else {
            // Set by the AppImage runtime to the file the user opened.
            let path = PathBuf::from(std::env::var_os("APPIMAGE")?);
            path.is_file().then_some(Self::AppImage(path))
        }
    }

    pub fn platform(&self) -> &'static str {
        match self {
            Self::Setup => "windows",
            Self::MacApp(_) => "macos",
            Self::AppImage(_) => "linux",
        }
    }

    /// Kind of installer it needs, as in [`crate::ReleaseFile::kind`].
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::MacApp(_) => "dmg",
            Self::AppImage(_) => "appimage",
        }
    }

    /// File name for the downloaded installer (Windows only runs it with its extension).
    pub fn installer_name(&self, version: &str) -> String {
        let extension = match self {
            Self::Setup => "exe",
            Self::MacApp(_) => "dmg",
            Self::AppImage(_) => "AppImage",
        };
        format!("TakumiLauncher-{version}.{extension}")
    }

    /// Install `installer`, already verified. Afterwards the launcher must quit at once on Windows (the
    /// installer is waiting to replace it, and opens the new version) and restart itself elsewhere.
    pub fn install(&self, installer: &Path) -> UpdateResult<()> {
        match self {
            Self::Setup => run_setup(installer),
            Self::MacApp(app) => replace_app(installer, app),
            Self::AppImage(current) => replace_file(installer, current),
        }
    }
}

/// The installer leaves its uninstaller next to the program.
fn is_nsis_install(exe: &Path) -> bool {
    exe.with_file_name("uninstall.exe").is_file()
}

/// `/Applications/X.app` for `/Applications/X.app/Contents/MacOS/X`. Not when it runs from the mounted `.dmg` or
/// from the read-only copy macOS makes of a quarantined app: there is nothing to replace there.
fn mac_bundle(exe: &Path) -> Option<PathBuf> {
    let app = exe.ancestors().nth(3)?;
    let read_only = app.starts_with("/Volumes") || app.components().any(|part| part.as_os_str() == "AppTranslocation");
    (app.extension().is_some_and(|extension| extension == "app") && !read_only).then(|| app.to_path_buf())
}

fn run_setup(installer: &Path) -> UpdateResult<()> {
    // /P: progress bar only, no questions. /R: open the launcher when done. /NS: do not bring back shortcuts
    // the player deleted (existing ones keep working).
    std::process::Command::new(installer)
        .args(["/P", "/R", "/NS"])
        .spawn()?;
    Ok(())
}

/// Swap `current` for a copy of `new`, keeping its permissions.
fn replace_file(new: &Path, current: &Path) -> UpdateResult<()> {
    let staged = sibling(current, "new");
    let result = std::fs::copy(new, &staged)
        .and_then(|_| std::fs::set_permissions(&staged, std::fs::metadata(current)?.permissions()))
        .and_then(|_| std::fs::OpenOptions::new().write(true).open(&staged)?.sync_all())
        .and_then(|_| std::fs::rename(&staged, current));
    if result.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    Ok(result?)
}

/// Swap the bundle `app` for the one inside `dmg`.
fn replace_app(dmg: &Path, app: &Path) -> UpdateResult<()> {
    let mount = dmg.with_extension("mount");
    std::fs::create_dir_all(&mount)?;
    run("hdiutil", |command| {
        command
            .args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"])
            .arg(&mount)
            .arg(dmg)
    })?;
    let staged = sibling(app, "new");
    let copied = find_app(&mount).and_then(|source| {
        remove_dir(&staged)?;
        // Keeps the signature, links and attributes of the bundle.
        run("ditto", |command| command.arg(source).arg(&staged))
    });
    let _ = run("hdiutil", |command| command.args(["detach", "-force"]).arg(&mount));
    let _ = std::fs::remove_dir(&mount);

    let result = copied.and_then(|_| swap_dir(&staged, app));
    if result.is_err() {
        let _ = remove_dir(&staged);
    }
    result
}

/// Rename `new` to `current`, putting the old one back if that fails.
fn swap_dir(new: &Path, current: &Path) -> UpdateResult<()> {
    let old = sibling(current, "old");
    remove_dir(&old)?;
    std::fs::rename(current, &old)?;
    if let Err(error) = std::fs::rename(new, current) {
        std::fs::rename(&old, current)?;
        return Err(error.into());
    }
    let _ = remove_dir(&old);
    Ok(())
}

fn remove_dir(path: &Path) -> UpdateResult<()> {
    match std::fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn find_app(folder: &Path) -> UpdateResult<PathBuf> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "app") {
            return Ok(path);
        }
    }
    Err(crate::UpdateError::Install("el .dmg no contiene la aplicación".into()))
}

/// `.<name>.<suffix>` in the same folder, so the final rename stays on one disk.
fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{suffix}"))
}

fn run(
    program: &str,
    arguments: impl FnOnce(&mut std::process::Command) -> &mut std::process::Command,
) -> UpdateResult<()> {
    let output = arguments(&mut std::process::Command::new(program)).output()?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    Err(crate::UpdateError::Install(format!("{program}: {}", error.trim())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("takumi-update-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_development_build_is_not_replaced() {
        assert_eq!(Installation::current(), None);
    }

    #[test]
    fn recognises_the_installed_copy() {
        let dir = temp("nsis");
        let exe = dir.join("TakumiLauncher.exe");
        assert!(!is_nsis_install(&exe));
        fs::write(dir.join("uninstall.exe"), "").unwrap();
        assert!(is_nsis_install(&exe));
        fs::remove_dir_all(&dir).unwrap();

        let app = |path: &str| mac_bundle(Path::new(path));
        assert_eq!(
            app("/Applications/TakumiLauncher.app/Contents/MacOS/TakumiLauncher"),
            Some("/Applications/TakumiLauncher.app".into())
        );
        assert_eq!(app("/Volumes/TakumiLauncher/TakumiLauncher.app/Contents/MacOS/T"), None);
        assert_eq!(
            app("/private/var/folders/x/AppTranslocation/1/d/T.app/Contents/MacOS/T"),
            None
        );
        assert_eq!(app("/Users/a/target/debug/TakumiLauncher"), None);
    }

    #[test]
    fn replaces_the_appimage_keeping_its_permissions() {
        let dir = temp("appimage");
        let (new, current) = (dir.join("download"), dir.join("Takumi.AppImage"));
        fs::write(&new, "new").unwrap();
        fs::write(&current, "old").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&current, fs::Permissions::from_mode(0o755)).unwrap();
        }
        replace_file(&new, &current).unwrap();
        assert_eq!(fs::read_to_string(&current).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&current).unwrap().permissions().mode() & 0o777, 0o755);
        }
        assert_eq!(names(&dir), ["Takumi.AppImage", "download"]);

        // A failed update leaves the old one in place.
        assert!(replace_file(&dir.join("missing"), &current).is_err());
        assert_eq!(fs::read_to_string(&current).unwrap(), "new");
        assert_eq!(names(&dir), ["Takumi.AppImage", "download"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn swaps_a_bundle_or_keeps_the_old_one() {
        let dir = temp("swap");
        let (new, current) = (dir.join(".T.app.new"), dir.join("T.app"));
        for (path, text) in [(&new, "new"), (&current, "old")] {
            fs::create_dir_all(path).unwrap();
            fs::write(path.join("file"), text).unwrap();
        }
        swap_dir(&new, &current).unwrap();
        assert_eq!(fs::read_to_string(current.join("file")).unwrap(), "new");
        assert_eq!(names(&dir), ["T.app"]);

        assert!(swap_dir(&new, &current).is_err());
        assert_eq!(fs::read_to_string(current.join("file")).unwrap(), "new");
        assert_eq!(names(&dir), ["T.app"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// With a real disk image: runs in CI on macOS.
    #[cfg(target_os = "macos")]
    #[test]
    fn replaces_the_app_from_a_dmg() {
        let dir = temp("dmg");
        let (source, installed) = (dir.join("source/T.app"), dir.join("Applications/T.app"));
        for (path, text) in [(&source, "new"), (&installed, "old")] {
            fs::create_dir_all(path.join("Contents/MacOS")).unwrap();
            fs::write(path.join("Contents/MacOS/T"), text).unwrap();
        }
        let dmg = dir.join("TakumiLauncher-9.9.9.dmg");
        run("hdiutil", |command| {
            command
                .args(["create", "-fs", "HFS+", "-volname", "T", "-srcfolder"])
                .arg(dir.join("source"))
                .arg(&dmg)
        })
        .unwrap();
        replace_app(&dmg, &installed).unwrap();
        assert_eq!(fs::read_to_string(installed.join("Contents/MacOS/T")).unwrap(), "new");
        assert_eq!(names(&dir.join("Applications")), ["T.app"]);
        assert!(!dmg.with_extension("mount").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
