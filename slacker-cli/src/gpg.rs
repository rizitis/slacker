//! GPG support, shelling out to the system `gpg`. We keep a private keyring
//! under the state dir so we never touch the user's keyring.
//!
//! Trust model (this is the security anchor of the whole package manager):
//! a repo serves its own GPG-KEY, so importing it proves nothing on its own —
//! a malicious or MITM'd repo would simply serve its own key and signature.
//! We therefore PIN the key fingerprint per repo on first import (trust on
//! first use) and show it to the user to verify out of band. Every later
//! verification requires the signature to come from that exact pinned
//! fingerprint, and a key that changes is refused. This binds signer→repo and
//! defeats both repo-supplied-key forgery (after the pin) and cross-repo
//! signature reuse (a key pinned for one repo cannot validate another).

use crate::config::Repo;
use crate::download;
use crate::repo;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const GPG_KEY_FILE: &str = "GPG-KEY";

/// The GnuPG binary to use. Slackware 15.0 ships GnuPG 1.4 as `gpg` (which lacks
/// `--import-options show-only` and other 2.x features we rely on), while GnuPG
/// 2.x is available there as `gpg2`. Prefer `gpg2` when present, otherwise fall
/// back to `gpg`. Detected once and cached for the life of the process. This
/// matters for upgrade-dist too: a 15.0 system starts on GnuPG 1.4, so all key
/// handling must keep working there.
fn gpg_bin() -> &'static str {
    static BIN: OnceLock<&'static str> = OnceLock::new();
    BIN.get_or_init(|| if gpg2_present() { "gpg2" } else { "gpg" })
}

fn gpg2_present() -> bool {
    Command::new("gpg2")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Pull 40-hex key fingerprints out of gpg `--with-colons` output (`fpr:` records).
fn parse_fpr_colons(text: &str) -> Vec<String> {
    let mut fprs: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("fpr:") {
            // fpr:::::::::<FINGERPRINT>:
            let fpr = rest.trim_matches(':').to_uppercase();
            if fpr.len() == 40 && fpr.chars().all(|c| c.is_ascii_hexdigit()) && !fprs.contains(&fpr) {
                fprs.push(fpr);
            }
        }
    }
    fprs
}

/// The fingerprints of the primary keys only: the `fpr:` record that follows
/// each `pub:` record (a subkey's `fpr:` follows its `sub:` record).
fn parse_primary_fpr_colons(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut after_pub = false;
    for line in text.lines() {
        if line.starts_with("pub:") {
            after_pub = true;
        } else if let Some(rest) = line.strip_prefix("fpr:") {
            if after_pub {
                let fpr = rest.trim_matches(':').to_uppercase();
                if fpr.len() == 40 && fpr.chars().all(|c| c.is_ascii_hexdigit()) && !out.contains(&fpr) {
                    out.push(fpr);
                }
            }
            after_pub = false;
        } else if line.starts_with("sub:") {
            after_pub = false;
        }
    }
    out
}

/// Check the primary keys of a fetched GPG-KEY against the repo's `key=`:
/// every primary key in the file must be one the user gave. None when it
/// matches (or no `key=` is set), else the message to refuse with.
fn key_mismatch(repo_name: &str, given: &[String], primaries: &[String]) -> Option<String> {
    if given.is_empty() {
        return None;
    }
    if !primaries.is_empty() && primaries.iter().all(|p| given.contains(p)) {
        return None;
    }
    Some(format!(
        "the GPG key served by repo '{repo_name}' does not match its key=.\n  \
         key=:    {}\n  offered: {}\n\
         Refusing — nothing was pinned or imported. Check the fingerprint the repo's\n\
         publisher gives and fix key= in the repos file if it is wrong.",
        given.join(", "),
        if primaries.is_empty() { "(no primary key found)".to_string() } else { primaries.join(", ") },
    ))
}

fn keyring_dir(state_root: &Path) -> PathBuf {
    state_root.join("gpg")
}

/// Where the pinned fingerprint(s) for a repo are stored.
fn pin_path(state_root: &Path, repo_name: &str) -> PathBuf {
    keyring_dir(state_root).join(format!("{repo_name}.fpr"))
}

