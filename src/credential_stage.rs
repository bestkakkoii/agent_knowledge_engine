//! Recoverable protected credential publication.
//!
//! A plaintext token must reach exactly one protected file, and only for a
//! credential row that committed. Per credential:
//!
//! 1. `write_stage` syncs `<root>/credential-stage/<credential_id>` holding
//!    the destination, token digest and token, then creates
//!    `<destination>.ake-partial` exclusively. The partial reserves the
//!    destination against a concurrent issue to the same path.
//! 2. The caller commits the credential row.
//! 3. `publish_stage` renames the partial into place, reads the digest back
//!    and removes the stage.
//!
//! A crash after step 2 leaves the stage, so a later `store init` or
//! `serve start` finishes publication without minting a second token. A stage
//! whose row never committed is discarded together with its partial. Creating
//! the destination only after COMMIT is not recoverable. Creating it before
//! COMMIT publishes a token that may never become valid.
//!
//! Directory entries are not synced separately. Process kill and restart are
//! covered. Power loss is not claimed.

use crate::error::{self, Result, conflict, invalid, unavailable};
use crate::hashes_and_random_ids;
use crate::platform;
use crate::record_field_checks;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const MARK: &str = "ake-credential-stage/1";
const PARTIAL_SUFFIX: &str = ".ake-partial";

// The broker owns the store exclusively. Serialize its staging filesystem
// operations so an exclusive create cannot overlap a reservation rename or
// removal, and concurrent issues cannot rewrite the stage directory ACL.
static STAGE_FILES: Mutex<()> = Mutex::new(());

fn lock_stage_files() -> MutexGuard<'static, ()> {
    // The files, not the lock, hold the recoverable state.
    STAGE_FILES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

pub struct StagedCredential {
    pub destination: PathBuf,
    pub token_hash: String,
    token: String,
}

pub fn stage_dir(root: &Path) -> PathBuf {
    root.join("credential-stage")
}

fn stage_path(root: &Path, credential_id: &str) -> Result<PathBuf> {
    record_field_checks::id(credential_id, "credential")?;
    Ok(stage_dir(root).join(credential_id))
}

fn partial_path(destination: &Path) -> Result<PathBuf> {
    let name = destination
        .file_name()
        .ok_or_else(|| invalid("credential", "output_file must name a file."))?;
    let mut partial = name.to_os_string();
    partial.push(PARTIAL_SUFFIX);
    Ok(destination.with_file_name(partial))
}

/// Stage a token and reserve its destination. Nothing is visible at the
/// destination itself until `publish_stage`.
pub fn write_stage(
    root: &Path,
    credential_id: &str,
    destination: &Path,
    token: &str,
) -> Result<()> {
    let path = stage_path(root, credential_id)?;
    if !destination.is_absolute() {
        return Err(invalid("credential", "output_file must be absolute."));
    }
    let destination_text = destination
        .to_str()
        .ok_or_else(|| invalid("credential", "output_file must be valid Unicode."))?;
    if destination_text.contains(['\n', '\r']) {
        return Err(invalid("credential", "output_file must be a single line."));
    }
    let token_hash = hashes_and_random_ids::token_hash(token)?;
    let partial = partial_path(destination)?;
    let _files = lock_stage_files();
    platform::reject_reparse(destination)?;
    if destination.exists() {
        return Err(conflict(
            "credential",
            "The credential output file already exists.",
        ));
    }
    let dir = stage_dir(root);
    platform::reject_reparse(&dir)?;
    std::fs::create_dir_all(&dir).map_err(|error| unavailable("credential", error.to_string()))?;
    platform::restrict_to_user(&dir)
        .map_err(|error| unavailable("credential", error.to_string()))?;
    let body = format!("{MARK}\n{destination_text}\n{token_hash}\n{token}\n");
    write_restricted(&path, body.as_bytes())
        .map_err(|error| unavailable("credential", error.to_string()))?;
    if let Err(error) = write_restricted(&partial, format!("{token}\n").as_bytes()) {
        // The partial belongs to another pending credential or was never
        // created. Only this stage file is ours to remove.
        let _ = std::fs::remove_file(&path);
        if error.kind() == io::ErrorKind::AlreadyExists {
            return Err(conflict(
                "credential",
                "The credential output file is reserved by a pending credential.",
            ));
        }
        return Err(unavailable("credential", error.to_string())
            .with_cause("io", format!("Reserve credential output: {error}")));
    }
    // The destination may have been created outside this broker since the
    // first check. Leave it untouched.
    if destination.exists() {
        let _ = std::fs::remove_file(&partial);
        let _ = std::fs::remove_file(&path);
        return Err(conflict(
            "credential",
            "The credential output file already exists.",
        ));
    }
    Ok(())
}

