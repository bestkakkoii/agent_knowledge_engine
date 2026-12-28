//! Failure rendering for the response contract: codes, trace ids, exits.

use ake::json::{self, Value};
use std::process::{Command, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ake")
}

fn run(args: &[&str], trace: Option<&str>, env_trace: Option<&str>) -> (i32, String, String) {
    let mut command = Command::new(bin());
    command
        .args(args)
        .env_remove("TRACE_ID")
        .env_remove("AKE_CONFIG_PATH");
    if let Some(trace) = trace {
        command.args(["--trace-id", trace]);
    }
    if let Some(trace) = env_trace {
        command.env("TRACE_ID", trace);
    }
    let output = command.output().expect("run ake");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn envelope(stdout: &str) -> Value {
    json::parse(stdout.trim().as_bytes()).unwrap_or_else(|_| panic!("stdout: {stdout}"))
}

#[test]
fn unknown_environment_names_fail_before_dispatch_without_disclosing_values() {
    for name in [
        "AKE_CONFIG",
        "AKE_FAULT",
        "AKE_BROKER_STARTUP_REPORT",
        "AKE_UNKNOWN",
    ] {
        let output = Command::new(bin())
            .arg("capabilities")
            .env(name, "private-value")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(
            envelope(&stdout).get("code").and_then(Value::as_str),
            Some("ake.cli.unknown_environment_variable")
        );
        for expected in [
            name,
            "AKE_CONFIG_PATH",
            "AKE_BROKER_STARTUP_REPORT_ID",
            "AKE_TEST_INJECT_FAULT",
        ] {
            assert!(stdout.contains(expected), "{stdout}");
        }
        assert!(!stdout.contains("private-value"));
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn an_unknown_command_is_a_usage_envelope() {
    let (code, stdout, stderr) = run(&["nosuch"], None, None);
    assert_eq!(code, 2, "{stdout} {stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    let value = envelope(&stdout);
    assert_eq!(value.get("ok").and_then(Value::as_bool), Some(false));
    assert_eq!(
        value.get("code").and_then(Value::as_str),
        Some("ake.cli.command_not_recognized")
    );
    assert_eq!(value.get("op").and_then(Value::as_str), Some("cli"));
    let trace = value
        .get("trace_id")
        .and_then(Value::as_str)
        .expect("trace");
    assert_eq!(trace.len(), 32);
    assert!(trace.bytes().all(|byte| byte.is_ascii_hexdigit()));
}

#[test]
fn a_trace_id_is_kept_and_a_malformed_one_is_replaced() {
    let id = "0123456789abcdef0123456789abcdef";
    let (code, stdout, stderr) = run(&["nosuch"], Some(id), None);
    assert_eq!(code, 2, "{stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    assert_eq!(
        envelope(&stdout).get("trace_id").and_then(Value::as_str),
        Some(id)
    );

    let (code, stdout, stderr) = run(&["nosuch"], Some("not-a-trace"), None);
    assert_eq!(code, 2, "{stdout} {stderr}");
    assert!(stderr.contains("ake.trace.replaced"), "{stderr}");
    let value = envelope(&stdout);
    let trace = value
        .get("trace_id")
        .and_then(Value::as_str)
        .expect("trace");
    assert_eq!(trace.len(), 32);
    assert_ne!(trace, "not-a-trace");
}

#[test]
fn trace_id_from_the_environment_is_used() {
    let id = "abcdefabcdefabcdefabcdefabcdefab";
    let (code, stdout, _) = run(&["nosuch"], None, Some(id));
    assert_eq!(code, 2);
    assert_eq!(
        envelope(&stdout).get("trace_id").and_then(Value::as_str),
        Some(id)
    );
    let (code, stdout, stderr) = run(&["nosuch"], None, Some("BAD"));
    assert_eq!(code, 2, "{stdout}");
    assert!(stderr.contains("ake.trace.replaced"), "{stderr}");
    assert_ne!(
        envelope(&stdout).get("trace_id").and_then(Value::as_str),
        Some("BAD")
    );
}

#[test]
fn an_agent_flag_failure_is_stderr_unless_json_is_asked() {
    let (code, stdout, stderr) = run(&["recall", "--nope"], None, None);
    assert_eq!(code, 2, "{stdout} {stderr}");
    assert!(stdout.is_empty(), "{stdout}");
    assert!(
        stderr.contains("error code=ake.cli.flag_unknown"),
        "{stderr}"
    );
    assert!(stderr.contains("trace_id="), "{stderr}");
    assert!(stderr.contains("op=cli"), "{stderr}");
    assert!(stderr.contains("Unknown flag"), "{stderr}");

    let (code, stdout, stderr) = run(&["recall", "--json", "--nope"], None, None);
    assert_eq!(code, 2, "{stdout} {stderr}");
    assert!(stderr.is_empty(), "{stderr}");
    let value = envelope(&stdout);
    assert_eq!(
        value.get("code").and_then(Value::as_str),
        Some("ake.cli.flag_unknown")
    );
    assert_eq!(value.get("ok").and_then(Value::as_bool), Some(false));
}

#[test]
fn a_hook_failure_stays_on_stderr_and_exits_zero() {
    let mut command = Command::new(bin());
    command
        .arg("harness-hook")
        .env_remove("TRACE_ID")
        .env_remove("AKE_CONFIG_PATH")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = command.output().expect("hook");
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error code=ake."), "{stderr}");
    assert!(stderr.contains("trace_id="), "{stderr}");
    assert!(
        output.stdout.is_empty(),
        "a hook failure must not replace the harness stdout"
    );
}
