#[cfg(unix)]
mod tests {
    use assert_cmd::cargo::cargo_bin;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn sigint_cleans_runtime_files_and_stops_the_loop() {
        let temp = tempdir().expect("temp dir");
        let script_path = temp.path().join("fake-opencode.sh");
        fs::write(
            &script_path,
            "#!/bin/sh\ntrap 'exit 0' INT TERM\nprintf 'Running bash\\n'\nwhile :; do sleep 1; done\n",
        )
        .expect("write script");
        let mut permissions = fs::metadata(&script_path).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script_path, permissions).expect("chmod script");

        let ralph_dir = temp.path().join(".ralph");
        fs::create_dir_all(&ralph_dir).expect("create .ralph");
        fs::write(
            ralph_dir.join("ralph-questions.json"),
            "[{\"question\":\"seeded\",\"timestamp\":\"2026-03-17T07:45:18.155Z\"}]\n",
        )
        .expect("seed questions");

        let child = Command::new(cargo_bin("ralph-rs"))
            .current_dir(temp.path())
            .arg("wait for sigint")
            .arg("--max-iterations")
            .arg("1")
            .env("RALPH_OPENCODE_BINARY", &script_path)
            .env("RALPH_HEARTBEAT_INTERVAL_MS", "100")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn ralph");

        thread::sleep(Duration::from_millis(700));
        let pid = child.id().to_string();
        let status = Command::new("kill")
            .args(["-INT", pid.as_str()])
            .status()
            .expect("send sigint");
        assert!(status.success());

        let output = child.wait_with_output().expect("wait for ralph");
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        assert!(output.status.success());
        assert!(combined.contains("Gracefully stopping Ralph loop..."));
        assert!(combined.contains("Loop cancelled."));
        assert!(combined.contains("working..."));
        assert!(!ralph_dir.join("ralph-loop.state.json").exists());
        assert!(!ralph_dir.join("ralph-questions.json").exists());
    }
}