fn read_pin(state_root: &Path, repo_name: &str) -> Vec<String> {
    match std::fs::read_to_string(pin_path(state_root, repo_name)) {
        Ok(s) => s
            .lines()
            .map(|l| l.trim().to_uppercase())
            .filter(|l| l.len() == 40 && l.chars().all(|c| c.is_ascii_hexdigit()))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Outcome of verifying a repo's checksums signature against the pinned key.
#[derive(Clone)]
pub enum Verify {
    /// No signature file present (repo doesn't ship one).
    NoSignature,
    /// Verified good against the pinned key; carries the signer's name.
    Good(String),
    /// A signature is present but HOSTILE: a bad signature, or one made by a key
    /// that is not the pinned key (key-substitution). Always fatal.
    Tampered(String),
    /// A signature is present but cannot be checked (no public key, or no pin).
    /// Not necessarily hostile — under a best-effort policy we fall back to md5.
    Unverifiable(String),
}

/// Outcome of importing/pinning a repo's key.
pub enum ImportOutcome {
    /// First contact: this fingerprint was just pinned (user should verify it).
    NewlyPinned(String),
    /// The fetched key matches the already-pinned fingerprint.
    AlreadyTrusted,
    /// The repo serves another key than the pinned one, and it is one the
    /// repos line's `key=` names: the pin was replaced. (old, new)
    Replaced(String, String),
}

/// A repo's GPG-KEY, downloaded into the keyring dir but not imported yet,
/// with the fingerprints it holds.
pub struct FetchedKey {
    path: PathBuf,
    /// Every fingerprint, subkeys included: what a pin records.
    pub all: Vec<String>,
    /// The primary keys only: what `key=` is compared with.
    pub primaries: Vec<String>,
}

/// Download a repo's GPG-KEY and read its fingerprints, importing nothing.
pub fn fetch_key(repo_: &Repo, state_root: &Path) -> Result<FetchedKey, String> {
    fetch_key_into(repo_, &keyring_dir(state_root))
}

/// The same, into `dir` (the keyring dir, or a scratch dir for --dry-run).
pub fn fetch_key_into(repo_: &Repo, dir: &Path) -> Result<FetchedKey, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    set_mode_700(dir);
    // GPG-KEY lives alongside the packages: at the repo URL for a normal repo,
    // but at the distribution ROOT (the download base) for a `subtree` repo.
    let url = repo_.join_download_url(GPG_KEY_FILE);
    // Cap the key download — a key is tiny; anything huge is hostile.
    let key = download::get_bytes_capped(&url, 1 << 20).map_err(|e| format!("fetch {url}: {e}"))?;
    let path = dir.join(format!("{}-GPG-KEY", repo_.name));
    std::fs::write(&path, &key).map_err(|e| format!("write key: {e}"))?;
    let (all, primaries) = fingerprints_in_keyfile(dir, &path)?;
    Ok(FetchedKey { path, all, primaries })
}

/// Import a fetched key into the private keyring and make it the repo's pin,
/// replacing any earlier one.
pub fn pin_key(repo_: &Repo, state_root: &Path, k: &FetchedKey) -> Result<(), String> {
    import_file(repo_, state_root, k)?;
    write_pin(repo_, state_root, k)
}

fn import_file(repo_: &Repo, state_root: &Path, k: &FetchedKey) -> Result<(), String> {
    let dir = keyring_dir(state_root);
    let out = Command::new(gpg_bin())
        .args(["--homedir", &dir.to_string_lossy(), "--batch", "--import"])
        .arg(&k.path)
        .output()
        .map_err(|e| format!("failed to run {}: {e}", gpg_bin()))?;
    if !out.status.success() {
        return Err(format!("gpg --import failed for repo '{}'", repo_.name));
    }
    Ok(())
}

fn write_pin(repo_: &Repo, state_root: &Path, k: &FetchedKey) -> Result<(), String> {
    let pin = pin_path(state_root, &repo_.name);
    std::fs::write(&pin, format!("{}\n", k.all.join("\n"))).map_err(|e| format!("write {}: {e}", pin.display()))
}

/// Drop a repo's pin and the copy of its GPG-KEY. The key itself stays in
/// the keyring (another repo may share it); it is only ever accepted through
/// a pin.
pub fn forget_key(state_root: &Path, repo_name: &str) {
    let _ = std::fs::remove_file(pin_path(state_root, repo_name));
    let _ = std::fs::remove_file(keyring_dir(state_root).join(format!("{repo_name}-GPG-KEY")));
}

/// The fingerprints pinned for a repo (empty when none).
pub fn pinned(state_root: &Path, repo_name: &str) -> Vec<String> {
    read_pin(state_root, repo_name)
}

/// Does `key=` refuse this fetched key? The message to show when it does.
pub fn key_refuses(repo_: &Repo, k: &FetchedKey) -> Option<String> {
    key_mismatch(&repo_.name, &repo_.key, &k.primaries)
}

/// Why importing/pinning a key failed.
pub enum ImportError {
    /// The repo now serves a DIFFERENT key than the one pinned — possible
    /// compromise/spoof. Always treated as hostile.
    KeyChanged(String),
    /// The repo serves a key whose primary fingerprint is not one the user
    /// gave with `key=`. Treated like KeyChanged.
    KeyMismatch(String),
    /// Anything else (key not served, unreadable, gpg error). Not by itself
    /// proof of tampering.
    Other(String),
}

impl ImportError {
    pub fn message(&self) -> &str {
        match self {
            ImportError::KeyChanged(m) | ImportError::KeyMismatch(m) | ImportError::Other(m) => m,
        }
    }
}

/// Read the fingerprint(s) contained in a key file WITHOUT importing it, using
/// gpg's show-only mode. Reliable even if the key is already in the keyring.
fn fingerprints_in_keyfile(dir: &Path, key_path: &Path) -> Result<(Vec<String>, Vec<String>), String> {
    let bin = gpg_bin();
    // Preferred path (GnuPG 2.x): list the keys in the file without importing.
    let out = Command::new(bin)
        .args(["--homedir", &dir.to_string_lossy(), "--batch", "--with-colons"])
        .args(["--import-options", "show-only", "--import"])
        .arg(key_path)
        .output()
        .map_err(|e| format!("failed to run {bin}: {e}"))?;
    let mut fprs = parse_fpr_colons(&String::from_utf8_lossy(&out.stdout));
    let mut primaries = parse_primary_fpr_colons(&String::from_utf8_lossy(&out.stdout));

    // Fallback for GnuPG 1.4 (no `--import-options show-only`): read the
    // fingerprint directly with `--with-fingerprint`, which 1.x and 2.x both
    // accept and which also does not import the key.
    if fprs.is_empty() {
        let out = Command::new(bin)
            .args(["--homedir", &dir.to_string_lossy(), "--batch", "--with-colons", "--with-fingerprint"])
            .arg(key_path)
            .output()
            .map_err(|e| format!("failed to run {bin}: {e}"))?;
        fprs = parse_fpr_colons(&String::from_utf8_lossy(&out.stdout));
        primaries = parse_primary_fpr_colons(&String::from_utf8_lossy(&out.stdout));
    }

    if fprs.is_empty() {
        return Err("no usable public key found in the repo's GPG-KEY".into());
    }
    Ok((fprs, primaries))
}

/// Download the repo's GPG-KEY, read its fingerprint, and pin it (trust on
/// first use). The key is also imported into our private keyring so gpg can
/// later verify signatures with it. fail-closed: if a pin already exists and
/// the fetched key's fingerprint differs, this is refused as a possible attack.
pub fn import_key(repo_: &Repo, state_root: &Path) -> Result<ImportOutcome, ImportError> {
    let k = fetch_key(repo_, state_root).map_err(ImportError::Other)?;

    // A key= on the repos line is checked before the pin and before anything
    // is imported, on first contact and on every later update.
    if let Some(m) = key_refuses(repo_, &k) {
        return Err(ImportError::KeyMismatch(m));
    }

    let pinned = read_pin(state_root, &repo_.name);

    // If we already pinned a fingerprint, the fetched key MUST match it, unless
    // the user named the new key with key= (checked just above): then the pin
    // follows key=, which is how a repo with key= changes keys.
    let replaced = !pinned.is_empty() && pinned != k.all;
    if replaced && repo_.key.is_empty() {
        return Err(ImportError::KeyChanged(format!(
            "the GPG key for repo '{}' CHANGED.\n  pinned:  {}\n  offered: {}\n\
             Refusing — this can mean the repo was compromised or is being spoofed.\n\
             If the publisher announced a new key, check its fingerprint, then run\n  \
             slacker trust-repo {}\n\
             which shows both keys and asks before pinning the new one.",
            repo_.name,
            pinned.join(", "),
            k.all.join(", "),
            repo_.name,
        )));
    }

    // Import the key into the keyring for real (idempotent; gpg merges).
    import_file(repo_, state_root, &k).map_err(ImportError::Other)?;
    if pinned.is_empty() {
        // Trust on first use: record the pin.
        let _ = std::fs::write(pin_path(state_root, &repo_.name), format!("{}\n", k.all.join("\n")));
    } else if replaced {
        write_pin(repo_, state_root, &k).map_err(ImportError::Other)?;
    }

    if replaced {
        Ok(ImportOutcome::Replaced(pinned.join(", "), k.all.join(", ")))
    } else if pinned.is_empty() {
        Ok(ImportOutcome::NewlyPinned(k.all.join(", ")))
    } else {
        Ok(ImportOutcome::AlreadyTrusted)
    }
}

/// Pull the VALIDSIG key fingerprints out of gpg's --status-fd output.
fn validsig_fprs(status: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in status
        .lines()
        .filter_map(|l| l.strip_prefix("[GNUPG:] VALIDSIG "))
        .flat_map(|rest| rest.split_whitespace())
        .map(|t| t.to_uppercase())
        .filter(|t| t.len() == 40 && t.chars().all(|c| c.is_ascii_hexdigit()))
    {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Run `gpg --verify sig data` and interpret the result against the repo's
/// pinned fingerprint. Shared by both checksum and per-package verification.
///
/// fail-closed: a BAD signature, a missing public key, a signature from a key
/// that is NOT the pinned one, or the absence of a pin entirely, all return
/// Err. A signature file that is simply not present returns Ok(NoSignature) so
/// the caller may fall back (e.g. to md5) when policy allows.
fn verify_against_pin(
    repo_: &Repo,
    state_root: &Path,
    data: &Path,
    sig: &Path,
    what: &str,
) -> Result<Verify, String> {
    if !sig.exists() {
        return Ok(Verify::NoSignature);
    }
    let dir = keyring_dir(state_root);
    let out = Command::new(gpg_bin())
        .args(["--homedir", &dir.to_string_lossy(), "--batch", "--status-fd", "1", "--verify"])
        .arg(sig)
        .arg(data)
        .output()
        .map_err(|e| format!("failed to run {}: {e}", gpg_bin()))?;
    let status = String::from_utf8_lossy(&out.stdout);

    if status.lines().any(|l| l.starts_with("[GNUPG:] BADSIG")) {
        return Ok(Verify::Tampered(format!(
            "BAD GPG signature for {what} (repo '{}')",
            repo_.name
        )));
    }
    if status.lines().any(|l| l.starts_with("[GNUPG:] NO_PUBKEY")) {
        return Ok(Verify::Unverifiable(format!(
            "no public key for repo '{}' — run `slacker update gpg`",
            repo_.name
        )));
    }
    // A signature made by the pinned key that gpg no longer accepts because
    // the key expired or was revoked: say so, it is not a passing glitch.
    let expired = status.lines().any(|l| l.starts_with("[GNUPG:] EXPKEYSIG"));
    let revoked = status.lines().any(|l| l.starts_with("[GNUPG:] REVKEYSIG"));
    if expired || revoked {
        return Ok(Verify::Unverifiable(if revoked {
            format!(
                "{what} of repo '{}' is signed by a key that has been REVOKED; the publisher \
                 has to move to a new key (then `slacker trust-repo {}`)",
                repo_.name, repo_.name
            )
        } else {
            format!(
                "{what} of repo '{}' is signed by a key that has EXPIRED; once the publisher \
                 extends it, the next update takes the renewed GPG-KEY",
                repo_.name
            )
        }));
    }
    let good = status.lines().any(|l| l.starts_with("[GNUPG:] GOODSIG"));
    if !good {
        return Ok(Verify::Unverifiable(format!(
            "could not verify GPG signature for {what} (repo '{}')",
            repo_.name
        )));
    }

    // GOODSIG alone is not enough: the signing key must be the PINNED key.
    let pinned = read_pin(state_root, &repo_.name);
    if pinned.is_empty() {
        return Ok(Verify::Unverifiable(format!(
            "repo '{}' has a signature but no pinned key yet — run `slacker update gpg`",
            repo_.name
        )));
    }
    let signers = validsig_fprs(&status);
    if !signers.iter().any(|s| pinned.contains(s)) {
        return Ok(Verify::Tampered(format!(
            "signature for {what} (repo '{}') is from an UNPINNED key (got {}, pinned {}) — \
             possible key-substitution attack",
            repo_.name,
            if signers.is_empty() { "unknown".into() } else { signers.join(", ") },
            pinned.join(", "),
        )));
    }

    let signer = status
        .lines()
        .find_map(|l| l.strip_prefix("[GNUPG:] GOODSIG "))
        .and_then(|rest| rest.split_once(' ').map(|x| x.1))
        .map(|s| s.to_string())
        .unwrap_or_else(|| repo_.name.clone());
    Ok(Verify::Good(signer))
}

/// Verify CHECKSUMS.md5 against CHECKSUMS.md5.asc using the pinned key.
pub fn verify_checksums(repo_: &Repo, cache_root: &Path, state_root: &Path) -> Result<Verify, String> {
    let sig = repo::meta_path(repo_, cache_root, repo::CHECKSUMS_ASC);
    let data = repo::meta_path(repo_, cache_root, repo::CHECKSUMS);
    verify_against_pin(repo_, state_root, &data, &sig, "CHECKSUMS.md5")
}

/// Verify each checksums list a repo has in the cache against its signature:
/// CHECKSUMS.md5 (whenever it is there, and always when there is no
/// CHECKSUMS.sha512, so a repo with neither is reported as before) and
/// CHECKSUMS.sha512 when it is there. One entry per list, in that order.
pub fn verify_lists(repo_: &Repo, cache_root: &Path, state_root: &Path) -> Vec<(&'static str, Result<Verify, String>)> {
    let has = |f: &str| repo::meta_path(repo_, cache_root, f).exists();
    let mut out = Vec::new();
    if has(repo::CHECKSUMS) || !has(repo::CHECKSUMS_SHA512) {
        out.push((repo::CHECKSUMS, verify_checksums(repo_, cache_root, state_root)));
    }
    if has(repo::CHECKSUMS_SHA512) {
        let sig = repo::meta_path(repo_, cache_root, repo::CHECKSUMS_SHA512_ASC);
        let data = repo::meta_path(repo_, cache_root, repo::CHECKSUMS_SHA512);
        out.push((repo::CHECKSUMS_SHA512, verify_against_pin(repo_, state_root, &data, &sig, "CHECKSUMS.sha512")));
    }
    out
}

/// One verdict for a repo's lists. With one list, its own. With two: an error
/// or a bad signature in either wins; else good if one verifies (the other is
/// returned to be dropped, with why); else the first one's.
pub fn combine_lists(
    results: Vec<(&'static str, Result<Verify, String>)>,
) -> (Result<Verify, String>, Vec<(&'static str, String)>) {
    if results.len() == 1 {
        return (results.into_iter().next().unwrap().1, Vec::new());
    }
    if let Some((_, e)) = results.iter().find(|(_, r)| r.is_err()) {
        return (e.clone(), Vec::new());
    }
    if let Some((_, Ok(Verify::Tampered(m)))) = results.iter().find(|(_, r)| matches!(r, Ok(Verify::Tampered(_)))) {
        return (Ok(Verify::Tampered(m.clone())), Vec::new());
    }
    let good = results.iter().find_map(|(_, r)| match r {
        Ok(Verify::Good(s)) => Some(s.clone()),
        _ => None,
    });
    match good {
        Some(signer) => {
            let dropped = results
                .into_iter()
                .filter_map(|(f, r)| match r {
                    Ok(Verify::NoSignature) => Some((f, "not signed".to_string())),
                    Ok(Verify::Unverifiable(m)) => Some((f, m)),
                    _ => None,
                })
                .collect();
            (Ok(Verify::Good(signer)), dropped)
        }
        None => (results.into_iter().next().unwrap().1, Vec::new()),
    }
}

/// Verify an arbitrary file against a detached `.asc` using the pinned key.
pub fn verify_detached(
    repo_: &Repo,
    state_root: &Path,
    data: &Path,
    sig: &Path,
) -> Result<Verify, String> {
    let what = data.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    verify_against_pin(repo_, state_root, data, sig, &what)
}

#[cfg(unix)]
fn set_mode_700(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn set_mode_700(_dir: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const B: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
    const S: &str = "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC";

    fn colons(keys: &[(&str, &[&str])]) -> String {
        let mut t = String::new();
        for (p, subs) in keys {
            t.push_str(&format!("pub:-:4096:1:X:1::::::scESC::::::23::0:\nfpr:::::::::{p}:\nuid:::::::::Someone:\n"));
            for s in *subs {
                t.push_str(&format!("sub:-:4096:1:Y:1::::::e::::::23:\nfpr:::::::::{s}:\n"));
            }
        }
        t
    }

    #[test]
    fn primary_fingerprints_leave_subkeys_out() {
        let t = colons(&[(A, &[S]), (B, &[])]);
        assert_eq!(parse_primary_fpr_colons(&t), vec![A.to_string(), B.to_string()]);
        assert_eq!(parse_fpr_colons(&t), vec![A.to_string(), S.to_string(), B.to_string()]);
    }

    #[test]
    fn key_flag_must_name_every_primary_key_served() {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // No key= set: nothing is checked (trust on first use, as before).
        assert!(key_mismatch("r", &[], &v(&[A])).is_none());
        // The served primary key is the one given (subkeys are not compared).
        assert!(key_mismatch("r", &v(&[A]), &v(&[A])).is_none());
        // Another key, or an extra key slipped in next to the right one, is refused.
        assert!(key_mismatch("r", &v(&[A]), &v(&[B])).is_some());
        assert!(key_mismatch("r", &v(&[A]), &v(&[A, B])).is_some());
        assert!(key_mismatch("r", &v(&[A, B]), &v(&[A, B])).is_none());
        // A file with no primary key never matches.
        assert!(key_mismatch("r", &v(&[A]), &[]).is_some());
    }
}

/// Tests that run the real `gpg` against keys made for the test, in scratch
/// directories, with `file://` repos. Skipped (they pass, saying so) when no
/// gpg can be run.
#[cfg(test)]
mod gpg_tool_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static N: AtomicUsize = AtomicUsize::new(0);

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            for h in ["pub", "state/gpg"] {
                let _ = Command::new("gpgconf")
                    .args(["--homedir", &self.0.join(h).to_string_lossy(), "--kill", "all"])
                    .output();
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch() -> Option<Scratch> {
        if Command::new(gpg_bin()).arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
            eprintln!("gpg not available: test skipped");
            return None;
        }
        let d = std::env::temp_dir().join(format!(
            "slacker-gpg-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&d);
        for sub in ["pub", "state", "repo"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        set_mode_700(&d.join("pub"));
        Some(Scratch(d))
    }

    fn gpg(home: &Path, args: &[&str]) -> std::process::Output {
        Command::new(gpg_bin())
            .args(["--homedir", &home.to_string_lossy(), "--batch", "--yes", "--passphrase", ""])
            .args(args)
            .output()
            .unwrap()
    }

    /// Make a publisher key; returns its primary fingerprint.
    fn make_key(s: &Scratch, who: &str, expire: &str) -> String {
        let home = s.0.join("pub");
        let uid = format!("{who} <{who}@test>");
        let o = gpg(&home, &["--quick-gen-key", &uid, "default", "default", expire]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let o = gpg(&home, &["--with-colons", "--list-keys", &format!("{who}@test")]);
        parse_primary_fpr_colons(&String::from_utf8_lossy(&o.stdout))[0].clone()
    }

    /// Serve `who`'s key as the repo's GPG-KEY.
    fn serve_key(s: &Scratch, who: &[&str]) {
        let home = s.0.join("pub");
        let mut args = vec!["--armor", "--export"];
        let ids: Vec<String> = who.iter().map(|w| format!("{w}@test")).collect();
        args.extend(ids.iter().map(String::as_str));
        let o = gpg(&home, &args);
        std::fs::write(s.0.join("repo/GPG-KEY"), o.stdout).unwrap();
    }

    /// Write CHECKSUMS.md5 and sign it with `who` (None: no signature).
    fn sign_list(s: &Scratch, who: Option<&str>) {
        let list = s.0.join("repo/CHECKSUMS.md5");
        std::fs::write(&list, "d41d8cd98f00b204e9800998ecf8427e  ./PACKAGES.TXT\n").unwrap();
        let asc = s.0.join("repo/CHECKSUMS.md5.asc");
        let _ = std::fs::remove_file(&asc);
        if let Some(w) = who {
            let home = s.0.join("pub");
            let o = gpg(
                &home,
                &["--local-user", &format!("{w}@test"), "--armor", "--detach-sign", "-o", &asc.to_string_lossy(), &list.to_string_lossy()],
            );
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        }
    }

    fn repo(s: &Scratch, key: &[&str]) -> Repo {
        Repo {
            name: "t".into(),
            url: format!("file://{}", s.0.join("repo").display()),
            priority: 50,
            official: false,
            immutable: false,
            subtree: false,
            verify: None,
            credentials: None,
            insecure: false,
            dep: false,
            key: key.iter().map(|k| k.to_string()).collect(),
        }
    }

    fn state(s: &Scratch) -> PathBuf {
        s.0.join("state")
    }

    fn verify(s: &Scratch, r: &Repo) -> Verify {
        let d = s.0.join("repo");
        verify_against_pin(r, &state(s), &d.join("CHECKSUMS.md5"), &d.join("CHECKSUMS.md5.asc"), "CHECKSUMS.md5")
            .unwrap()
    }

    #[test]
    fn first_contact_pins_and_a_changed_key_is_refused() {
        let Some(s) = scratch() else { return };
        let a = make_key(&s, "a", "never");
        make_key(&s, "b", "never");
        serve_key(&s, &["a"]);
        let r = repo(&s, &[]);
        assert!(matches!(import_key(&r, &state(&s)), Ok(ImportOutcome::NewlyPinned(_))));
        assert_eq!(pinned(&state(&s), "t")[0], a);
        assert!(matches!(import_key(&r, &state(&s)), Ok(ImportOutcome::AlreadyTrusted)));
        serve_key(&s, &["b"]);
        assert!(matches!(import_key(&r, &state(&s)), Err(ImportError::KeyChanged(_))));
        assert_eq!(pinned(&state(&s), "t")[0], a, "a changed key never replaces the pin");
    }

    #[test]
    fn key_flag_refuses_another_key_and_pins_nothing() {
        let Some(s) = scratch() else { return };
        let a = make_key(&s, "a", "never");
        make_key(&s, "b", "never");
        serve_key(&s, &["b"]);
        let r = repo(&s, &[&a]);
        assert!(matches!(import_key(&r, &state(&s)), Err(ImportError::KeyMismatch(_))));
        assert!(pinned(&state(&s), "t").is_empty());
        // The right key and a stranger next to it is refused too.
        serve_key(&s, &["a", "b"]);
        assert!(matches!(import_key(&r, &state(&s)), Err(ImportError::KeyMismatch(_))));
        serve_key(&s, &["a"]);
        assert!(matches!(import_key(&r, &state(&s)), Ok(ImportOutcome::NewlyPinned(_))));
    }

    #[test]
    fn key_flag_moves_the_pin_to_the_new_key_it_names() {
        let Some(s) = scratch() else { return };
        let a = make_key(&s, "a", "never");
        let b = make_key(&s, "b", "never");
        serve_key(&s, &["a"]);
        import_key(&repo(&s, &[]), &state(&s)).ok().unwrap();
        // During the change both are listed; the old one still passes.
        let r = repo(&s, &[&a, &b]);
        assert!(matches!(import_key(&r, &state(&s)), Ok(ImportOutcome::AlreadyTrusted)));
        serve_key(&s, &["b"]);
        assert!(matches!(import_key(&r, &state(&s)), Ok(ImportOutcome::Replaced(_, _))));
        assert_eq!(pinned(&state(&s), "t")[0], b);
        sign_list(&s, Some("b"));
        assert!(matches!(verify(&s, &r), Verify::Good(_)));
    }

    #[test]
    fn signatures_are_checked_against_the_pin() {
        let Some(s) = scratch() else { return };
        make_key(&s, "a", "never");
        make_key(&s, "b", "never");
        serve_key(&s, &["a"]);
        let r = repo(&s, &[]);
        import_key(&r, &state(&s)).ok().unwrap();
        sign_list(&s, Some("a"));
        assert!(matches!(verify(&s, &r), Verify::Good(_)));
        // Altered after signing.
        std::fs::write(s.0.join("repo/CHECKSUMS.md5"), "00000000000000000000000000000000  ./x\n").unwrap();
        assert!(matches!(verify(&s, &r), Verify::Tampered(_)));
        // Signed by a key in the keyring (another repo's) that is not this pin.
        let mut other = repo(&s, &[]);
        other.name = "other".into();
        serve_key(&s, &["b"]);
        import_key(&other, &state(&s)).ok().unwrap();
        sign_list(&s, Some("b"));
        assert!(matches!(verify(&s, &r), Verify::Tampered(_)));
        // No signature at all.
        sign_list(&s, None);
        assert!(matches!(verify(&s, &r), Verify::NoSignature));
    }

    /// Write CHECKSUMS.sha512 and sign it with `who` (None: no signature).
    fn sign_sha512(s: &Scratch, who: Option<&str>) {
        let list = s.0.join("repo/CHECKSUMS.sha512");
        std::fs::write(&list, format!("{}  ./PACKAGES.TXT\n", "a".repeat(128))).unwrap();
        let asc = s.0.join("repo/CHECKSUMS.sha512.asc");
        let _ = std::fs::remove_file(&asc);
        if let Some(w) = who {
            let o = gpg(
                &s.0.join("pub"),
                &["--local-user", &format!("{w}@test"), "--armor", "--detach-sign", "-o", &asc.to_string_lossy(), &list.to_string_lossy()],
            );
            assert!(o.status.success());
        }
    }

    /// verify_lists reads the cache: point the "cache" at the repo dir.
    fn lists(s: &Scratch, r: &Repo) -> (Result<Verify, String>, Vec<(&'static str, String)>) {
        let cache = s.0.join("cache");
        let dir = r.cache_subdir(&cache);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in [repo::CHECKSUMS, repo::CHECKSUMS_ASC, repo::CHECKSUMS_SHA512, repo::CHECKSUMS_SHA512_ASC] {
            let src = s.0.join("repo").join(f);
            if src.exists() {
                std::fs::copy(&src, dir.join(f)).unwrap();
            }
        }
        combine_lists(verify_lists(r, &cache, &state(s)))
    }

    #[test]
    fn a_sha512_list_is_verified_like_the_md5_one() {
        let Some(s) = scratch() else { return };
        make_key(&s, "a", "never");
        make_key(&s, "b", "never");
        serve_key(&s, &["a"]);
        let r = repo(&s, &[]);
        import_key(&r, &state(&s)).ok().unwrap();
        // Only CHECKSUMS.sha512, signed by the pinned key.
        sign_sha512(&s, Some("a"));
        assert!(matches!(lists(&s, &r).0, Ok(Verify::Good(_))));
        // Unsigned: like an unsigned CHECKSUMS.md5.
        sign_sha512(&s, None);
        assert!(matches!(lists(&s, &r).0, Ok(Verify::NoSignature)));
        // Both lists: md5 good, sha512 unsigned -> good, sha512 dropped.
        sign_list(&s, Some("a"));
        let (v, dropped) = lists(&s, &r);
        assert!(matches!(v, Ok(Verify::Good(_))));
        assert_eq!(dropped.iter().map(|(f, _)| *f).collect::<Vec<_>>(), vec![repo::CHECKSUMS_SHA512]);
        // A bad signature on either list is tampering, whatever the other says.
        let mut other = repo(&s, &[]);
        other.name = "other".into();
        serve_key(&s, &["b"]);
        import_key(&other, &state(&s)).ok().unwrap();
        sign_sha512(&s, Some("b"));
        assert!(matches!(lists(&s, &r).0, Ok(Verify::Tampered(_))));
    }

    #[test]
    fn an_expired_key_is_reported_as_expired() {
        let Some(s) = scratch() else { return };
        make_key(&s, "e", "seconds=8");
        serve_key(&s, &["e"]);
        sign_list(&s, Some("e"));
        let r = repo(&s, &[]);
        import_key(&r, &state(&s)).ok().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(10));
        match verify(&s, &r) {
            Verify::Unverifiable(m) => assert!(m.contains("EXPIRED"), "{m}"),
            _ => panic!("an expired key must not verify"),
        }
    }

    #[test]
    fn a_revoked_key_is_reported_as_revoked() {
        let Some(s) = scratch() else { return };
        let f = make_key(&s, "v", "never");
        serve_key(&s, &["v"]);
        sign_list(&s, Some("v"));
        let r = repo(&s, &[]);
        import_key(&r, &state(&s)).ok().unwrap();
        // The publisher revokes it; the next update fetches the key again.
        let home = s.0.join("pub");
        let rev = std::fs::read_to_string(home.join(format!("openpgp-revocs.d/{f}.rev"))).unwrap();
        let cert = s.0.join("rev.asc");
        std::fs::write(&cert, rev.replace(":-----BEGIN", "-----BEGIN")).unwrap();
        assert!(gpg(&home, &["--import", &cert.to_string_lossy()]).status.success());
        serve_key(&s, &["v"]);
        import_key(&r, &state(&s)).ok().unwrap();
        match verify(&s, &r) {
            Verify::Unverifiable(m) => assert!(m.contains("REVOKED"), "{m}"),
            _ => panic!("a revoked key must not verify"),
        }
    }

    #[test]
    fn forget_key_drops_the_pin_and_a_scratch_fetch_touches_no_state() {
        let Some(s) = scratch() else { return };
        make_key(&s, "a", "never");
        serve_key(&s, &["a"]);
        let r = repo(&s, &[]);
        // Fetching into a scratch dir (trust-repo --dry-run) writes nothing in STATE_DIR.
        let k = fetch_key_into(&r, &s.0.join("scratch")).unwrap();
        assert!(!k.all.is_empty());
        assert!(!state(&s).join("gpg").exists());
        import_key(&r, &state(&s)).ok().unwrap();
        assert!(!pinned(&state(&s), "t").is_empty());
        forget_key(&state(&s), "t");
        assert!(pinned(&state(&s), "t").is_empty());
        assert!(!keyring_dir(&state(&s)).join("t-GPG-KEY").exists());
    }
}