pub fn read_stage(root: &Path, credential_id: &str) -> Result<StagedCredential> {
    let path = stage_path(root, credential_id)?;
    platform::reject_reparse(&path)?;
    let text = std::fs::read_to_string(&path)
        .map_err(|error| unavailable("credential", error.to_string()))?;
    parse_stage(&text)
}

/// Credential IDs that still have a stage file, sorted.
pub fn list_ids(root: &Path) -> Result<Vec<String>> {
    let dir = stage_dir(root);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    platform::reject_reparse(&dir)?;
    let mut ids = Vec::new();
    for entry in
        std::fs::read_dir(&dir).map_err(|error| unavailable("credential", error.to_string()))?
    {
        let entry = entry.map_err(|error| unavailable("credential", error.to_string()))?;
        if !entry
            .file_type()
            .map_err(|error| unavailable("credential", error.to_string()))?
            .is_file()
        {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if record_field_checks::id(&name, "credential").is_ok() {
            ids.push(name);
        }
    }
    ids.sort();
    Ok(ids)
}

/// Remove a stage whose credential row did not commit. The partial is removed
/// only when it still holds this stage's token.
pub fn discard_stage(root: &Path, credential_id: &str) -> Result<()> {
    let _files = lock_stage_files();
    let path = stage_path(root, credential_id)?;
    if let Ok(staged) = read_stage(root, credential_id) {
        let partial = partial_path(&staged.destination)?;
        if token_digest(&partial)?.as_deref() == Some(staged.token_hash.as_str()) {
            remove_existing(&partial)?;
        }
    }
    remove_existing(&path)
}

/// Publish the staged token if the destination is absent or already matches.
/// The stage is removed only after the destination reads back the same
/// digest. A destination holding anything else is left untouched.
pub fn publish_stage(root: &Path, credential_id: &str) -> Result<PathBuf> {
    let _files = lock_stage_files();
    let path = stage_path(root, credential_id)?;
    let staged = read_stage(root, credential_id)?;
    let destination = staged.destination.clone();
    let partial = partial_path(&destination)?;
    platform::reject_reparse(&destination)?;
    if destination.exists() {
        if token_digest(&destination)?.as_deref() != Some(staged.token_hash.as_str()) {
            return Err(conflict(
                "credential",
                "The credential file exists and does not match the staged token.",
            ));
        }
        if token_digest(&partial)?.as_deref() == Some(staged.token_hash.as_str()) {
            remove_existing(&partial)?;
        }
        remove_existing(&path)?;
        return Ok(destination);
    }
    if token_digest(&partial)?.as_deref() != Some(staged.token_hash.as_str()) {
        // The reservation was lost or replaced. The stage is the durable copy.
        remove_existing(&partial)?;
        write_restricted(&partial, format!("{}\n", staged.token).as_bytes())
            .map_err(|error| unavailable("credential", error.to_string()))?;
    }
    std::fs::rename(&partial, &destination)
        .map_err(|error| unavailable("credential", error.to_string()))?;
    if token_digest(&destination)?.as_deref() != Some(staged.token_hash.as_str()) {
        return Err(error::corrupt(
            "credential",
            "Published credential digest does not match the stage.",
        ));
    }
    remove_existing(&path)?;
    Ok(destination)
}

fn parse_stage(text: &str) -> Result<StagedCredential> {
    let mut lines = text.lines();
    if lines.next().unwrap_or("") != MARK {
        return Err(invalid(
            "credential",
            "Credential stage version is not supported.",
        ));
    }
    let destination = PathBuf::from(lines.next().unwrap_or(""));
    let token_hash = lines.next().unwrap_or("").to_string();
    let token = lines.next().unwrap_or("").to_string();
    if lines.next().is_some() || destination.as_os_str().is_empty() || token.is_empty() {
        return Err(invalid("credential", "Credential stage is incomplete."));
    }
    if !destination.is_absolute() {
        return Err(invalid(
            "credential",
            "Staged output_file must be absolute.",
        ));
    }
    if hashes_and_random_ids::token_hash(&token)? != token_hash {
        return Err(error::corrupt(
            "credential",
            "Credential stage digest does not match.",
        ));
    }
    Ok(StagedCredential {
        destination,
        token_hash,
        token,
    })
}

/// Create the file exclusively and restrict it before any secret byte lands.
/// A file this call created is removed again when a later step fails.
fn write_restricted(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = platform::create_exclusive(path)?;
    let written = platform::restrict_to_user(path)
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = std::fs::remove_file(path);
    }
    written
}

