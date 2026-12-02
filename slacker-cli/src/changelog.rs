//! `check-updates` and `show-changelog`, driven by ChangeLog.txt.

use crate::config::Repo;
use crate::download;
use crate::repo;
use std::path::Path;

/// Pick the repo whose ChangeLog we track: the official one, else highest
/// priority.
pub fn changelog_repo(repos: &[Repo]) -> Option<&Repo> {
    repos
        .iter()
        .find(|r| r.official)
        .or_else(|| repos.iter().max_by_key(|r| r.priority))
}

/// Return the cached ChangeLog.txt contents, if present.
pub fn cached_changelog(repo_: &Repo, cache_root: &Path) -> Option<String> {
    repo::read_text_lossy(&repo::meta_path(repo_, cache_root, repo::CHANGELOG)).ok()
}

pub enum UpdateStatus {
    UpToDate,
    Pending,
    /// Nothing cached to compare against — the repo has never been updated.
    /// An update will fetch it for the first time.
    Unknown,
    /// The repo's metadata could not be fetched (bad URL, 404, DNS, timeout).
    /// Distinct from `Unknown`: there is nothing "new" waiting, the repo simply
    /// cannot be read, and an update will fail rather than bring anything in.
    /// Conflating the two makes `update` promise a fetch it already knows will
    /// not happen.
    Unreachable,
}

/// Check a single repo for pending updates, working for official and external
/// repos alike.
///
/// The official (tracked) repo is the only one whose ChangeLog `update`
/// maintains, so only it uses the cheap ChangeLog comparison. Every other repo
/// is checked against its CHECKSUMS.md5 — which `update` does refresh — even if
/// a ChangeLog happens to be cached for it (e.g. from `show-changelog repo`);
/// otherwise that stale, never-refreshed ChangeLog would report "pending"
/// forever. The CHECKSUMS comparison looks only at the per-package md5 entries,
/// so a regenerated header or transport noise never causes a false "pending".
/// Returns Unknown if the repo has never been updated (nothing cached), and
/// Unreachable if its metadata could not be fetched — two different situations
/// that callers must not present as the same thing.
pub fn check_repo_updates(repo_: &Repo, cache_root: &Path, check_consistency: bool) -> UpdateStatus {
    // A cached PACKAGES.TXT that does not match the md5 in the cached
    // CHECKSUMS.md5 came from a mirror serving files from different moments.
    // The ChangeLog/CHECKSUMS may already be current, so the comparisons below
    // would call it up-to-date forever; report it pending so `update` fetches
    // it again.
    if check_consistency
        && matches!(repo::cached_consistency(repo_, cache_root), Some(repo::Consistency::Mismatch { .. }))
    {
        return UpdateStatus::Pending;
    }
    // Cheap path: compare ChangeLog, but only for the tracked (official) repo
    // whose ChangeLog `update` actually keeps current.
    if repo_.official {
        if let Some(local_cl) = cached_changelog(repo_, cache_root) {
            return match download::get_bytes(&repo_.join_url(repo::CHANGELOG)) {
                Ok(b) => {
                    if String::from_utf8_lossy(&b) == local_cl {
                        UpdateStatus::UpToDate
                    } else {
                        UpdateStatus::Pending
                    }
                }
                Err(_) => UpdateStatus::Unreachable,
            };
        }
    }
    // Uniform path: compare the (smaller) CHECKSUMS.md5 against the cached copy,
    // by its package md5 entries so headers/timestamps/ordering don't matter.
    // Every successfully-updated repo caches CHECKSUMS, and `update` refreshes
    // it, so after an update this reliably returns UpToDate.
    // A repo that ships CHECKSUMS.sha512 but no CHECKSUMS.md5 is compared by
    // its CHECKSUMS.sha512 the same way.
    let md5_cached = repo::meta_path(repo_, cache_root, repo::CHECKSUMS);
    let sha512_cached = repo::meta_path(repo_, cache_root, repo::CHECKSUMS_SHA512);
    let (list, cached, equal): (&str, _, fn(&str, &str) -> bool) = if md5_cached.exists() || !sha512_cached.exists() {
        (repo::CHECKSUMS, md5_cached, repo::checksums_equal)
    } else {
        (repo::CHECKSUMS_SHA512, sha512_cached, repo::checksums_equal_sha512)
    };
    let Ok(local) = std::fs::read(&cached) else {
        return UpdateStatus::Unknown; // never updated — nothing to compare
    };
    match download::get_bytes(&repo_.join_url(list)) {
        Ok(remote) => {
            if equal(
                &String::from_utf8_lossy(&local),
                &String::from_utf8_lossy(&remote),
            ) {
                UpdateStatus::UpToDate
            } else {
                UpdateStatus::Pending
            }
        }
        Err(_) => UpdateStatus::Unreachable,
    }
}
