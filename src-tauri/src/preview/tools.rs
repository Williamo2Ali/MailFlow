//! Locates the external tools used by previews.
//!
//! Every lookup prefers an environment override, then the folder next to the
//! executable (where Tauri bundles resources), then the usual install paths.
//! Nothing here runs a process; the callers own timeouts and arguments.

use std::path::PathBuf;

fn first_existing(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|path| path.is_file())
}

/// The folder that holds `pdfium.dll`.
pub fn pdfium_dir() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();

    if let Ok(value) = std::env::var("MAILFLOW_PDFIUM_DIR") {
        dirs.push(PathBuf::from(value));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(directory) = exe.parent() {
            dirs.push(directory.to_path_buf());
            dirs.push(directory.join("resources"));
        }
    }
    // `tauri dev` runs with the crate as the working directory, while a build
    // from the repository root finds the checked-in development copy here.
    dirs.push(PathBuf::from("resources"));
    dirs.push(PathBuf::from("src-tauri/resources"));

    dirs.into_iter().find(|dir| dir.join("pdfium.dll").is_file())
}

/// LibreOffice's headless converter, used for Word, Excel, and PowerPoint.
pub fn soffice() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(value) = std::env::var("MAILFLOW_SOFFICE") {
        candidates.push(PathBuf::from(value));
    }
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(variable) {
            candidates.push(PathBuf::from(base).join(r"LibreOffice\program\soffice.exe"));
        }
    }

    first_existing(candidates)
}

/// 7-Zip's command-line tool, used only to list archive entries.
pub fn seven_zip() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(value) = std::env::var("MAILFLOW_7Z") {
        candidates.push(PathBuf::from(value));
    }
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(variable) {
            candidates.push(PathBuf::from(base).join(r"7-Zip\7z.exe"));
        }
    }

    first_existing(candidates)
}

#[cfg(test)]
mod tests {
    use super::{pdfium_dir, seven_zip, soffice};
    use crate::preview::TempDir;
    use std::ffi::OsStr;

    /// Puts the environment back exactly as it was, even after a failed assert.
    struct Scoped(Vec<(&'static str, Option<String>)>);

    impl Scoped {
        fn set(&mut self, name: &'static str, value: impl AsRef<OsStr>) {
            self.0.push((name, std::env::var(name).ok()));
            std::env::set_var(name, value);
        }
    }

    impl Drop for Scoped {
        fn drop(&mut self) {
            for (name, value) in self.0.drain(..).rev() {
                match value {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
            }
        }
    }

    #[test]
    fn environment_overrides_win() {
        let directory = std::env::temp_dir().join(format!("mailflow-tools-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("temp folder");
        let _cleanup = TempDir(directory.clone());

        let library = directory.join("pdfium.dll");
        std::fs::write(&library, b"MZ").expect("dll");
        let executable = directory.join("fake-tool.exe");
        std::fs::write(&executable, b"MZ").expect("exe");

        let mut env = Scoped(Vec::new());
        env.set("MAILFLOW_PDFIUM_DIR", &directory);
        env.set("MAILFLOW_SOFFICE", &executable);
        env.set("MAILFLOW_7Z", &executable);

        assert_eq!(pdfium_dir(), Some(directory.clone()));
        assert_eq!(soffice(), Some(executable.clone()));
        assert_eq!(seven_zip(), Some(executable.clone()));
    }
}
