//! Runs terminal commands for the model with a time limit and an output cap.
//!
//! Commands run with the user's own permissions and are not confined to the working folder,
//! which is why they always need approval outside "Full access" mode.

use crate::util;
use anyhow::{Context, Result};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_util::sync::CancellationToken;

const MAX_CAPTURE: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Exited(i32),
    TimedOut,
    Cancelled,
}

#[derive(Debug)]
pub struct CommandOutput {
    pub ending: Ending,
    pub output: String,
}

fn shell_command(command: &str) -> tokio::process::Command {
    #[cfg(windows)]
    {
        let mut cmd = util::hidden_command("powershell.exe");
        // The command travels in an environment variable so quoting can't mangle it.
        const RUNNER: &str =
            "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $ProgressPreference='SilentlyContinue'; \
            & ([ScriptBlock]::Create($env:OPCODA_COMMAND)); \
            if ($LASTEXITCODE) { exit $LASTEXITCODE } elseif (-not $?) { exit 1 }";
        cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", RUNNER])
            .env("OPCODA_COMMAND", command);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = util::hidden_command("sh");
        cmd.args(["-c", command]).process_group(0);
        cmd
    }
}

/// Stop the command and everything it started.
async fn kill_tree(pid: u32) {
    #[cfg(windows)]
    let mut killer = {
        let mut k = util::hidden_command("taskkill");
        k.args(["/T", "/F", "/PID", &pid.to_string()]);
        k
    };
    #[cfg(not(windows))]
    let mut killer = {
        let mut k = util::hidden_command("kill");
        k.args(["-KILL", "--", &format!("-{pid}")]);
        k
    };
    let _ = killer.stdout(Stdio::null()).stderr(Stdio::null()).status().await;
}

async fn collect(mut reader: impl AsyncRead + Unpin, into: Arc<Mutex<Vec<u8>>>) {
    let mut chunk = [0u8; 4096];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let mut buf = into.lock().unwrap_or_else(|e| e.into_inner());
                buf.extend_from_slice(&chunk[..n]);
                // Keep the newest output if a command is very chatty.
                if buf.len() > MAX_CAPTURE {
                    let cut = buf.len() - MAX_CAPTURE / 2;
                    buf.drain(..cut);
                }
            }
        }
    }
}

pub async fn run(command: &str, cwd: &Path, timeout: Duration, cancel: &CancellationToken) -> Result<CommandOutput> {
    let mut child = shell_command(command)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("starting the shell")?;
    let pid = child.id();
    let buffer = Arc::new(Mutex::new(Vec::new()));
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        readers.push(tokio::spawn(collect(out, buffer.clone())));
    }
    if let Some(err) = child.stderr.take() {
        readers.push(tokio::spawn(collect(err, buffer.clone())));
    }

    let ending = tokio::select! {
        status = child.wait() => Ending::Exited(status.context("waiting for the command")?.code().unwrap_or(-1)),
        _ = tokio::time::sleep(timeout) => Ending::TimedOut,
        _ = cancel.cancelled() => Ending::Cancelled,
    };
    if !matches!(ending, Ending::Exited(_)) {
        if let Some(pid) = pid {
            kill_tree(pid).await;
        }
        let _ = child.kill().await;
    }
    // A background process can keep the pipes open, so don't wait for them forever.
    for mut reader in readers {
        if tokio::time::timeout(Duration::from_secs(2), &mut reader).await.is_err() {
            reader.abort();
        }
    }
    let bytes = buffer.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let output = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    Ok(CommandOutput {
        ending,
        output: util::truncate_middle(output.trim_end(), 12_000),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn captures_output_quotes_and_exit_codes() {
        let dir = tempfile::tempdir().unwrap();
        let cancel = CancellationToken::new();
        #[cfg(windows)]
        let (ok, bad) = (r#"Write-Output "it's ""quoted"" héllo""#, "cmd /c exit 3");
        #[cfg(not(windows))]
        let (ok, bad) = (r#"echo "it's \"quoted\" héllo""#, "exit 3");
        let r = run(ok, dir.path(), Duration::from_secs(30), &cancel).await.unwrap();
        assert_eq!(r.ending, Ending::Exited(0), "{}", r.output);
        assert_eq!(r.output, "it's \"quoted\" héllo");
        let r = run(bad, dir.path(), Duration::from_secs(30), &cancel).await.unwrap();
        assert_eq!(r.ending, Ending::Exited(3));
    }

    #[tokio::test]
    async fn stops_slow_commands() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let slow = "Start-Sleep -Seconds 30";
        #[cfg(not(windows))]
        let slow = "sleep 30";
        let started = std::time::Instant::now();
        let r = run(slow, dir.path(), Duration::from_secs(2), &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(r.ending, Ending::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(15));
    }
}
