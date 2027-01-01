//! Optional installation of the running release. Never edit the user's shell profile.
use anyhow::{ensure, Context, Result};
use std::{env, fs, io, path::Path};
use tempfile::NamedTempFile;

pub fn current(directory: &Path) -> Result<()> {
    ensure!(
        !directory.as_os_str().is_empty(),
        "Choose an installation directory"
    );
    let source = env::current_exe()?;
    fs::create_dir_all(directory)
        .with_context(|| format!("Cannot create {}", directory.display()))?;
    let directory = directory.canonicalize()?;
    let dest = directory.join(format!("airforcode{}", env::consts::EXE_SUFFIX));
    copy_executable(&source, &dest)?;
    eprintln!("Installed {}", dest.display());
    if !env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .any(|p| p.canonicalize().is_ok_and(|p| p == directory))
    {
        eprintln!(
            "Add {} to PATH to use airforcode from other folders.",
            directory.display()
        );
    }
    Ok(())
}

fn copy_executable(source: &Path, dest: &Path) -> Result<()> {
    if let Ok(metadata) = fs::symlink_metadata(dest) {
        ensure!(
            is_executable(&metadata)
                && metadata.len() == source.metadata()?.len()
                && fs::read(source)? == fs::read(dest)?,
            "Refusing to replace {}. Choose a different --install-dir.",
            dest.display()
        );
        return Ok(());
    }
    // Stage in the same directory so a competing installation cannot be overwritten.
    let mut staged = NamedTempFile::new_in(dest.parent().context("Missing install directory")?)?;
    io::copy(&mut fs::File::open(source)?, &mut staged)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staged
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
    }
    staged
        .persist_noclobber(dest)
        .with_context(|| format!("Cannot install {}", dest.display()))?;
    Ok(())
}

fn is_executable(metadata: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o100 != 0
    }
    #[cfg(not(unix))]
    metadata.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeat_installation_preserves_other_files() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("release");
        let dest = root.path().join("airforcode");
        fs::write(&source, "first").unwrap();
        copy_executable(&source, &dest).unwrap();
        copy_executable(&source, &dest).unwrap();
        fs::write(&source, "second").unwrap();
        assert!(copy_executable(&source, &dest).is_err());
        assert_eq!(fs::read(dest).unwrap(), b"first");
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links_in_place_of_a_binary() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("original");
        let dest = root.path().join("airforcode");
        fs::write(&source, "other command").unwrap();
        std::os::unix::fs::symlink(&source, &dest).unwrap();
        assert!(copy_executable(&source, &dest).is_err());
        assert!(dest.is_symlink());
    }
}