fn remove_existing(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(unavailable("credential", error.to_string())),
    }
}

/// Digest of the token stored in `path`. `None` when the file is absent or
/// does not hold exactly one well-formed token.
fn token_digest(path: &Path) -> Result<Option<String>> {
    platform::reject_reparse(path)?;
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::InvalidData => return Ok(None),
        Err(error) => return Err(unavailable("credential", error.to_string())),
    };
    Ok(hashes_and_random_ids::token_hash(text.trim()).ok())
}

#[cfg(test)]
mod tests {
    use super::{
        discard_stage, list_ids, partial_path, publish_stage, read_stage, stage_dir, write_stage,
    };
    use crate::error::Code;
    use crate::hashes_and_random_ids;
    use std::path::PathBuf;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "ake-stage-{}",
                hashes_and_random_ids::random_id().expect("id")
            ));
            std::fs::create_dir_all(root.join("data")).expect("scratch");
            Self(root)
        }

        fn data(&self) -> PathBuf {
            self.0.join("data")
        }

        fn out(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn staged(scratch: &Scratch, name: &str) -> (String, String, PathBuf) {
        let id = hashes_and_random_ids::random_id().expect("id");
        let token = hashes_and_random_ids::random_token().expect("token");
        let destination = scratch.out(name);
        write_stage(&scratch.data(), &id, &destination, &token).expect("stage");
        (id, token, destination)
    }

    #[test]
    fn stage_reserves_then_publishes_once() {
        let scratch = Scratch::new();
        let (id, token, destination) = staged(&scratch, "worker.token");
        let partial = partial_path(&destination).expect("partial");
        assert!(!destination.exists(), "nothing is published before commit");
        assert!(partial.is_file());
        assert_eq!(list_ids(&scratch.data()).expect("ids"), vec![id.clone()]);
        assert_eq!(
            read_stage(&scratch.data(), &id).expect("read").destination,
            destination
        );

        assert_eq!(
            publish_stage(&scratch.data(), &id).expect("publish"),
            destination
        );
        assert_eq!(
            std::fs::read_to_string(&destination).expect("token").trim(),
            token
        );
        assert!(!partial.exists());
        assert!(list_ids(&scratch.data()).expect("ids").is_empty());
    }

    #[test]
    fn second_stage_for_the_same_destination_conflicts() {
        let scratch = Scratch::new();
        let (first, _, destination) = staged(&scratch, "shared.token");
        let other = hashes_and_random_ids::random_id().expect("id");
        let token = hashes_and_random_ids::random_token().expect("token");
        let error = write_stage(&scratch.data(), &other, &destination, &token)
            .expect_err("reserved destination");
        assert_eq!(error.code, Code::Conflict);
        assert_eq!(list_ids(&scratch.data()).expect("ids"), vec![first.clone()]);

        publish_stage(&scratch.data(), &first).expect("publish");
        let error = write_stage(&scratch.data(), &other, &destination, &token)
            .expect_err("published destination");
        assert_eq!(error.code, Code::Conflict);
        assert!(list_ids(&scratch.data()).expect("ids").is_empty());
    }

    #[test]
    fn discard_removes_stage_and_own_partial_only() {
        let scratch = Scratch::new();
        let (id, _, destination) = staged(&scratch, "never.token");
        let partial = partial_path(&destination).expect("partial");
        discard_stage(&scratch.data(), &id).expect("discard");
        assert!(!partial.exists());
        assert!(!destination.exists());
        assert!(list_ids(&scratch.data()).expect("ids").is_empty());

        let (id, _, destination) = staged(&scratch, "foreign.token");
        let partial = partial_path(&destination).expect("partial");
        let foreign = hashes_and_random_ids::random_token().expect("token");
        std::fs::write(&partial, format!("{foreign}\n")).expect("replace partial");
        discard_stage(&scratch.data(), &id).expect("discard");
        assert_eq!(
            std::fs::read_to_string(&partial).expect("partial").trim(),
            foreign
        );
    }

    #[test]
    fn publish_recovers_a_lost_partial_and_is_idempotent() {
        let scratch = Scratch::new();
        let (id, token, destination) = staged(&scratch, "lost.token");
        std::fs::remove_file(partial_path(&destination).expect("partial")).expect("lose partial");
        publish_stage(&scratch.data(), &id).expect("publish from the stage copy");
        assert_eq!(
            std::fs::read_to_string(&destination).expect("token").trim(),
            token
        );

        // Crash after rename but before the stage was removed.
        let stage_file = stage_dir(&scratch.data()).join(&id);
        let digest = hashes_and_random_ids::token_hash(&token).expect("digest");
        std::fs::write(
            &stage_file,
            format!(
                "ake-credential-stage/1\n{}\n{digest}\n{token}\n",
                destination.display()
            ),
        )
        .expect("restore stage");
        publish_stage(&scratch.data(), &id).expect("publish again");
        assert!(list_ids(&scratch.data()).expect("ids").is_empty());
        assert_eq!(
            std::fs::read_to_string(&destination).expect("token").trim(),
            token
        );
    }

    #[test]
    fn publish_keeps_a_different_destination_and_the_stage() {
        let scratch = Scratch::new();
        let (id, _, destination) = staged(&scratch, "taken.token");
        let foreign = hashes_and_random_ids::random_token().expect("token");
        std::fs::write(&destination, format!("{foreign}\n")).expect("occupy destination");
        let error = publish_stage(&scratch.data(), &id).expect_err("occupied destination");
        assert_eq!(error.code, Code::Conflict);
        assert_eq!(
            std::fs::read_to_string(&destination).expect("token").trim(),
            foreign
        );
        assert_eq!(list_ids(&scratch.data()).expect("ids"), vec![id]);
    }

    #[test]
    fn tampered_stage_is_rejected() {
        let scratch = Scratch::new();
        let (id, _, destination) = staged(&scratch, "tampered.token");
        let stage_file = stage_dir(&scratch.data()).join(&id);
        let other = hashes_and_random_ids::random_token().expect("token");
        let digest = hashes_and_random_ids::token_hash(&other).expect("digest");
        let forged = hashes_and_random_ids::random_token().expect("token");
        std::fs::write(
            &stage_file,
            format!(
                "ake-credential-stage/1\n{}\n{digest}\n{forged}\n",
                destination.display()
            ),
        )
        .expect("tamper");
        let error = read_stage(&scratch.data(), &id).err().expect("tampered");
        assert_eq!(error.code, Code::CorruptData);
        assert!(publish_stage(&scratch.data(), &id).is_err());
        assert!(!destination.exists());
    }
}
