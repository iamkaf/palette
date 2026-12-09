use crate::{PackRoot, Result};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// TeaKit's wrapper script. It downloads and caches the pinned TeaKit runner.
#[cfg(not(windows))]
const TEAKITW: (&str, &str) = ("teakitw", include_str!("teakitw"));
#[cfg(windows)]
const TEAKITW: (&str, &str) = ("teakitw.bat", include_str!("teakitw.bat"));

/// Writes the wrapper into `build/chalk/` and returns a command that runs it from the
/// repository root.
pub fn command(root: &PackRoot) -> Result<Command> {
    let path = wrapper(root)?;
    let mut command = Command::new(path);
    command.current_dir(root.dir());
    Ok(command)
}

fn wrapper(root: &PackRoot) -> Result<PathBuf> {
    let dir = root.build_dir();
    fs::create_dir_all(&dir)?;
    let (name, script) = TEAKITW;
    let path = dir.join(name);
    fs::write(&path, script)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(path)
}

/// Installs the `@teakit/test` types and writes `build/chalk/tsconfig.json`, which the
/// typecheck and editors (through `tests/tsconfig.json`) read. Returns its path.
fn install_types(root: &PackRoot) -> Result<PathBuf> {
    run(
        command(root)?
            .arg("install-sdk")
            .arg("--target-dir")
            .arg(root.build_dir().join(SDK_DIR)),
        "installing the TeaKit SDK",
    )?;
    write_tsconfig(root)
}

/// Where `install-sdk` puts the types and its own tsconfig, relative to the build directory.
const SDK_DIR: &str = "sdk";

/// Extends the tsconfig `install-sdk` writes, so tests get TeaKit's compiler options,
/// including the `lib` and `types` that keep blocked host globals out, and checks only
/// this pack's tests.
fn write_tsconfig(root: &PackRoot) -> Result<PathBuf> {
    let tsconfig = serde_json::json!({
        "extends": format!("./{SDK_DIR}/tsconfig.json"),
        "include": [root.tests_dir().join("*.test.ts")]
    });
    let path = root.build_dir().join("tsconfig.json");
    fs::create_dir_all(root.build_dir())?;
    fs::write(&path, serde_json::to_string_pretty(&tsconfig)?)?;
    Ok(path)
}

/// Installs the types and typechecks every test file.
pub fn typecheck(root: &PackRoot) -> Result<()> {
    let tsconfig = install_types(root)?;
    run(
        command(root)?
            .arg("typecheck")
            .arg("--no-sync-sdk")
            .arg("--tsconfig")
            .arg(&tsconfig)
            .arg("--timeout")
            .arg("120"),
        "typechecking the tests",
    )
}

fn run(command: &mut Command, action: &str) -> Result<()> {
    let status = command
        .status()
        .map_err(|error| format!("{action}: {error}"))?;
    if !status.success() {
        return Err(format!("{action} failed ({status})").into());
    }
    Ok(())
}

/// Every `*.test.ts` file in `tests/`, sorted.
pub fn test_files(root: &PackRoot) -> Result<Vec<PathBuf>> {
    let dir = root.tests_dir();
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut tests: Vec<PathBuf> = fs::read_dir(&dir)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.to_string_lossy().ends_with(".test.ts"))
        .collect();
    tests.sort();
    Ok(tests)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tsconfig_extends_the_one_install_sdk_writes() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = PackRoot::at(dir.path()).expect("root");

        let path = write_tsconfig(&root).expect("tsconfig");

        let tsconfig: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
        let extends = tsconfig["extends"].as_str().expect("extends");
        assert_eq!(
            path.parent().expect("dir").join(extends),
            root.build_dir().join(SDK_DIR).join("tsconfig.json"),
        );
        assert_eq!(
            tsconfig["include"],
            serde_json::json!([root.tests_dir().join("*.test.ts")])
        );
    }
}
