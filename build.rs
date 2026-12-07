/// The commit the executable was built from, or `unknown` when the source is
/// not a git checkout: an archive of the source must still build.
fn main() {
    let sha = git(&["rev-parse", "HEAD"])
        .filter(|sha| sha.len() == 40 && sha.chars().all(|ch| ch.is_ascii_hexdigit()))
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=AKE_BUILD_COMMIT={sha}");
    println!("cargo:rerun-if-changed=build.rs");
    // A commit moves the branch, not HEAD, so both are watched, wherever
    // this checkout keeps them: a worktree keeps its HEAD apart from the
    // refs. A branch whose ref is packed gets a loose file only at its next
    // commit, which no watch named; the reflog of HEAD grows on every
    // commit, checkout and reset. A path that does not exist would rebuild
    // every time, so only existing ones are named.
    let mut watched = vec![
        "HEAD".to_string(),
        "logs/HEAD".to_string(),
        "packed-refs".to_string(),
    ];
    watched.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for name in watched {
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
