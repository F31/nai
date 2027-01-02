//! Shared isolated avatar process environment. No credentials or proxy inherited.
use super::worker::Config;
use nai_contracts::workbench::WorkbenchError as Error;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
pub(crate) fn command(
    config: &Config,
    config_path: &Path,
    token: &[u8],
    log: &Path,
) -> Result<Command, Error> {
    let home = config.temp_dir.join("home");
    let matplotlib = config.temp_dir.join("matplotlib");
    for directory in [&home, &matplotlib] {
        std::fs::create_dir_all(directory).map_err(|_| Error::IoFailed)?;
    }
    let (executable, entry) = config.backend.isolated_worker();
    // A stale or externally supplied config may still carry `\\?\` verbatim
    // paths; strip them at the process boundary too so the interpreter, its
    // entry script, PYTHONPATH, config file and cwd stay plain for native
    // toolchains spawned by the worker.
    let executable = PathBuf::from(external_path(executable));
    let entry = PathBuf::from(external_path(entry));
    let config_path = PathBuf::from(external_path(config_path));
    let upstream_dir = PathBuf::from(external_path(&config.upstream_dir));
    let mut command = Command::new(&executable);
    command.env_clear();
    // Explicit native compiler environment for the Windows maintenance
    // profile. Credentials/proxy/user variables remain absent.
    for name in [
        "SystemRoot",
        "WINDIR",
        "PATH",
        "INCLUDE",
        "LIB",
        "LIBPATH",
        "CUDA_PATH",
        "CUDA_HOME",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let paths = std::env::join_paths(
        config
            .dependency_dirs
            .iter()
            .map(|p| external_path(p))
            .chain(std::iter::once(external_path(&upstream_dir))),
    )
    .map_err(|_| Error::InvalidArgument)?;
    command
        .env("PYTHONPATH", paths)
        .env("PYTHONUTF8", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("PYTHONFAULTHANDLER", "1")
        .env("USE_TF", "0")
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        // External toolchains (MSVC via Triton/torch extensions) reject the
        // `\\?\` verbatim prefix that data-root canonicalization produces:
        // cl.exe fails with C1083 on `\\?\...` source paths. The safety checks
        // already ran inside DataRoot resolution, so the exported form is a
        // plain path.
        .env("TEMP", external_path(&config.temp_dir))
        .env("TMP", external_path(&config.temp_dir))
        .env("USERPROFILE", external_path(&home))
        .env("HOME", external_path(&home))
        .env("MPLCONFIGDIR", external_path(&matplotlib))
        .env("MPLBACKEND", "Agg")
        .env(
            "HF_HOME",
            external_path(&config.temp_dir.join("huggingface")),
        )
        .env("TORCH_HOME", external_path(&config.temp_dir.join("torch")))
        .env(
            "TRITON_CACHE_DIR",
            external_path(&config.temp_dir.join("triton")),
        )
        .env(
            "CUDA_CACHE_PATH",
            external_path(&config.temp_dir.join("cuda")),
        )
        .env(
            "TORCHINDUCTOR_CACHE_DIR",
            external_path(&config.temp_dir.join("inductor")),
        )
        .env(
            "TORCH_EXTENSIONS_DIR",
            external_path(&config.temp_dir.join("extensions")),
        )
        .env(
            "NAI_AVATAR_TOKEN",
            token.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        )
        .arg(&entry)
        .arg("--config")
        .arg(&config_path)
        .current_dir(&upstream_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(std::fs::File::create_new(log).map_err(|_| Error::IoFailed)?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    Ok(command)
}

/// Strip the Windows verbatim prefix for values exported to child processes.
#[cfg(windows)]
fn external_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = value.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        value.into_owned()
    }
}

#[cfg(not(windows))]
fn external_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn external_path_strips_verbatim_prefixes() {
        assert_eq!(
            external_path(Path::new(r"\\?\C:\data\avatar-temp")),
            r"C:\data\avatar-temp"
        );
        assert_eq!(
            external_path(Path::new(r"\\?\UNC\host\share\temp")),
            r"\\host\share\temp"
        );
        assert_eq!(external_path(Path::new(r"C:\plain\path")), r"C:\plain\path");
    }
}
