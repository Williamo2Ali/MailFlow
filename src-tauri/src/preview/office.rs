//! Word, Excel, and PowerPoint previews.
//!
//! LibreOffice converts the document to PDF in a private temp folder, then the
//! PDF path in `preview::pdf` renders the pages. The sender's file name never
//! reaches a path, an argument, or a shell: the input is always `input.<ext>`.
//! Macros stay disabled by LibreOffice's default security settings.

use std::{
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

use super::{safe_extension, tools, TempDir};
use crate::error::AppError;

// One LibreOffice profile cannot convert two documents at the same time.
static CONVERT_LOCK: Mutex<()> = Mutex::new(());
const TIMEOUT: Duration = Duration::from_secs(90);

/// Converts one document to PDF bytes. Blocking: call from `spawn_blocking`.
pub fn to_pdf(extension: &str, bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    let extension = safe_extension(extension)?;

    let soffice = tools::soffice().ok_or_else(|| {
        AppError::Config("LibreOffice was not found. Install it or set MAILFLOW_SOFFICE.".into())
    })?;

    let _guard = CONVERT_LOCK.lock()?;

    // The profile is shared by every conversion so LibreOffice initializes it
    // once; each document still gets its own disposable folder.
    let root = std::env::temp_dir().join("mailflow-preview");
    let profile = root.join("lo-profile");
    std::fs::create_dir_all(&profile)?;
    let profile_url = url::Url::from_directory_path(&profile)
        .map_err(|_| AppError::State("The temporary profile path is not valid.".into()))?;

    let job = root.join(format!("{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&job)?;
    let _cleanup = TempDir(job.clone());

    let input = job.join(format!("input.{extension}"));
    std::fs::write(&input, bytes)?;

    let mut command = Command::new(soffice);
    command
        .arg("--headless")
        .arg("--norestore")
        .arg("--nolockcheck")
        .arg("--nodefault")
        .arg("--nologo")
        .arg(format!("-env:UserInstallation={profile_url}"))
        .arg("--convert-to")
        .arg("pdf")
        .arg("--outdir")
        .arg(&job)
        .arg(&input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window appears while the background app converts.
        command.creation_flags(0x0800_0000);
    }

    let mut child = command.spawn().map_err(|error| {
        AppError::State(format!("LibreOffice could not start: {error}"))
    })?;

    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_status)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::State(
                        "LibreOffice took too long to convert this document (90 seconds).".into(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(AppError::Io(error)),
        }
    }

    let output = job.join("input.pdf");
    std::fs::read(&output).map_err(|_| {
        AppError::State("LibreOffice could not convert this document to PDF.".into())
    })
}
