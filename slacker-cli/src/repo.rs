//! Repository metadata: fetching and parsing PACKAGES.TXT / CHECKSUMS.md5,
//! plus the auxiliary files needed for full slackpkg parity (MANIFEST.bz2 for
//! file-search, ChangeLog.txt for check-updates, CHECKSUMS.md5.asc for GPG).

use crate::config::Repo;
use crate::download;
use crate::pkg::PkgId;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A single available package as advertised by a repo.
#[derive(Clone, Debug)]
pub struct AvailPkg {
    pub id: PkgId,
    pub filename: String,
    pub location: String,
    /// Slackware series derived from the location (a, ap, n, kde, xap, ...).
    pub series: String,
    pub size_k: Option<u64>,
    pub size_uncompressed_k: Option<u64>,
    pub summary: String,
    /// Full multi-line description (without the "name:" prefix).
    pub description: String,
    pub md5: Option<String>,
    /// SHA-256 from CHECKSUMS.sha256, if the repo ships one. None otherwise.
    pub sha: Option<String>,
    /// SHA-512 from CHECKSUMS.sha512, if the repo ships one. None otherwise.
    pub sha512: Option<String>,
    /// Dependency package names declared in PACKAGES.TXT via `PACKAGE REQUIRED:`
    /// (slapt-get / SlackBuilds-style repos). Empty for vanilla Slackware trees,
    /// which carry no auto-dependency metadata. Used as a fallback when a repo
    /// ships no per-package `.dep` file.
    pub required: Vec<String>,
    /// Package names declared as conflicting via PACKAGES.TXT `PACKAGE
    /// CONFLICTS:` (slapt-get / SlackBuilds-style repos). Empty for vanilla
    /// Slackware trees. At install time, a conflict that is currently installed
    /// is surfaced for the user to resolve.
    pub conflicts: Vec<String>,
    /// Optional/suggested companions declared via PACKAGES.TXT `PACKAGE
    /// SUGGESTS:`, kept as the raw verbatim text. slapt-get repos may put a
    /// free-text note here rather than a clean package list, so we store and
    /// print it as-is instead of guessing package names out of it. Empty for
    /// vanilla Slackware trees. Informational only — never auto-installed.
    pub suggests: String,
    pub repo: String,
    /// True when a blacklist rule matches this candidate (its full id, series and
    /// candidate repo). Computed once, when the db is loaded (see
    /// `PkgDb::mark_frozen`). A frozen candidate is treated as if its repo did
    /// not offer the package: winner-selection skips it and resolution falls
    /// through to the next non-frozen candidate by priority (never below the
    /// installed source's priority). A package is only "held" (left unchanged)
    /// when EVERY candidate it would consider is frozen. Pins are never frozen
    /// (a pin is a positive rule), so a pinned candidate is always available.
    pub frozen: bool,
}

impl AvailPkg {
    pub fn url(&self, repo: &Repo) -> String {
        repo.join_download_url(&format!("{}{}", self.location, self.filename))
    }
}

/// Names of the metadata files we keep per repo.
pub const PACKAGES_TXT: &str = "PACKAGES.TXT";
pub const PACKAGES_PREV: &str = "PACKAGES.TXT.prev";
pub const CHECKSUMS: &str = "CHECKSUMS.md5";
pub const CHECKSUMS_ASC: &str = "CHECKSUMS.md5.asc";
/// Optional SHA-256 checksums file. No mainstream Slackware repo ships this
/// yet; support is here so that if one does, slacker uses it automatically.
pub const CHECKSUMS_SHA: &str = "CHECKSUMS.sha256";
/// Optional SHA-512 checksums file and its signature, for the day a repo (the
/// official tree included) ships them, next to CHECKSUMS.md5 or instead of it.
/// The names follow CHECKSUMS.md5(.asc). Fetched as CHECKSUMS.sha256 is; the
/// signature only when the list is there.
pub const CHECKSUMS_SHA512: &str = "CHECKSUMS.sha512";
pub const CHECKSUMS_SHA512_ASC: &str = "CHECKSUMS.sha512.asc";
/// Remote (compressed) manifest filename.
pub const MANIFEST_BZ2: &str = "MANIFEST.bz2";
/// Local, decompressed, possibly-concatenated manifest used by file-search.
pub const MANIFEST: &str = "MANIFEST";
pub const CHANGELOG: &str = "ChangeLog.txt";

/// Download metadata for a repo into its cache dir.
///
/// PACKAGES.TXT and CHECKSUMS.md5 are required. The rest (signature, MANIFEST,
/// ChangeLog) are best-effort. The previous PACKAGES.TXT is retained as
/// PACKAGES.TXT.prev so `install-new` can diff against it.
///
/// MANIFEST.bz2 is not fetched here but by `refresh_manifest`, which `update`
/// calls once CHECKSUMS.md5 has been verified.
///
/// With `check_consistency`, PACKAGES.TXT must match the md5 CHECKSUMS.md5
/// lists for it (when it lists one); otherwise nothing is written and the
/// error says so. Callers pass false only for a repo set to `verify=none`.
pub fn update_repo(
    repo: &Repo,
    cache_root: &Path,
    fetch_changelog: bool,
    check_consistency: bool,
    accept_older: &mut dyn FnMut(&str, &str) -> bool,
) -> Result<(), String> {
    update_repo_with(repo, cache_root, fetch_changelog, check_consistency, accept_older, true)
}

/// `update_repo`, saying whether to fetch CHECKSUMS.sha512. Without it any
/// cached CHECKSUMS.sha512 is dropped, so a list from an earlier update is
/// never used next to metadata fetched without it (upgrade-dist, which is left
/// as it was until it is reviewed on its own).
pub fn update_repo_with(
    repo: &Repo,
    cache_root: &Path,
    fetch_changelog: bool,
    check_consistency: bool,
    accept_older: &mut dyn FnMut(&str, &str) -> bool,
    want_sha512: bool,
) -> Result<(), String> {
    use std::io::Write;
    let dir = repo.cache_subdir(cache_root);
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;

    // Everything is fetched into memory first and written only after the
    // consistency check below has passed, so a mirror that serves files from
    // two different moments (mid-sync, or a stale copy cached on the way)
    // leaves the cache exactly as it was. A half-written cache with a fresh
    // ChangeLog and a stale PACKAGES.TXT would look "up-to-date" to every later
    // update and offer the old packages as upgrades.
    let packages = {
        let fname = PACKAGES_TXT;
        print!("  {fname} ... ");
        std::io::stdout().flush().ok();
        let url = repo.join_url(fname);
        let bytes = download::get_bytes(&url).map_err(|e| {
            println!("failed");
            format!("fetch {url}: {e}")
        })?;
        println!("ok");
        bytes
    };

    // CHECKSUMS.md5 is best-effort like the signature: nearly every repo ships
    // it, but a repo could provide only sha. If none of the checksum files is
    // present, install/download will refuse later with a clear message, rather
    // than update failing here.
    let mut meta = vec![CHECKSUMS, CHECKSUMS_ASC, CHECKSUMS_SHA];
    if want_sha512 {
        meta.push(CHECKSUMS_SHA512);
    }
    if fetch_changelog {
        meta.push(CHANGELOG);
    }
    let mut fetched: Vec<(&str, Option<Vec<u8>>)> = Vec::with_capacity(meta.len() + 1);
    let fetch_one = |fname: &'static str, fetched: &mut Vec<(&str, Option<Vec<u8>>)>| {
        print!("  {fname} ... ");
        std::io::stdout().flush().ok();
        let url = repo.join_url(fname);
        match download::get_bytes(&url) {
            Ok(bytes) => {
                println!("ok");
                fetched.push((fname, Some(bytes)));
            }
            Err(_) => {
                println!("not present");
                fetched.push((fname, None));
            }
        }
    };
    for fname in meta {
        fetch_one(fname, &mut fetched);
        // The signature of CHECKSUMS.sha512 only when the list is there.
        if fname == CHECKSUMS_SHA512 {
            if fetched.last().is_some_and(|(_, b)| b.is_some()) {
                fetch_one(CHECKSUMS_SHA512_ASC, &mut fetched);
            } else {
                fetched.push((CHECKSUMS_SHA512_ASC, None));
            }
        }
    }
    if !want_sha512 {
        fetched.push((CHECKSUMS_SHA512, None));
        fetched.push((CHECKSUMS_SHA512_ASC, None));
    }

    if check_consistency {
        let checksums = fetched
            .iter()
            .find(|(f, _)| *f == CHECKSUMS)
            .and_then(|(_, b)| b.as_ref())
            .map(|b| String::from_utf8_lossy(b).into_owned());
        if let Some(ck) = checksums {
            if let Consistency::Mismatch { listed, actual } = packages_consistency(&packages, &ck) {
                return Err(mismatch_message(&listed, &actual));
            }
        }
        let sha512_list = fetched
            .iter()
            .find(|(f, _)| *f == CHECKSUMS_SHA512)
            .and_then(|(_, b)| b.as_ref())
            .map(|b| String::from_utf8_lossy(b).into_owned());
        if let Some(ck) = sha512_list {
            if let Consistency::Mismatch { listed, actual } = packages_consistency_sha512(&packages, &ck) {
                return Err(mismatch_message_sha512(&listed, &actual));
            }
        }
    }

    let pkgs_path = dir.join(PACKAGES_TXT);

    // A list dated before the one already in the cache: the mirror is behind,
    // or the user switched to an older one. Every check above passes for an
    // old snapshot (its CHECKSUMS.md5 and signature are genuine, only old), so
    // only the date tells. The caller decides; refused, nothing is written.
    if let Some((new_date, old_date)) = list_went_back(&packages, &pkgs_path) {
        if !accept_older(&new_date, &old_date) {
            return Err(older_message(&new_date, &old_date));
        }
    }

    if pkgs_path.exists() {
        let _ = std::fs::copy(&pkgs_path, dir.join(PACKAGES_PREV));
    }
    std::fs::write(&pkgs_path, &packages).map_err(|e| format!("write {PACKAGES_TXT}: {e}"))?;
    for (fname, bytes) in fetched {
        match bytes {
            Some(b) => {
                let _ = std::fs::write(dir.join(fname), &b);
            }
            None => {
                let _ = std::fs::remove_file(dir.join(fname));
            }
        }
    }

    // MANIFEST.bz2 is fetched after this, by `refresh_manifest`, once the
    // CHECKSUMS.md5 it is checked against has been verified.
    Ok(())
}

