fn main() {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output();
    let sha = match output {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            let sha = text.trim();
            if sha.len() == 40 && sha.chars().all(|ch| ch.is_ascii_hexdigit()) {
                sha.to_string()
            } else {
                panic!("git rev-parse HEAD returned an unexpected commit id");
            }
        }
        Ok(output) => panic!(
            "git rev-parse HEAD failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ),
        Err(error) => panic!("git rev-parse HEAD could not start: {error}"),
    };
    println!("cargo:rustc-env=AKE_BUILD_COMMIT={sha}");
    println!("cargo:rerun-if-changed=build.rs");
}
