/// The commit the executable was built from, or `unknown` when the source is
/// not a git checkout: an archive of the source must still build.
fn main() {
    let sha = git(&["rev-parse", "HEAD"])
        .filter(|sha| sha.len() == 40 && sha.chars().all(|ch| ch.is_ascii_hexdigit()))
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=ENGINE_BUILD_COMMIT={sha}");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        let manifest = "src/ake.manifest";
        println!("cargo:rerun-if-changed={manifest}");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        let root = std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo package directory");
        let manifest = std::path::PathBuf::from(root).join(manifest);
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
    let mut git_paths_that_track_head_commit = vec![
        "HEAD".to_string(),
        "logs/HEAD".to_string(),
        "packed-refs".to_string(),
    ];
    git_paths_that_track_head_commit.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for name in git_paths_that_track_head_commit {
        if let Some(path) = git(&["rev-parse", "--git-path", &name])
            && std::path::Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}

fn git(arguments: &[&str]) -> Option<String> {
    std::process::Command::new("git")
        .args(arguments)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|text| !text.is_empty())
}
