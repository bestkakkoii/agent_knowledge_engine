#![cfg(all(windows, target_env = "msvc"))]

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn probe(mode: &str) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SW_HIDE: u16 = 0;
    let output = Command::new("python")
        .args([
            "-B",
            "tests/console_probe.py",
            mode,
            env!("CARGO_BIN_EXE_ake"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .show_window(SW_HIDE)
        .stdin(Stdio::null())
        .output()
        .expect("launch hidden Windows console probe");
    if output.status.code() == Some(77) {
        std::io::stderr()
            .write_all(&output.stderr)
            .expect("skip reason");
        return;
    }
    assert!(
        output.status.success(),
        "{mode}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn no_console_is_allocated_for_a_piped_hook() {
    probe("detached");
}

#[test]
fn a_console_shell_waits_for_ake_and_receives_output() {
    probe("shell");
}