/// Does a repo's PACKAGES.TXT match the md5 its own CHECKSUMS.md5 lists for
/// it? Slackware's trees (and others) list `./PACKAGES.TXT` in CHECKSUMS.md5,
/// the file the GPG signature covers, so a mismatch means the two files are
/// not from the same moment: a mirror mid-sync, or a stale copy kept by a
/// cache on the way. Such a PACKAGES.TXT must not be used: it can offer every
/// package at an older version.
#[derive(Debug, PartialEq, Eq)]
pub enum Consistency {
    Match,
    Mismatch { listed: String, actual: String },
    /// CHECKSUMS.md5 has no `./PACKAGES.TXT` line: nothing to compare.
    NotListed,
}

/// The md5 CHECKSUMS.md5 lists for the repo's own `./PACKAGES.TXT` (not for a
/// PACKAGES.TXT in a subdirectory, e.g. `./extra/PACKAGES.TXT`).
pub fn listed_packages_md5(checksums: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let (hash, path) = (parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let is_ours = path == "./PACKAGES.TXT" || path == "PACKAGES.TXT";
        (is_ours && hash.len() == 32 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

pub fn packages_consistency(packages: &[u8], checksums: &str) -> Consistency {
    use md5::{Digest, Md5};
    let Some(listed) = listed_packages_md5(checksums) else {
        return Consistency::NotListed;
    };
    let actual = format!("{:x}", Md5::digest(packages));
    if actual == listed {
        Consistency::Match
    } else {
        Consistency::Mismatch { listed, actual }
    }
}

/// The same check against the SHA-512 CHECKSUMS.sha512 lists for the list.
pub fn packages_consistency_sha512(packages: &[u8], checksums: &str) -> Consistency {
    let Some(listed) = listed_hash(checksums, "PACKAGES.TXT", 128) else {
        return Consistency::NotListed;
    };
    match download::sha512_bytes(packages) {
        Ok(actual) if actual == listed => Consistency::Match,
        Ok(actual) => Consistency::Mismatch { listed, actual },
        // sha512sum could not run: a mismatch, never a pass.
        Err(e) => Consistency::Mismatch { listed, actual: e },
    }
}

/// The same check on what is in the cache. None when the list or both
/// checksum files are missing (nothing cached yet, or the repo ships neither
/// CHECKSUMS.md5 nor CHECKSUMS.sha512). With both, a mismatch in either counts.
pub fn cached_consistency(repo: &Repo, cache_root: &Path) -> Option<Consistency> {
    let dir = repo.cache_subdir(cache_root);
    let packages = std::fs::read(dir.join(PACKAGES_TXT)).ok()?;
    let md5 = read_text_lossy(&dir.join(CHECKSUMS)).ok().map(|ck| packages_consistency(&packages, &ck));
    let sha512 = read_text_lossy(&dir.join(CHECKSUMS_SHA512))
        .ok()
        .map(|ck| packages_consistency_sha512(&packages, &ck));
    match (md5, sha512) {
        (Some(m @ Consistency::Mismatch { .. }), _) | (_, Some(m @ Consistency::Mismatch { .. })) => Some(m),
        (Some(Consistency::Match), _) | (_, Some(Consistency::Match)) => Some(Consistency::Match),
        (Some(c), _) | (None, Some(c)) => Some(c),
        (None, None) => None,
    }
}

/// How [`mismatch_message`] starts, so a caller can tell this failure from an
/// unreachable mirror.
pub const OLDER_PREFIX: &str = "the mirror's PACKAGES.TXT is older than the one you have";

pub fn older_message(new_date: &str, old_date: &str) -> String {
    format!("{OLDER_PREFIX} ({new_date}, yours {old_date}); yours was kept")
}

/// The header date of a PACKAGES.TXT (`PACKAGES.TXT;  Fri Nov 20 23:39:33 UTC
/// 2026`), as written and as epoch seconds. None when the first line is not
/// such a header.
fn header_date(text: &str) -> Option<(String, i64)> {
    let line = text.lines().find(|l| !l.trim().is_empty())?;
    let when = crate::parse_packages_date(line)?;
    Some((line.split_once(';')?.1.trim().to_string(), when))
}

/// The date on the first line of the cached PACKAGES.TXT of `repo`, as
/// `YYYY-MM-DD HH:MM` (UTC), or None when there is no cache or the first line
/// carries no date (some third-party lists have none). Reads one line.
pub fn cached_list_date(repo: &Repo, cache_root: &Path) -> Option<String> {
    use std::io::BufRead;
    let f = std::fs::File::open(repo.cache_subdir(cache_root).join(PACKAGES_TXT)).ok()?;
    let mut first = String::new();
    for l in std::io::BufReader::new(f).split(b'\n') {
        let l = String::from_utf8_lossy(&l.ok()?).to_string();
        if !l.trim().is_empty() {
            first = l;
            break;
        }
    }
    let (s, _) = header_date(&first)?;
    list_date_label(&s)
}

/// `Tue Nov 24 10:00:00 UTC 2026` -> `2026-11-24 10:00`.
pub(crate) fn list_date_label(s: &str) -> Option<String> {
    let f: Vec<&str> = s.split_whitespace().collect();
    if f.len() != 6 || f[4] != "UTC" {
        return None;
    }
    let mon = crate::month_num(f[1])?;
    let day: u32 = f[2].parse().ok()?;
    let hm = f[3].get(..5)?;
    let year: u32 = f[5].parse().ok()?;
    Some(format!("{year}-{mon:02}-{day:02} {hm}"))
}

/// `(new, cached)` header dates when the fetched list is dated strictly before
/// the cached one. A missing cache or an unreadable date on either side gives
/// None: nothing to compare, the list is taken as before.
fn list_went_back(new: &[u8], cached: &Path) -> Option<(String, String)> {
    let (new_s, new_t) = header_date(&String::from_utf8_lossy(new))?;
    let (old_s, old_t) = header_date(&read_text_lossy(cached).ok()?)?;
    (new_t < old_t).then_some((new_s, old_s))
}

pub const MISMATCH_PREFIX: &str = "PACKAGES.TXT does not match the md5 in CHECKSUMS.md5";

pub const MISMATCH_SHA512_PREFIX: &str = "PACKAGES.TXT does not match the sha512 in CHECKSUMS.sha512";

pub fn mismatch_message_sha512(listed: &str, actual: &str) -> String {
    format!(
        "{MISMATCH_SHA512_PREFIX} (listed {listed}, got {actual}): \
         the mirror is serving files from different moments (mid-sync, or a stale cached copy). \
         Nothing was changed; try again later or use another mirror"
    )
}

pub fn mismatch_message(listed: &str, actual: &str) -> String {
    format!(
        "{MISMATCH_PREFIX} (listed {listed}, got {actual}): \
         the mirror is serving files from different moments (mid-sync, or a stale cached copy). \
         Nothing was changed; try again later or use another mirror"
    )
}

/// Fetch a repo's ChangeLog.txt fresh and return its text. With `cache = true`
/// the bytes are also written to the repo's cache (best-effort; the write needs
/// root, but the text is returned regardless so a non-root user can still read
/// it). `show-changelog` passes `cache = false` for the official repo so this
/// never clobbers the ChangeLog that `update` maintains as the check-updates
/// baseline; for other repos it refreshes their cached copy as an offline
/// fallback.
///
/// Returns the text together with the URL it came from: a repo can keep its
/// ChangeLog somewhere other than its own path (see `Repo::changelog_urls`),
/// and the caller says so rather than leaving the user guessing what they are
/// reading. The candidates are tried in order and the FIRST URL's error is the
/// one reported, since that is the place the ChangeLog was expected.
pub fn fetch_changelog_text(
    repo: &Repo,
    cache_root: &Path,
    cache: bool,
) -> Result<(String, String), String> {
    let mut first_err = None;
    for url in repo.changelog_urls() {
        let bytes = match download::get_bytes(&url) {
            Ok(b) => b,
            Err(e) => {
                first_err.get_or_insert(format!("fetch {url}: {e}"));
                continue;
            }
        };
        if cache {
            let dir = repo.cache_subdir(cache_root);
            if std::fs::create_dir_all(&dir).is_ok() {
                let _ = std::fs::write(dir.join(CHANGELOG), &bytes);
            }
        }
        return Ok((String::from_utf8_lossy(&bytes).into_owned(), url));
    }
    Err(first_err.unwrap_or_else(|| format!("no ChangeLog URL for repo '{}'", repo.name)))
}

/// What `refresh_manifest` did.
#[derive(Debug, PartialEq, Eq)]
pub enum ManifestRefresh {
    /// Fetched, checked and in place.
    Fetched,
    /// CHECKSUMS.md5 lists the same MANIFEST.bz2 as the one in the cache.
    Unchanged,
    /// The repo serves none (or it could not be fetched); none is kept.
    Missing,
    /// It does not match the md5 CHECKSUMS.md5 lists for it; none is kept.
    Mismatch,
}

/// Keeps the md5 of the MANIFEST.bz2 the cached MANIFEST came from.
pub const MANIFEST_MD5: &str = "MANIFEST.bz2.md5";

/// The md5 a CHECKSUMS.md5 lists for `rel` (`./rel` or `rel`), if any.
/// The hash of `hexlen` hex characters a checksums file lists for `rel`
/// (with or without the leading `./`).
pub fn listed_hash(checksums: &str, rel: &str, hexlen: usize) -> Option<String> {
    checksums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let (hash, path) = (parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let ours = path.strip_prefix("./").unwrap_or(path) == rel;
        (ours && hash.len() == hexlen && hash.bytes().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

pub fn listed_md5(checksums: &str, rel: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let (hash, path) = (parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let ours = path.strip_prefix("./").unwrap_or(path) == rel;
        (ours && hash.len() == 32 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// Fetch a repo's MANIFEST.bz2 and keep it decompressed as MANIFEST, for
/// file-search and the disk-space estimate. Called by `update` after the repo's
/// CHECKSUMS.md5 has been fetched (and its signature checked).
///
/// Third-party repos publish MANIFEST.bz2 at the repo root, the directory the
/// URL points at. The official repo's URL is the distribution root, and its
/// MANIFEST.bz2 lives in the per-arch package dir (`slackware64/` on 64-bit,
/// `slackware/` on 32-bit), so for it that subdir is tried too. A
/// third-party repo's subdirs are never probed.
///
/// Checked like PACKAGES.TXT: with `check`, a MANIFEST.bz2 whose md5 is not
/// the one the repo's CHECKSUMS.md5 lists for it is not kept (one not listed
/// there is kept, as for PACKAGES.TXT). When the listed md5 is the one the
/// cached MANIFEST came from, nothing is fetched. On any failure the old
/// MANIFEST is removed, so a stale one is never used.
pub fn refresh_manifest(repo: &Repo, cache_root: &Path, check: bool) -> ManifestRefresh {
    use md5::{Digest, Md5};
    let dir = repo.cache_subdir(cache_root);
    let dest = dir.join(MANIFEST);
    let md5_file = dir.join(MANIFEST_MD5);
    let drop_old = || {
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(&md5_file);
    };
    let checksums = read_text_lossy(&dir.join(CHECKSUMS)).unwrap_or_default();
    let checksums512 = read_text_lossy(&dir.join(CHECKSUMS_SHA512)).unwrap_or_default();

    let mut candidates: Vec<String> = vec![String::new()]; // "" == repo root
    if repo.official {
        if let Some(arch_dir) = official_arch_subdir(&dir) {
            candidates.push(arch_dir);
        }
    }
    let rel_of = |sub: &str| if sub.is_empty() { MANIFEST_BZ2.to_string() } else { format!("{sub}/{MANIFEST_BZ2}") };

    // Unchanged since the last fetch: keep it.
    let have = std::fs::read_to_string(&md5_file).ok().map(|s| s.trim().to_string());
    if dest.exists() {
        if let Some(h) = &have {
            if candidates.iter().any(|c| listed_md5(&checksums, &rel_of(c)).as_ref() == Some(h)) {
                return ManifestRefresh::Unchanged;
            }
        }
    }

    let tmp_bz2 = dir.join("MANIFEST.bz2.part");
    let tmp_out = dir.join("MANIFEST.part");
    let mut mismatch = false;
    for sub in &candidates {
        let rel = rel_of(sub);
        let label = if sub.is_empty() { repo.name.clone() } else { format!("{}/{sub}", repo.name) };
        let url = repo.join_url(&rel);
        if download::download_to_progress(&url, &tmp_bz2, &label).is_err() {
            let _ = std::fs::remove_file(&tmp_bz2);
            continue;
        }
        let actual = match std::fs::read(&tmp_bz2) {
            Ok(b) => format!("{:x}", Md5::digest(&b)),
            Err(_) => continue,
        };
        if check {
            if let Some(listed) = listed_md5(&checksums, &rel) {
                if listed != actual {
                    mismatch = true;
                    let _ = std::fs::remove_file(&tmp_bz2);
                    continue;
                }
            } else if let Some(listed) = listed_hash(&checksums512, &rel, 128) {
                // No md5 for it: check it against CHECKSUMS.sha512 instead.
                if download::sha512_file(&tmp_bz2).ok().as_deref() != Some(listed.as_str()) {
                    mismatch = true;
                    let _ = std::fs::remove_file(&tmp_bz2);
                    continue;
                }
            }
        }
        // Decompress, capped so a bzip2 "decompression bomb" cannot fill the
        // disk, into a temporary file that replaces MANIFEST only when whole.
        let ok = (|| -> Option<()> {
            let mut child = std::process::Command::new("bzip2")
                .arg("-dc")
                .arg(&tmp_bz2)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok()?;
            let mut out = std::fs::File::create(&tmp_out).ok()?;
            let copied = child
                .stdout
                .take()
                .ok_or(())
                .and_then(|mut s| download::capped_copy(&mut s, &mut out, download::MAX_DOWNLOAD).map_err(|_| ()));
            let status = child.wait().ok()?;
            (copied.is_ok() && status.success()).then_some(())
        })()
        .is_some();
        let _ = std::fs::remove_file(&tmp_bz2);
        if ok && std::fs::rename(&tmp_out, &dest).is_ok() {
            let _ = std::fs::write(&md5_file, format!("{actual}\n"));
            return ManifestRefresh::Fetched;
        }
        let _ = std::fs::remove_file(&tmp_out);
    }
    drop_old();
    if mismatch {
        ManifestRefresh::Mismatch
    } else {
        ManifestRefresh::Missing
    }
}

/// For the official Slackware repo only: the MANIFEST.bz2 sits in the per-arch
/// package dir (`slackware64/` on 64-bit, `slackware/` on 32-bit), one level
/// below the distribution-root URL. Recover that dir name from the cached
/// PACKAGES.TXT PACKAGE LOCATIONs (e.g. "./slackware64/l" -> "slackware64").
fn official_arch_subdir(cache_dir: &Path) -> Option<String> {
    let text = read_text_lossy(&cache_dir.join(PACKAGES_TXT)).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("PACKAGE LOCATION:") {
            let top = rest
                .trim()
                .trim_start_matches("./")
                .trim_matches('/')
                .split('/')
                .next()
                .unwrap_or("");
            if top == "slackware64" || top == "slackware" {
                return Some(top.to_string());
            }
        }
    }
    None
}

/// True if a package of `pkg_arch` belongs in a repo for system `arch`.
///
/// Beyond the native arch and `noarch`, a standard Slackware repo legitimately
/// ships `fw` (firmware packages) and `x86` (32-bit headers such as
/// kernel-headers, present even on x86_64). These must not be filtered out, or
/// clean-system would wrongly flag them as foreign. Genuine 32-bit binary
/// arches (`i586`/`i686`) are still excluded on a 64-bit system.
/// Is a package built for `pkg_arch` usable on a system of `arch`? `noarch`,
/// firmware (`fw`) and the kernel-headers `x86` arch ship on every Slackware
/// arch, so they are always kept. Otherwise the arch FAMILIES must match: all
/// 32-bit x86 variants (i386/i486/i586/i686) are one family, so an i686 package
/// loads on an i586-detected base and vice versa. Without this, the whole 32-bit
/// tree was dropped — the base detects as i586 while the kernel and most
/// packages are i686, and an exact-match filter discarded them.
fn arch_compatible(pkg_arch: &str, arch: &str) -> bool {
    pkg_arch == "noarch"
        || pkg_arch == "fw"
        || pkg_arch == "x86"
        || arch_family(pkg_arch) == arch_family(arch)
}

/// Arch family for the available-list filter: the 32-bit x86 variants collapse
/// to one group; every other token compares as-is.
fn arch_family(a: &str) -> &str {
    match a {
        "i386" | "i486" | "i586" | "i686" => "x86_32",
        other => other,
    }
}

/// Read a file as text, replacing any invalid UTF-8 bytes rather than failing.
/// Slackware PACKAGES.TXT/CHECKSUMS are not guaranteed to be valid UTF-8
/// (maintainer names/descriptions may carry Latin-1 bytes).
pub(crate) fn read_text_lossy(path: &std::path::Path) -> std::io::Result<String> {
    std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Load and parse a repo's cached metadata into a list of packages.
pub fn load_repo(repo: &Repo, cache_root: &Path, arch: &str) -> Result<Vec<AvailPkg>, String> {
    let dir = repo.cache_subdir(cache_root);
    let pkg_text = read_text_lossy(&dir.join(PACKAGES_TXT)).map_err(|e| {
        format!(
            "missing metadata for repo '{}' ({e}); run `slacker update` first \
             (if it was run, its output says why the list of '{}' was not accepted)",
            repo.name, repo.name
        )
    })?;

    let md5_map = match read_text_lossy(&dir.join(CHECKSUMS)) {
        Ok(s) => parse_checksums(&s),
        Err(_) => HashMap::new(),
    };
    // SHA-256 checksums are optional and absent from current repos; if a repo
    // ships CHECKSUMS.sha256, slacker picks it up here.
    let sha_map = match read_text_lossy(&dir.join(CHECKSUMS_SHA)) {
        Ok(s) => parse_checksums_len(&s, 64),
        Err(_) => HashMap::new(),
    };
    let sha512_map = match read_text_lossy(&dir.join(CHECKSUMS_SHA512)) {
        Ok(s) => parse_checksums_len(&s, 128),
        Err(_) => HashMap::new(),
    };

    let mut out = parse_packages_txt(&pkg_text, &repo.name);
    out.retain(|p| arch_compatible(&p.id.arch, arch));
    let (md5_names, sha_names, sha512_names) =
        (unique_names(&md5_map), unique_names(&sha_map), unique_names(&sha512_map));
    for p in out.iter_mut() {
        let path = norm_path(&format!("{}{}", p.location, p.filename));
        p.md5 = checksum_for(&md5_map, &md5_names, &path, &p.filename);
        p.sha = checksum_for(&sha_map, &sha_names, &path, &p.filename);
        p.sha512 = checksum_for(&sha512_map, &sha512_names, &path, &p.filename);
    }
    Ok(out)
}

/// Package *names* present in a repo's *previous* PACKAGES snapshot.
///
/// `install-new` uses this to detect a genuinely new package — one whose *name*
/// did not exist before — rather than a new build or version of a package that
/// already existed (which only changes the filename and is an upgrade, not a
/// new package). Names are recovered by parsing each `PACKAGE NAME` filename.
// NOTE: as of the install-new behaviour change, `install-new` no longer diffs
// against PACKAGES.TXT.prev — it now offers every official package that is not
// installed (catching removed packages too), so this helper is currently unused.
// It is kept on purpose: PACKAGES.TXT/.prev is core to slacker and this name-diff
// may be wanted again (e.g. a "what did the last update add" report) or elsewhere.
#[allow(dead_code)]
pub fn previous_names(
    repo: &Repo,
    cache_root: &Path,
) -> Option<std::collections::HashSet<String>> {
    let dir = repo.cache_subdir(cache_root);
    let text = read_text_lossy(&dir.join(PACKAGES_PREV)).ok()?;
    Some(
        text.lines()
            .filter_map(|l| l.strip_prefix("PACKAGE NAME:"))
            .filter_map(|s| PkgId::parse(s.trim()).map(|id| id.name))
            .collect(),
    )
}

pub fn meta_path(repo: &Repo, cache_root: &Path, fname: &str) -> PathBuf {
    repo.cache_subdir(cache_root).join(fname)
}

/// Drop a repo's downloaded integrity metadata from the cache so unverified
/// data can never be used. Called when GPG verification fails: the repo is
/// treated as "not updated" until a later successful update (or relaxed
/// verification). PACKAGES.TXT goes too, so the repo's packages fall out of the
/// database entirely rather than risk being installed unverified.
pub fn invalidate_metadata(repo: &Repo, cache_root: &Path) {
    for f in [PACKAGES_TXT, CHECKSUMS, CHECKSUMS_ASC, CHECKSUMS_SHA, CHECKSUMS_SHA512, CHECKSUMS_SHA512_ASC, MANIFEST, MANIFEST_MD5] {
        let _ = std::fs::remove_file(meta_path(repo, cache_root, f));
    }
}

/// Directory holding repo-quarantine markers.
fn quarantine_dir(state_root: &Path) -> PathBuf {
    state_root.join("quarantine")
}

fn quarantine_path(state_root: &Path, repo_name: &str) -> PathBuf {
    quarantine_dir(state_root).join(repo_name)
}

/// True if a repo has been quarantined (failed safety vetting). A quarantined
/// repo is treated as an inert source: it provides no packages, until it is
/// cleared. SOFT quarantine (unreachable) is retried automatically by the next
/// update; HARD quarantine (malicious / bad signature / manual distrust) stays
/// until the user runs `trust-repo`.
pub fn is_quarantined(state_root: &Path, repo_name: &str) -> bool {
    quarantine_path(state_root, repo_name).exists()
}

/// Whether a quarantine is "soft" (unreachable, auto-retried) or "hard"
/// (actively distrusted, needs explicit `trust-repo`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QuarantineKind {
    Soft,
    Hard,
}

/// Parse a quarantine marker: first line is the kind tag, the rest is the
/// human-readable reason. Markers without a recognised tag are treated as soft.
fn read_quarantine(state_root: &Path, repo_name: &str) -> Option<(QuarantineKind, String)> {
    let raw = std::fs::read_to_string(quarantine_path(state_root, repo_name)).ok()?;
    let mut it = raw.splitn(2, '\n');
    let kind = match it.next().unwrap_or("").trim() {
        "hard" => QuarantineKind::Hard,
        _ => QuarantineKind::Soft,
    };
    let reason = it.next().unwrap_or("").trim().to_string();
    Some((kind, reason))
}

/// True only for a HARD quarantine (the next update will NOT auto-retry it).
pub fn is_hard_quarantined(state_root: &Path, repo_name: &str) -> bool {
    matches!(read_quarantine(state_root, repo_name), Some((QuarantineKind::Hard, _)))
}

/// The recorded reason a repo was quarantined (for display), if any.
pub fn quarantine_reason(state_root: &Path, repo_name: &str) -> Option<String> {
    read_quarantine(state_root, repo_name).map(|(_, r)| r)
}

/// Quarantine a repo, recording the kind and why. Its cached integrity metadata
/// is dropped too, so nothing of it can be used while quarantined. A quarantined
/// repo is never simultaneously "trusted".
pub fn quarantine(
    repo: &Repo,
    cache_root: &Path,
    state_root: &Path,
    kind: QuarantineKind,
    reason: &str,
) -> Result<(), String> {
    let dir = quarantine_dir(state_root);
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let tag = match kind {
        QuarantineKind::Soft => "soft",
        QuarantineKind::Hard => "hard",
    };
    std::fs::write(quarantine_path(state_root, &repo.name), format!("{tag}\n{reason}"))
        .map_err(|e| format!("write quarantine marker: {e}"))?;
    unmark_trusted(state_root, &repo.name);
    // The quarantine MARKER is state; the metadata it invalidates is cache.
    invalidate_metadata(repo, cache_root);
    Ok(())
}

/// Lift a repo's quarantine.
pub fn clear_quarantine(state_root: &Path, repo_name: &str) {
    let _ = std::fs::remove_file(quarantine_path(state_root, repo_name));
}

/// Directory holding "vetted/trusted" markers. A repo is trusted once it has
/// passed vetting (or the user ran `trust-repo`): update then uses it normally
/// and a transient fetch failure does NOT quarantine it. Untrusted repos (newly
/// added, never vetted) are vetted on first update.
fn trusted_dir(state_root: &Path) -> PathBuf {
    state_root.join("trusted")
}

fn trusted_path(state_root: &Path, repo_name: &str) -> PathBuf {
    trusted_dir(state_root).join(repo_name)
}

pub fn is_trusted(state_root: &Path, repo_name: &str) -> bool {
    trusted_path(state_root, repo_name).exists()
}

pub fn mark_trusted(state_root: &Path, repo_name: &str) {
    let dir = trusted_dir(state_root);
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(trusted_path(state_root, repo_name), "");
    }
}

pub fn unmark_trusted(state_root: &Path, repo_name: &str) {
    let _ = std::fs::remove_file(trusted_path(state_root, repo_name));
}


fn series_from_location(location: &str) -> String {
    location
        .trim_start_matches("./")
        .trim_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string()
}

fn parse_packages_txt(text: &str, repo_name: &str) -> Vec<AvailPkg> {
    let mut out = Vec::new();
    let mut cur_name: Option<String> = None;
    let mut cur_loc = String::new();
    let mut cur_size: Option<u64> = None;
    let mut cur_size_unc: Option<u64> = None;
    let mut cur_summary = String::new();
    let mut cur_desc = String::new();
    let mut cur_required: Vec<String> = Vec::new();
    let mut cur_conflicts: Vec<String> = Vec::new();
    let mut cur_suggests = String::new();
    let mut in_desc = false;

    #[allow(clippy::too_many_arguments)]
    let flush = |out: &mut Vec<AvailPkg>,
                 name: &Option<String>,
                 loc: &str,
                 size: Option<u64>,
                 size_unc: Option<u64>,
                 summary: &str,
                 desc: &str,
                 required: &[String],
                 conflicts: &[String],
                 suggests: &str| {
        if let Some(filename) = name {
            // Reject path-like filenames/locations from the repo before they can
            // ever reach a filesystem path or URL (see pkg::is_safe_filename).
            if !crate::pkg::is_safe_filename(filename) || !crate::pkg::is_safe_location(loc) {
                return;
            }
            if let Some(id) = PkgId::parse(filename) {
                out.push(AvailPkg {
                    id,
                    filename: filename.clone(),
                    location: if loc.is_empty() { "./".into() } else { loc.to_string() },
                    series: series_from_location(loc),
                    size_k: size,
                    size_uncompressed_k: size_unc,
                    summary: summary.trim().to_string(),
                    description: desc.trim_end().to_string(),
                    md5: None,
                    sha: None,
                    sha512: None,
                    required: required.to_vec(),
                    conflicts: conflicts.to_vec(),
                    suggests: suggests.trim().to_string(),
                    repo: repo_name.to_string(),
                    frozen: false, // set later by PkgDb::mark_frozen once cfg is known
                });
            }
        }
    };

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("PACKAGE NAME:") {
            flush(
                &mut out, &cur_name, &cur_loc, cur_size, cur_size_unc, &cur_summary, &cur_desc,
                &cur_required, &cur_conflicts, &cur_suggests,
            );
            cur_name = Some(rest.trim().to_string());
            cur_loc.clear();
            cur_size = None;
            cur_size_unc = None;
            cur_summary.clear();
            cur_desc.clear();
            cur_required.clear();
            cur_conflicts.clear();
            cur_suggests.clear();
            in_desc = false;
        } else if let Some(rest) = line.strip_prefix("PACKAGE LOCATION:") {
            cur_loc = rest.trim().to_string();
            if !cur_loc.ends_with('/') {
                cur_loc.push('/');
            }
        } else if let Some(rest) = line.strip_prefix("PACKAGE REQUIRED:") {
            // slapt-get / SlackBuilds repos declare deps here (vanilla Slackware
            // trees omit it). Additive: parsed only when present.
            cur_required = parse_pkg_list(rest);
        } else if let Some(rest) = line.strip_prefix("PACKAGE CONFLICTS:") {
            // Packages that must not be co-installed (slapt-get style). Additive.
            cur_conflicts = parse_pkg_list(rest);
        } else if let Some(rest) = line.strip_prefix("PACKAGE SUGGESTS:") {
            // Optional companions / free-text note (slapt-get style). Kept raw,
            // informational only — never parsed into package names.
            cur_suggests = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("PACKAGE SIZE (compressed):") {
            cur_size = rest.split_whitespace().next().and_then(|n| n.parse().ok());
        } else if let Some(rest) = line.strip_prefix("PACKAGE SIZE (uncompressed):") {
            cur_size_unc = rest.split_whitespace().next().and_then(|n| n.parse().ok());
        } else if line.starts_with("PACKAGE DESCRIPTION:") {
            in_desc = true;
        } else if in_desc {
            // Description lines look like "name: text"; strip the prefix.
            let content = match line.find(':') {
                Some(idx) => line[idx + 1..].trim_start(),
                None => line,
            };
            if cur_summary.is_empty() && !content.is_empty() {
                cur_summary = content.to_string();
            }
            cur_desc.push_str(content);
            cur_desc.push('\n');
        }
    }
    flush(
        &mut out, &cur_name, &cur_loc, cur_size, cur_size_unc, &cur_summary, &cur_desc,
        &cur_required, &cur_conflicts, &cur_suggests,
    );
    out
}

fn parse_checksums(text: &str) -> HashMap<String, String> {
    parse_checksums_len(text, 32)
}

/// True if two CHECKSUMS.md5 bodies list the same packages with the same md5s.
///
/// Compares only the per-package checksum entries, so it is immune to header
/// lines, generation timestamps, comments, blank lines, ordering and transport
/// or whitespace noise — any of which can make a byte-for-byte comparison
/// wrongly report a change (e.g. a mirror that regenerates the file with a fresh
/// header on every request). Used by `check-updates`.
pub fn checksums_equal(a: &str, b: &str) -> bool {
    parse_checksums(a) == parse_checksums(b)
}

/// The same for two CHECKSUMS.sha512 bodies.
pub fn checksums_equal_sha512(a: &str, b: &str) -> bool {
    parse_checksums_len(a, 128) == parse_checksums_len(b, 128)
}

/// A path from CHECKSUMS or PACKAGES.TXT without "./", empty parts or
/// trailing "/", so "./slackware64/x//f.txz" and "slackware64/x/f.txz" match.
fn norm_path(path: &str) -> String {
    path.split('/').filter(|c| !c.is_empty() && *c != ".").collect::<Vec<_>>().join("/")
}

/// File name -> hash for names listed only once in a CHECKSUMS map. A name
/// listed twice (e.g. the same file name in slackware64/x and testing/) is
/// left out, so it is never matched by name alone.
fn unique_names(map: &HashMap<String, String>) -> HashMap<String, Option<String>> {
    let mut out: HashMap<String, Option<String>> = HashMap::new();
    for (path, hash) in map {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        out.entry(name).and_modify(|h| *h = None).or_insert_with(|| Some(hash.clone()));
    }
    out
}

/// The hash of the package at PATH (location + file name). A subtree's
/// PACKAGES.TXT gives the location from the tree's top
/// (./testing/packages/...) while its CHECKSUMS.md5 starts below it
/// (./packages/...), so PATH is tried without its leading directories too.
/// If no entry has any of these paths, the entry with the same file name,
/// when the name is listed only once.
fn checksum_for(
    map: &HashMap<String, String>,
    names: &HashMap<String, Option<String>>,
    path: &str,
    filename: &str,
) -> Option<String> {
    let mut rest = path;
    loop {
        if let Some(h) = map.get(rest) {
            return Some(h.clone());
        }
        match rest.split_once('/') {
            Some((_, tail)) if tail.contains('/') => rest = tail,
            _ => break,
        }
    }
    names.get(filename).cloned().flatten()
}

/// Parse a CHECKSUMS-style file mapping path -> hash (path as `norm_path`
/// gives it), keeping only entries whose hash is exactly `hexlen` characters
/// (32 for md5, 64 for sha256).
fn parse_checksums_len(text: &str, hexlen: usize) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let (Some(hash), Some(path)) = (parts.next(), parts.next()) else {
            continue;
        };
        if hash.len() != hexlen {
            continue;
        }
        let path = norm_path(path.trim());
        if path.ends_with(".txz") || path.ends_with(".tgz") {
            map.insert(path, hash.to_string());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
PACKAGE NAME:  bash-5.2.21-x86_64-3.txz
PACKAGE LOCATION:  ./slackware64/a
PACKAGE SIZE (compressed):  1820 K
PACKAGE DESCRIPTION:
bash: bash (sh-compatible shell)

PACKAGE NAME:  xfce4-panel-4.18.6-x86_64-1.txz
PACKAGE LOCATION:  ./slackware64/xfce
PACKAGE DESCRIPTION:
xfce4-panel: xfce4-panel (panel for Xfce)
";

    #[test]
    fn parses_blocks_with_series() {
        let pkgs = parse_packages_txt(SAMPLE, "slackware");
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0].id.name, "bash");
        assert_eq!(pkgs[0].series, "a");
        assert_eq!(pkgs[1].series, "xfce");
        // Vanilla Slackware PACKAGES.TXT has no PACKAGE REQUIRED -> no auto-deps.
        assert!(pkgs[0].required.is_empty());
        assert!(pkgs[1].required.is_empty());
    }

    #[test]
    fn captures_package_required_when_present() {
        // slapt-get / SlackBuilds style metadata: deps declared in PACKAGES.TXT.
        let sample = "\
PACKAGE NAME:  flatpak-1.18.0-x86_64-1alien.txz
PACKAGE LOCATION:  ./
PACKAGE REQUIRED:  bubblewrap,libostree,xdg-dbus-proxy
PACKAGE DESCRIPTION:
flatpak: flatpak (application sandboxing)

PACKAGE NAME:  bubblewrap-0.11.2-x86_64-2alien.txz
PACKAGE LOCATION:  ./
PACKAGE DESCRIPTION:
bubblewrap: bubblewrap (sandboxing tool)
";
        let pkgs = parse_packages_txt(sample, "alienbob");
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0].id.name, "flatpak");
        assert_eq!(pkgs[0].required, vec!["bubblewrap", "libostree", "xdg-dbus-proxy"]);
        // A package in the same repo without the field keeps empty deps.
        assert_eq!(pkgs[1].id.name, "bubblewrap");
        assert!(pkgs[1].required.is_empty());
    }

    #[test]
    fn captures_conflicts_and_suggests_when_present() {
        // slapt-get style: optional CONFLICTS / SUGGESTS fields in PACKAGES.TXT.
        let sample = "\
PACKAGE NAME:  foo-1.0-x86_64-1alien.txz
PACKAGE LOCATION:  ./
PACKAGE CONFLICTS:  bar,baz
PACKAGE SUGGESTS:  ffmpeg, libdvdcss
PACKAGE DESCRIPTION:
foo: foo (a thing)

PACKAGE NAME:  bar-2.0-x86_64-1alien.txz
PACKAGE LOCATION:  ./
PACKAGE DESCRIPTION:
bar: bar (another thing)
";
        let pkgs = parse_packages_txt(sample, "alienbob");
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0].id.name, "foo");
        assert_eq!(pkgs[0].conflicts, vec!["bar", "baz"]);
        assert_eq!(pkgs[0].suggests, "ffmpeg, libdvdcss");
        // Vanilla / fieldless packages keep both empty (purely additive parsing).
        assert_eq!(pkgs[1].id.name, "bar");
        assert!(pkgs[1].conflicts.is_empty());
        assert!(pkgs[1].suggests.is_empty());
    }

    fn test_repo(name: &str) -> Repo {
        Repo {
            name: name.into(),
            url: "https://m/slackware-current".into(),
            priority: 100,
            official: true,
            immutable: false,
            subtree: false,
            verify: None,
            credentials: None,
            insecure: false,
            dep: false,
            key: Vec::new(),
        }
    }

    // The real line from the 32-bit -current CHECKSUMS.md5 (2026-11-14),
    // next to the lines for the subtrees' own lists, which must not be taken.
    const CK: &str = "\
These are the MD5 message digests for the files in this directory.

MD5 message digest                Filename
2d590fe68c175c26aa869797eb228993  ./extra/PACKAGES.TXT
84b0ba4291bf68ffe27bbdf376b58188  ./PACKAGES.TXT
5cfe2812367d56605ffe1c5376679422  ./patches/PACKAGES.TXT
";

    #[test]
    fn listed_md5_is_only_the_repos_own_packages_txt() {
        assert_eq!(listed_packages_md5(CK).as_deref(), Some("84b0ba4291bf68ffe27bbdf376b58188"));
        // A subtree CHECKSUMS.md5 lists its own list as ./PACKAGES.TXT too.
        assert_eq!(
            listed_packages_md5("5CFE2812367D56605FFE1C5376679422  ./PACKAGES.TXT\n").as_deref(),
            Some("5cfe2812367d56605ffe1c5376679422")
        );
        assert_eq!(listed_packages_md5("2d590fe68c175c26aa869797eb228993  ./extra/PACKAGES.TXT\n"), None);
        assert_eq!(listed_packages_md5("nothexnothexnothexnothexnothexno  ./PACKAGES.TXT\n"), None);
        assert_eq!(listed_packages_md5(""), None);
    }

    #[test]
    fn a_package_list_not_the_one_listed_is_a_mismatch() {
        let good = b"PACKAGES.TXT;  Sat Nov 14 22:39:03 UTC 2026\n";
        let ck = format!("{:x}  ./PACKAGES.TXT\n", <md5::Md5 as md5::Digest>::digest(good));
        assert_eq!(packages_consistency(good, &ck), Consistency::Match);
        // What the i686 box got: an old list with a current CHECKSUMS.md5.
        let stale = b"PACKAGES.TXT;  Sat Nov  2 21:19:54 UTC 2024\n";
        assert!(matches!(packages_consistency(stale, &ck), Consistency::Mismatch { .. }));
        // A repo that lists no PACKAGES.TXT cannot be checked.
        assert_eq!(packages_consistency(stale, "abc  ./foo.txz\n"), Consistency::NotListed);
    }

    #[test]
    fn cached_consistency_reads_the_cache() {
        let root = std::env::temp_dir().join("slacker_consistency_test");
        let _ = std::fs::remove_dir_all(&root);
        let r = test_repo("slackware");
        assert_eq!(cached_consistency(&r, &root), None); // nothing cached
        let dir = r.cache_subdir(&root);
        std::fs::create_dir_all(&dir).unwrap();
        let good = b"current list\n";
        std::fs::write(dir.join(PACKAGES_TXT), good).unwrap();
        std::fs::write(
            dir.join(CHECKSUMS),
            format!("{:x}  ./PACKAGES.TXT\n", <md5::Md5 as md5::Digest>::digest(good)),
        )
        .unwrap();
        assert_eq!(cached_consistency(&r, &root), Some(Consistency::Match));
        std::fs::write(dir.join(PACKAGES_TXT), b"old list\n").unwrap();
        assert!(matches!(cached_consistency(&r, &root), Some(Consistency::Mismatch { .. })));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_sha512_list_checks_packages_txt_too() {
        let root = std::env::temp_dir().join(format!("slacker_sha512_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let r = test_repo("slackware");
        let dir = r.cache_subdir(&root);
        std::fs::create_dir_all(&dir).unwrap();
        let good = b"current list\n";
        let h = crate::download::sha512_bytes(good).unwrap();
        let ck = format!("{h}  ./PACKAGES.TXT\n{h}  ./a/foo-1-x86_64-1.txz\n");
        assert_eq!(listed_hash(&ck, "PACKAGES.TXT", 128).as_deref(), Some(h.as_str()));
        assert_eq!(listed_hash(&ck, "PACKAGES.TXT", 32), None, "an md5-length look-up ignores it");
        assert_eq!(packages_consistency_sha512(good, &ck), Consistency::Match);
        assert!(matches!(packages_consistency_sha512(b"old list\n", &ck), Consistency::Mismatch { .. }));
        // Only CHECKSUMS.sha512 in the cache: it alone decides.
        std::fs::write(dir.join(PACKAGES_TXT), good).unwrap();
        std::fs::write(dir.join(CHECKSUMS_SHA512), &ck).unwrap();
        assert_eq!(cached_consistency(&r, &root), Some(Consistency::Match));
        std::fs::write(dir.join(PACKAGES_TXT), b"old list\n").unwrap();
        assert!(matches!(cached_consistency(&r, &root), Some(Consistency::Mismatch { .. })));
        // Both lists: a mismatch in either counts, even when md5 matches.
        let old = b"old list\n";
        std::fs::write(dir.join(CHECKSUMS), format!("{:x}  ./PACKAGES.TXT\n", <md5::Md5 as md5::Digest>::digest(old))).unwrap();
        assert!(matches!(cached_consistency(&r, &root), Some(Consistency::Mismatch { .. })));
        // The per-package map takes 128-character hashes only.
        assert_eq!(parse_checksums_len(&ck, 128).get("a/foo-1-x86_64-1.txz"), Some(&h));
        assert!(parse_checksums(&ck).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn without_sha512_a_cached_sha512_list_is_dropped() {
        // upgrade-dist refreshes without CHECKSUMS.sha512: one left by an
        // earlier update must not be used next to the new lists.
        let root = std::env::temp_dir().join(format!("slacker_sha512_drop_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let srv = root.join("srv");
        std::fs::create_dir_all(&srv).unwrap();
        let list = b"PACKAGES.TXT;  Mon Nov 30 18:00:00 UTC 2026\n";
        std::fs::write(srv.join(PACKAGES_TXT), list).unwrap();
        let h = crate::download::sha512_bytes(list).unwrap();
        std::fs::write(srv.join(CHECKSUMS_SHA512), format!("{h}  ./PACKAGES.TXT\n")).unwrap();
        let mut r = test_repo("t");
        r.url = format!("file://{}", srv.display());
        let cache = root.join("cache");
        update_repo_with(&r, &cache, false, true, &mut |_, _| true, true).unwrap();
        assert!(meta_path(&r, &cache, CHECKSUMS_SHA512).exists(), "fetched by update");
        update_repo_with(&r, &cache, false, true, &mut |_, _| true, false).unwrap();
        assert!(!meta_path(&r, &cache, CHECKSUMS_SHA512).exists(), "dropped without it");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn series_extraction() {
        assert_eq!(series_from_location("./slackware64/ap/"), "ap");
        assert_eq!(series_from_location("./patches/packages/"), "packages");
        assert_eq!(series_from_location("./"), "");
    }

    #[test]
    fn official_arch_subdir_picks_arch_dir() {
        let dir = std::env::temp_dir().join("slacker_archsub_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 64-bit: locations under ./slackware64/, with extras present too
        std::fs::write(
            dir.join(PACKAGES_TXT),
            "PACKAGE LOCATION:  ./extra/foo\nPACKAGE LOCATION:  ./slackware64/a\n",
        )
        .unwrap();
        assert_eq!(official_arch_subdir(&dir), Some("slackware64".to_string()));
        // 32-bit naming
        std::fs::write(dir.join(PACKAGES_TXT), "PACKAGE LOCATION:  ./slackware/a\n").unwrap();
        assert_eq!(official_arch_subdir(&dir), Some("slackware".to_string()));
        // a flat repo (no slackware*/ toplevel) yields none
        std::fs::write(dir.join(PACKAGES_TXT), "PACKAGE LOCATION:  ./pkg/a\n").unwrap();
        assert_eq!(official_arch_subdir(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_checksums_ok() {
        let cs = "d41d8cd98f00b204e9800998ecf8427e  ./a/bash-5.2.21-x86_64-3.txz\nbad\n";
        let m = parse_checksums(cs);
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn same_file_name_in_two_dirs_gets_its_own_md5() {
        let dir = std::env::temp_dir().join(format!("slacker-samename-{}", std::process::id()));
        let r = test_repo("slackware");
        let sub = r.cache_subdir(&dir);
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join(PACKAGES_TXT), "\
PACKAGE NAME:  xf86-video-dummy-0.4.1-x86_64-3.txz
PACKAGE LOCATION:  ./slackware64/x

PACKAGE NAME:  solo-1-x86_64-1.txz
PACKAGE LOCATION:  ./elsewhere

PACKAGE NAME:  twice-1-x86_64-1.txz
PACKAGE LOCATION:  ./elsewhere
").unwrap();
        std::fs::write(sub.join(CHECKSUMS), "\
11111111111111111111111111111111  ./slackware64/x/xf86-video-dummy-0.4.1-x86_64-3.txz
22222222222222222222222222222222  ./testing/packages/xorg-server-beta/xf86-video-dummy-0.4.1-x86_64-3.txz
33333333333333333333333333333333  ./other/solo-1-x86_64-1.txz
44444444444444444444444444444444  ./a/twice-1-x86_64-1.txz
55555555555555555555555555555555  ./b/twice-1-x86_64-1.txz
").unwrap();
        let pkgs = load_repo(&r, &dir, "x86_64").unwrap();
        let md5 = |f: &str| pkgs.iter().find(|p| p.filename == f).unwrap().md5.clone();
        assert_eq!(md5("xf86-video-dummy-0.4.1-x86_64-3.txz").as_deref(), Some("11111111111111111111111111111111"));
        // Path differs but the name is listed once: taken by name, as before.
        assert_eq!(md5("solo-1-x86_64-1.txz").as_deref(), Some("33333333333333333333333333333333"));
        // Path differs and the name is listed twice: no md5 rather than a wrong one.
        assert_eq!(md5("twice-1-x86_64-1.txz"), None);
        // check-updates sees a change in the testing copy alone.
        let a = std::fs::read_to_string(sub.join(CHECKSUMS)).unwrap();
        assert!(!checksums_equal(&a, &a.replace("2222", "9999")));
        // A subtree: locations from the tree's top, CHECKSUMS from below it.
        let t = test_repo("testing");
        let tsub = t.cache_subdir(&dir);
        std::fs::create_dir_all(&tsub).unwrap();
        std::fs::write(tsub.join(PACKAGES_TXT), "\
PACKAGE NAME:  same-1-x86_64-1.txz
PACKAGE LOCATION:  ./testing/packages/one

PACKAGE NAME:  same-1-x86_64-1.txz
PACKAGE LOCATION:  ./testing/packages/two
").unwrap();
        std::fs::write(tsub.join(CHECKSUMS), "\
66666666666666666666666666666666  ./packages/one/same-1-x86_64-1.txz
77777777777777777777777777777777  ./packages/two/same-1-x86_64-1.txz
").unwrap();
        let tp = load_repo(&t, &dir, "x86_64").unwrap();
        let by_loc = |l: &str| tp.iter().find(|p| p.location.contains(l)).unwrap().md5.clone();
        assert_eq!(by_loc("one").as_deref(), Some("66666666666666666666666666666666"));
        assert_eq!(by_loc("two").as_deref(), Some("77777777777777777777777777777777"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Fetch and parse the `.dep` file that sits next to a package in the repo, if
/// present. Each non-comment line names one dependency package. The `.dep`
/// shares the package's stem (its `name-version-arch-build` tag) with a `.dep`
/// extension, in the same location. A missing file (404) yields no deps.
pub fn fetch_dep(repo: &Repo, avail: &AvailPkg) -> Vec<String> {
    if !reads_dep_files(repo) {
        return avail.required.clone();
    }
    let url = dep_url(repo, avail);
    let cached = dep_cache().lock().ok().and_then(|c| c.get(&url).cloned());
    let from_dep = match cached {
        Some(v) => v,
        None => {
            let v = read_dep(&url);
            if let Ok(mut c) = dep_cache().lock() {
                c.insert(url, v.clone());
            }
            v
        }
    };
    // A per-package `.dep` is authoritative. Only when the repo ships none (the
    // fetch 404s or is empty) do we fall back to the names declared in
    // PACKAGES.TXT via `PACKAGE REQUIRED:` (slapt-get / SlackBuilds repos). For
    // vanilla Slackware trees both are empty -> no auto-deps, which is correct.
    if from_dep.is_empty() {
        avail.required.clone()
    } else {
        from_dep
    }
}

/// Whether `.dep` files are asked for from this repo: every repo except the
/// official tree and its subtrees, which have none, unless their line carries
/// the (undocumented) `dep` flag. See `Repo::dep`.
pub fn reads_dep_files(repo: &Repo) -> bool {
    repo.dep || !(repo.official || repo.subtree)
}

fn dep_url(repo: &Repo, avail: &AvailPkg) -> String {
    repo.join_url(&format!("{}{}.dep", avail.location, avail.id.tag()))
}

/// The names in a `.dep`; a missing or unreadable one is an empty list.
fn read_dep(url: &str) -> Vec<String> {
    match crate::download::get_bytes(url) {
        Ok(bytes) => parse_dep(&String::from_utf8_lossy(&bytes)),
        Err(_) => Vec::new(),
    }
}

/// `.dep` contents already read in this run, by URL, so each is fetched once.
fn dep_cache() -> &'static std::sync::Mutex<HashMap<String, Vec<String>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Vec<String>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Read the `.dep` of every package in `pkgs`, up to `workers` at a time, so
/// that `fetch_dep` finds them in memory instead of asking the server one by
/// one while the plan is built. `progress(done, total)` is called on the
/// caller's thread after each one.
pub fn prefetch_deps(pkgs: &[(&Repo, &AvailPkg)], workers: usize, mut progress: impl FnMut(usize, usize)) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let urls: Vec<String> = {
        let cache = dep_cache().lock().ok();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        pkgs.iter()
            .filter(|(r, _)| reads_dep_files(r))
            .map(|(r, p)| dep_url(r, p))
            .filter(|u| cache.as_ref().is_none_or(|c| !c.contains_key(u)) && seen.insert(u.clone()))
            .collect()
    };
    let total = urls.len();
    if total == 0 {
        return;
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        for _ in 0..workers.clamp(1, total) {
            let (tx, next, urls) = (tx.clone(), &next, &urls);
            s.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= total {
                    break;
                }
                let v = read_dep(&urls[i]);
                if let Ok(mut c) = dep_cache().lock() {
                    c.insert(urls[i].clone(), v);
                }
                let _ = tx.send(());
            });
        }
        drop(tx);
        let mut done = 0usize;
        while rx.recv().is_ok() {
            done += 1;
            progress(done, total);
        }
    });
}

/// Parse a comma-separated PACKAGES.TXT package-NAME list — shared by
/// `PACKAGE REQUIRED:`, `PACKAGE CONFLICTS:` and `PACKAGE SUGGESTS:`. On
/// Slackware repos these are plain names; the slapt-get spec also permits a
/// trailing version constraint (`name >= 1.2`) and `a|b` alternatives, so we
/// defensively drop the constraint and take the first alternative. `%README%`
/// and blanks are skipped.
fn parse_pkg_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|tok| {
            let tok = tok.trim();
            // First alternative of `a|b|c`.
            let tok = tok.split('|').next().unwrap_or(tok).trim();
            // Drop a trailing version constraint: name>=1.2, name = 1.2, name<3 ...
            tok.split(['>', '<', '=', ' ', '\t'])
                .next()
                .unwrap_or(tok)
                .trim()
        })
        .filter(|s| !s.is_empty() && *s != "%README%")
        .map(String::from)
        .collect()
}

/// Parse `.dep` contents: one dependency package name per line, `#` comments
/// and blank lines ignored.
pub fn parse_dep(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| match l.find('#') {
            Some(i) => &l[..i],
            None => l,
        })
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod older_list_tests {
    use super::*;

    fn cached(name: &str, text: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("slacker_older_{}_{name}", std::process::id()));
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn list_date_label_formats_the_header_date() {
        assert_eq!(list_date_label("Tue Nov 24 10:00:00 UTC 2026").as_deref(), Some("2026-11-24 10:00"));
        assert_eq!(list_date_label("Wed Jun  4 08:05:59 UTC 2025").as_deref(), Some("2025-06-04 08:05"));
        assert_eq!(list_date_label("Tue Nov 24 10:00:00 2026"), None);
        assert_eq!(list_date_label("not a date"), None);
    }

    #[test]
    fn only_a_strictly_older_dated_list_is_reported() {
        let old = cached("old", "PACKAGES.TXT;  Tue Nov 24 00:58:54 UTC 2026\n\nPACKAGE NAME:  a-1-x86_64-1.txz\n");
        // Older: reported with both dates as written.
        let back = list_went_back(b"PACKAGES.TXT;  Mon Nov 17 10:00:00 UTC 2026\n", &old);
        assert_eq!(
            back,
            Some(("Mon Nov 17 10:00:00 UTC 2026".into(), "Tue Nov 24 00:58:54 UTC 2026".into()))
        );
        // Same date and newer: taken as before.
        assert_eq!(list_went_back(b"PACKAGES.TXT;  Tue Nov 24 00:58:54 UTC 2026\n", &old), None);
        assert_eq!(list_went_back(b"PACKAGES.TXT;  Wed Nov 25 08:00:00 UTC 2026\n", &old), None);
        // No readable date on the new side, or no cache at all: nothing to compare.
        assert_eq!(list_went_back(b"PACKAGE NAME:  a-1-x86_64-1.txz\n", &old), None);
        assert_eq!(
            list_went_back(b"PACKAGES.TXT;  Mon Nov 17 10:00:00 UTC 2026\n", Path::new("/nonexistent/PACKAGES.TXT")),
            None
        );
        let undated = cached("undated", "PACKAGE NAME:  a-1-x86_64-1.txz\n");
        assert_eq!(list_went_back(b"PACKAGES.TXT;  Mon Nov 17 10:00:00 UTC 2026\n", &undated), None);
        let _ = std::fs::remove_file(old);
        let _ = std::fs::remove_file(undated);
    }
}

#[cfg(test)]
mod dep_tests {
    use super::parse_dep;
    #[test]
    fn parses_names_and_skips_noise() {
        let text = "aubio\n# a comment\n\nliblo   \nlilv # inline\n";
        assert_eq!(parse_dep(text), vec!["aubio", "liblo", "lilv"]);
    }

    #[test]
    fn parse_pkg_list_is_format_tolerant() {
        use super::parse_pkg_list;
        // The common case on Slackware repos: plain, comma-separated names.
        assert_eq!(
            parse_pkg_list("bubblewrap,libostree,xdg-dbus-proxy"),
            vec!["bubblewrap", "libostree", "xdg-dbus-proxy"]
        );
        // Defensive against the slapt spec: version constraints dropped, the
        // first `a|b` alternative taken, %README% and blanks skipped, spaces ok.
        assert_eq!(
            parse_pkg_list("glibc >= 2.2, foo|bar, %README%, , baz<3"),
            vec!["glibc", "foo", "baz"]
        );
        assert!(parse_pkg_list("").is_empty());
        // Real-world: slackware.lngn.net's DankMaterialShell PACKAGE REQUIRED line
        // — plain comma-separated names, no spaces after the commas.
        assert_eq!(
            parse_pkg_list(
                "brightnessctl,cava,cliphist,colloid-gtk-theme,colloid-icon-theme,\
                 dgop,gammastep,material-design-icons,matugen,quickshell,wl-clipboard"
            ),
            vec![
                "brightnessctl",
                "cava",
                "cliphist",
                "colloid-gtk-theme",
                "colloid-icon-theme",
                "dgop",
                "gammastep",
                "material-design-icons",
                "matugen",
                "quickshell",
                "wl-clipboard",
            ]
        );
    }
}

#[cfg(test)]
mod arch_tests {
    use super::arch_compatible;

    #[test]
    fn accepts_native_noarch_fw_x86() {
        assert!(arch_compatible("x86_64", "x86_64"));
        assert!(arch_compatible("noarch", "x86_64"));
        assert!(arch_compatible("fw", "x86_64"));   // firmware (ipw2200-fw, zd1211-firmware)
        assert!(arch_compatible("x86", "x86_64"));   // 32-bit headers (kernel-headers)
    }

    #[test]
    fn rejects_genuine_32bit_binaries_on_64() {
        assert!(!arch_compatible("i586", "x86_64"));
        assert!(!arch_compatible("i686", "x86_64"));
        assert!(!arch_compatible("aarch64", "x86_64"));
    }

    #[test]
    fn keeps_whole_32bit_family_on_32bit() {
        // The base detects as i586 but the kernel and many packages are i686;
        // both must stay in the available list (this was the 32-bit bug).
        assert!(arch_compatible("i586", "i586"));
        assert!(arch_compatible("i686", "i586")); // i686 kernel on i586 base
        assert!(arch_compatible("i586", "i686"));
        assert!(arch_compatible("noarch", "i586"));
        assert!(arch_compatible("x86", "i586")); // kernel-headers
        assert!(arch_compatible("fw", "i686")); // firmware
        // A genuine 64-bit package still does not belong on a 32-bit system.
        assert!(!arch_compatible("x86_64", "i586"));
    }
}

#[cfg(test)]
mod lossy_tests {
    use super::read_text_lossy;

    #[test]
    fn reads_non_utf8_without_failing() {
        // PACKAGES.TXT may carry Latin-1 bytes (e.g. 0xE9 = é in a name).
        let dir = std::env::temp_dir();
        let path = dir.join("slacker_lossy_test.txt");
        std::fs::write(&path, b"PACKAGE NAME:  caf\xe9-1.0-x86_64-1.txz\n").unwrap();
        let text = read_text_lossy(&path).unwrap();
        assert!(text.contains("PACKAGE NAME:"));
        assert!(text.contains("1.0-x86_64-1")); // parsed despite the bad byte
        let _ = std::fs::remove_file(&path);
    }
}
