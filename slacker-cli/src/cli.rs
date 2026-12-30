//! Command-line definition: the top-level `Cli` and every subcommand.

use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// Help colouring that matches slacker's own palette: blue section headers and
/// usage, cyan command/flag literals, white placeholders. clap only emits these
/// on a real TTY (and honours NO_COLOR), the same rule the rest of the tool uses.
const HELP_STYLES: clap::builder::Styles = clap::builder::Styles::styled()
    .header(clap::builder::styling::AnsiColor::Blue.on_default().bold())
    .usage(clap::builder::styling::AnsiColor::Blue.on_default().bold())
    .literal(clap::builder::styling::AnsiColor::Cyan.on_default())
    .placeholder(clap::builder::styling::AnsiColor::White.on_default());

/// Under every command's own --help: where the options go.
pub(crate) const OPTIONS_PLACE: &str =
    "Global options go anywhere on the line; this command's own options go after its name.";

#[derive(Parser)]
#[command(
    name = "slacker",
    version,
    about = "A real Slackware package manager written in Rust",
    after_help = "Global options go anywhere on the line, before or after the command;\n\
                  a command's own options go after the command.\n\
                  Run `slacker <command> --help` for the full description and examples.",
    styles = HELP_STYLES
)]
pub(crate) struct Cli {
    /// Directory holding the plain-text config files.
    #[arg(long, global = true, default_value = "/etc/slacker", help_heading = "Global options")]
    pub(crate) config_dir: PathBuf,

    /// Assume "yes" to confirmation prompts.
    #[arg(short = 'y', long, global = true, help_heading = "Global options")]
    pub(crate) yes: bool,

    /// Show what would happen without changing the system.
    #[arg(long, global = true, help_heading = "Global options")]
    pub(crate) dry_run: bool,

    /// Do not read .dep files / pull in dependencies for this run.
    #[arg(long, global = true, help_heading = "Global options")]
    pub(crate) no_deps: bool,

    #[command(subcommand)]
    pub(crate) command: Cmd,
}

#[derive(Subcommand)]
pub(crate) enum Cmd {
    /// Refresh metadata from every repo. `update gpg` imports repo GPG keys.
    ///
    /// The first time a repo's GPG-KEY is seen it is pinned and its fingerprint
    /// shown: compare it with the one the publisher gives. With `key=` on the
    /// repo's line the key is checked against it first, and a new key that
    /// `key=` names replaces the pin. A key that changes otherwise freezes the
    /// repo (see `trust-repo`). A repo with a pinned key is not used while its
    /// list is unsigned or signed by a key that expired or was revoked.
    /// `update gpg` does only the key step.
    ///
    /// `--force` fetches every repo again, the ones that look up to date too
    /// (frozen repos stay skipped); everything else is as in a normal update.
    ///
    /// `update REPO...` (`lngn` or `@lngn`) checks and refreshes only the repos
    /// named, without asking which; a name that is no active repo cancels the
    /// command. Without names every repo is checked and you choose.
    Update {
        /// Repos to refresh (`lngn` or `@lngn`); none means every repo.
        /// `gpg` alone: import the repos' GPG keys instead.
        #[arg(value_name = "REPO|gpg")]
        names: Vec<String>,
        /// Fetch every repo again, even those that look up to date.
        #[arg(long)]
        force: bool,
    },
    /// Find a package by exact name; `--partial` lists every name containing it.
    ///
    /// Case-insensitive. The exact name by default; with `--partial`, or `SEARCH=partial` in
    /// slacker.conf, every package whose name contains the word. Only package
    /// names are searched, never descriptions or files.
    Search {
        /// List every package whose name contains NAME.
        #[arg(long, conflicts_with = "exact")]
        partial: bool,
        /// Match the exact name only, whatever SEARCH says in slacker.conf.
        #[arg(long)]
        exact: bool,
        /// The package name to look for.
        #[arg(value_name = "NAME")]
        pattern: String,
    },
    /// Find which package ships a file (uses MANIFEST).
    FileSearch {
        /// A file name, or the end of a path (e.g. `bin/ls`).
        filename: String,
    },
    /// Show details and per-repo candidates for a package.
    Info {
        /// The package name.
        name: String,
        /// Every dependency of each repo's build, all levels down, with what is
        /// installed, in one table per repo. Read only, changes nothing.
        #[arg(long, conflicts_with = "rdeps")]
        tree: bool,
        /// The packages that list NAME in their `PACKAGE REQUIRED:` line, one
        /// table per repo. Reads only each repo's PACKAGES.TXT: a repo that does
        /// not list its dependencies there correctly gives a wrong answer.
        #[arg(long)]
        rdeps: bool,
    },
    /// List configured repositories and their priorities.
    ///
    /// Shows each repo's priority, verify policy, and how many installed
    /// packages came from it.
    ListRepos,
    /// Health-check the whole setup and report what to do next — the setup doctor.
    ///
    /// Runs even when the configuration is broken, since diagnosing that is its
    /// job. Checks the environment (pkgtools and helper tools on PATH, config-file
    /// syntax), then mirror, repos, priorities, verification, GPG keys, metadata
    /// freshness, blacklist, the package admin dir, installed-package sources,
    /// pending `.new` configs, upgrades and installs that did not finish (fixed
    /// with `fix-upgrade`), running programs that still use replaced files (as
    /// root), and (if online) reachability and updates.
    Status,
    /// Install new packages (refuses already-installed ones).
    Install {
        /// Package names or patterns: a name, part of a name, `name=` for exactly that name, a series, `repo:name`, `@repo` or `@_tag` (see PATTERNS in slacker(8)).
        patterns: Vec<String>,
    },
    /// Upgrade installed packages to the newest available revision.
    Upgrade {
        /// Package names or patterns: a name, part of a name, `name=` for exactly that name, a series, `repo:name`, `@repo` or `@_tag` (see PATTERNS in slacker(8)).
        patterns: Vec<String>,
    },
    /// Reinstall installed packages with the version the repo offers now.
    ///
    /// The repo's version and build may differ from the installed one; the
    /// plan then shows it as old -> new, and asks before anything changes.
    Reinstall {
        /// Package names or patterns: a name, part of a name, `name=` for exactly that name, a series, `repo:name`, `@repo` or `@_tag` (see PATTERNS in slacker(8)).
        patterns: Vec<String>,
    },
    /// Remove installed packages.
    Remove {
        /// Package names or patterns: a name, part of a name, `name=` for exactly that name, a series, `repo:name`, `@repo` or `@_tag` (see PATTERNS in slacker(8)). A series is taken only as `series/`.
        patterns: Vec<String>,
    },
    /// Revert an official package to a previous -current version (rollback).
    ///
    /// Lists the package's earlier versions recorded in the system's
    /// removed-packages, lets you pick one, then fetches that exact build from
    /// the cumulative -current archive (GPG-verified against the pinned Slackware
    /// key) and downgrades to it with `upgradepkg --reinstall`. Official packages
    /// only (the archive does not carry third-party repos), and only on -current.
    RevertPkg {
        /// The official package to revert.
        name: String,
    },
    /// Finish upgrades and installs the pkgtools did not finish (power loss, crash).
    ///
    /// Finds the `<pkg>-upgraded-<time>` records upgradepkg leaves in the
    /// package DB when it stops halfway, and runs the steps it did not finish,
    /// with the pkgtools: `upgradepkg --install-new --reinstall`, `removepkg`
    /// of the record, `upgradepkg --reinstall`. You choose the package from the
    /// repos' candidates (or only the record is removed when nothing would be
    /// deleted). A record with no file list, or one whose install script did
    /// not run (an install cut off), is fixed with one `upgradepkg --reinstall`;
    /// for a directory installpkg left in the root, the commands to remove it
    /// are printed. Asks first; refuses while a pkgtool runs.
    FixUpgrade,
    /// List running programs that still use files an upgrade replaced.
    ///
    /// After an upgrade, a program that was already running keeps the old
    /// program and libraries it had loaded. This lists those processes with the
    /// packages of those files (removed packages first, with how many files of
    /// each) and their command line, so you can restart them. Only
    /// files listed in a pkgtools record count; a reinstall of the same build is
    /// not reported. Programs and shared libraries only: scripts are not seen.
    /// Changes nothing; run as root. Exit status 100 when something is found.
    CheckRestart,
    /// Download package files without installing them.
    ///
    /// Saved to the cache by default, or to a directory given with -o/--output.
    Download {
        /// Package names or patterns: a name, part of a name, `name=` for exactly that name, a series, `repo:name`, `@repo` or `@_tag` (see PATTERNS in slacker(8)).
        patterns: Vec<String>,
        /// Directory to save into (default: the slacker package cache).
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Upgrade every installed package that has a newer revision.
    UpgradeAll,
    /// Distribution upgrade: 15.0 to -current or next stable.
    ///
    /// Migrate a Slackware 15.0 system to -current (or to the next stable).
    /// UNLIKE every other command it deliberately ignores source priority and
    /// the blacklist and takes the target distribution's version of every
    /// package.
    ///
    /// TARGET is where you are going, not where you are: `current` for the
    /// rolling release, or a newer stable version like `15.1`. The running
    /// release is read from /etc/os-release; the target comes from this argument
    /// (not your mirror), and upgrade-dist re-points the mirror and repos itself.
    ///
    /// Allowed directions only: 15.0 -> -current, and 15.0 -> a newer stable.
    /// Every other direction (running on -current, going backward, an unknown
    /// release) is refused. After a typed point-of-no-return confirmation it
    /// writes an escape-kit template, re-points the mirror and every mirror/
    /// subtree repo, comments out un-re-pointable third-party repos, empties the
    /// blacklist, then upgrades every installed package to the target (core
    /// first, the GnuPG chain last), runs install-new + clean-system + a second
    /// pass, and ends with a kernel/boot reminder. --dry-run shows it all and
    /// changes nothing; --yes runs non-interactively.
    UpgradeDist {
        /// Where to upgrade TO: `current` or a newer stable version (e.g. `15.1`).
        target: String,
    },
    /// Install the repos' packages that aren't installed yet.
    ///
    /// The "fill what's missing" counterpart to `install @repo`: catches
    /// packages new to the distribution and ones you removed, correct across any
    /// number of updates. Honours source/tag priority and the blacklist (frozen
    /// packages are skipped); a newer build/version of an installed package is an
    /// upgrade (use `upgrade-all`), not new. Default: official repo(s) only; name
    /// repos to use those instead.
    InstallNew {
        /// Repos to take the new packages from (default: the official repos).
        repos: Vec<String>,
    },
    /// Remove installed packages no longer in the official baseline.
    ///
    /// The baseline is the official repo plus any `immutable` repo.
    /// slackpkg-style: a package the distribution dropped is removed even if a
    /// third-party repo still ships the name. Kept by the blacklist, an
    /// `IGNORE_TAGS` build tag, or an immutable repo.
    CleanSystem,
    /// Delete downloaded package files from the cache.
    ///
    /// Repo metadata and GPG keys are never touched. Optionally limit to named
    /// repos.
    CleanCache {
        /// Repos whose cached packages to delete (default: all).
        repos: Vec<String>,
    },
    /// Handle leftover *.new configuration files.
    NewConfig,
    /// Check every configured repo for pending updates (exit 100 if any).
    CheckUpdates,
    /// Print a repo's ChangeLog, fetched from the repo.
    ///
    /// With no argument, the official (tracked) repo; name a repo to show that one
    /// instead. A cached copy is shown only when the repo cannot be reached.
    ShowChangelog {
        /// The repo whose ChangeLog to print (default: the official repo).
        repo: Option<String>,
    },
    /// Show a chronological log of package changes, newest first.
    ///
    /// Installed, upgraded and removed, and when. Derived from the pkgtools
    /// admin directories, so it also reflects changes made outside slacker.
    History {
        /// Limit to a single package name.
        name: Option<String>,
        /// Show only the most recent N events.
        #[arg(long)]
        last: Option<usize>,
        /// Show only events on or after this date (YYYY-MM-DD).
        #[arg(long)]
        since: Option<String>,
        /// Show only packages currently installed (with their install date).
        #[arg(long)]
        installed: bool,
        /// Show only packages that left the system (removed or upgraded away).
        #[arg(long)]
        removed: bool,
        /// Show only upgrade / reinstall events.
        #[arg(long)]
        upgraded: bool,
    },
    /// Find the fastest up-to-date Slackware mirror.
    ///
    /// Probes the official mirror list over HTTP and ranks reachable, fresh
    /// mirrors by speed, lists the 7 fastest and proposes the 3 fastest. Works
    /// on -current and stable. Does not change your configuration.
    FindMirror,
    /// Snapshot installed packages into a template.
    GenerateTemplate {
        /// The template name.
        name: String,
    },
    /// Install all packages listed in a template.
    InstallTemplate {
        /// The template name.
        name: String,
    },
    /// Remove all packages listed in a template.
    RemoveTemplate {
        /// The template name.
        name: String,
    },
    /// Delete a template file (does not touch installed packages).
    DeleteTemplate {
        /// The template name.
        name: String,
    },
    /// Add blacklist rules ("freeze"); no arg lists them.
    ///
    /// Each argument is one rule: a package name, a glob (`*`, `?`) or a regex, a
    /// `series/`, or `@repo PATTERN` (quote rules with spaces). A package name
    /// freezes that package only, in any version. Run with no argument to list
    /// the current frozen rules. Pins and dependency exclusions are added with
    /// `pin` and `nodep`.
    Frozen {
        /// Rules to add: a package name, a glob or regex, a `series/`, or `@repo PATTERN`.
        #[arg(value_name = "RULE")]
        names: Vec<String>,
    },
    /// Remove blacklist rules ("unfreeze"); no arg lists them.
    ///
    /// Each argument must match an existing rule EXACTLY, as a literal string:
    /// special characters like `.*`, `*`, `-` or `/` are compared verbatim,
    /// never as a pattern. Run with no argument to list the current frozen
    /// rules. Quote rules with spaces. Pins and dependency exclusions are
    /// removed with `unpin` and `undep`.
    Unfrozen {
        /// Rules to remove, written exactly as `frozen` lists them.
        #[arg(value_name = "RULE")]
        names: Vec<String>,
    },
    /// Pin a package to ONE repo, ignoring priority.
    ///
    /// `pin repo:package` (e.g. `pin alienbob:vlc`). From then on every command
    /// (incl. upgrade-all) sources that package only from that repo. Stored in
    /// the `blacklist` file as `@repo 100% package`. A freeze on the same
    /// package always wins. Run with no argument to list the current pins.
    Pin {
        /// The repo and the exact package name, e.g. `alienbob:vlc`.
        #[arg(value_name = "REPO:PACKAGE")]
        spec: Option<String>,
    },
    /// Remove a pin; no arg lists current pins.
    ///
    /// `unpin package` (e.g. `unpin vlc`). The package returns to normal
    /// priority-based resolution. Run with no argument to list the current pins.
    Unpin {
        /// Package names whose pin to remove.
        #[arg(value_name = "PACKAGE")]
        names: Vec<String>,
    },
    /// Never pull a dependency in for one package (or for any).
    ///
    /// `nodep package:dependency...` (e.g. `nodep python-sqlalchemy:python-psycopg2`)
    /// stops `dependency` being pulled in when `package` requires it; other
    /// packages that require it still get it. `nodep '*:dependency'` does this
    /// for every package (quote the `*`). One dependency per argument, exact
    /// names, no spaces; give several arguments for several. Stored in the
    /// `blacklist` file as one `!package:dependency` line each. The plan notes
    /// every dependency left out this way, and `info` shows it. Run with no
    /// argument to list the current exclusions.
    Nodep {
        /// The package and the dependency not to pull in; `*:DEPENDENCY` for any package.
        #[arg(value_name = "PACKAGE:DEPENDENCY")]
        specs: Vec<String>,
    },
    /// Remove dependency exclusions; no arg lists them.
    ///
    /// `undep package:dependency...` (e.g. `undep python-sqlalchemy:python-psycopg2`),
    /// as listed by `nodep`. Run with no argument to list the current exclusions.
    Undep {
        /// Exclusions to remove, written as `nodep` lists them.
        #[arg(value_name = "PACKAGE:DEPENDENCY")]
        names: Vec<String>,
    },
    /// Add a binary repository to the `repos` file.
    ///
    /// `add-repo PRIORITY NAME URL [official] [immutable] [subtree] [verify=...] [key=...]`.
    /// URL must be http:// or https:// and unique. Separate words, no quotes
    /// (quote only a URL that contains shell-special characters). `immutable`
    /// keeps every package attributed to the repo out of clean-system.
    /// `subtree` marks a Slackware distribution subtree (extra/, patches/, ...)
    /// whose packages download from the parent (root) URL.
    /// `key=FINGERPRINT` (40 hex characters, no spaces; several separated by
    /// commas) is the repo key's primary fingerprint as its publisher gives
    /// it: the key the repo serves is then checked against it before it is
    /// pinned, and on every update; a key that does not match freezes the
    /// repo. Without `key=` the key is pinned on first contact and its
    /// fingerprint shown. Changes nothing with `--dry-run`.
    AddRepo {
        /// A whole number, not used by another repo; higher wins.
        priority: String,
        /// A short name for the repo.
        name: String,
        /// The repo's http:// or https:// address.
        url: String,
        /// Optional flags: `official`, `immutable`, `subtree`,
        /// `verify=gpg,md5,...`, `credentials=NAME`, `insecure`, `key=FINGERPRINT`.
        flags: Vec<String>,
    },
    /// Remove a binary repository (by name) from the `repos` file.
    ///
    /// Its pinned GPG key and its trust/quarantine state go with it, so a repo
    /// added again under the same name starts afresh. Its cached metadata and
    /// packages stay in the cache. Changes nothing with `--dry-run`.
    DelRepo {
        /// The repo name.
        name: String,
    },
    /// Change a repo's priority in the `repos` file.
    ///
    /// `pri-repo PRIORITY NAME`. Refuses if NAME is not an active repo
    /// (suggesting the closest match), or if PRIORITY is already used by another
    /// repo (priorities must be distinct). Changes nothing with `--dry-run`.
    PriRepo {
        /// The new priority, not used by another repo.
        priority: String,
        /// The repo name.
        name: String,
    },
    /// Add a build-tag priority line to the `repos` file.
    ///
    /// `add-tag PRIORITY NAME TAG` (e.g. `add-tag 100 SBo _SBo`; no quotes).
    /// Changes nothing with `--dry-run`.
    AddTag {
        /// A whole number; higher wins.
        priority: String,
        /// A name for this source (e.g. `SBo`).
        name: String,
        /// The build tag, e.g. `_SBo`.
        tag: String,
    },
    /// Remove a build-tag priority line (by its TAG) from the `repos` file.
    ///
    /// Changes nothing with `--dry-run`.
    DelTag {
        /// The build tag of the line to remove.
        tag: String,
    },
    /// Re-run the safety vetting on a repo on demand.
    ///
    /// Fetches metadata only. Quarantines it if it fails, or clears a prior
    /// quarantine if it now passes. Pins the repo's GPG key on first contact and
    /// shows its fingerprint. With `--dry-run` it fetches and changes nothing.
    VetRepo {
        /// The repo name.
        name: String,
    },
    /// Trust a quarantined repo, lifting its freeze.
    ///
    /// Lets it be used again. This overrides slacker's safety verdict — at your
    /// own responsibility. For a repo frozen because its GPG key changed (the
    /// publisher moved to a new key), it fetches the key the repo serves now,
    /// shows it next to the pinned one and asks before pinning it: check the new
    /// fingerprint against the publisher's announcement first. While the served
    /// key does not match the repo's `key=`, it refuses. Changes nothing with
    /// `--dry-run`.
    TrustRepo {
        /// The repo name.
        name: String,
    },
    /// Manually quarantine a repo so it provides no packages.
    ///
    /// Freezes the repo until you `trust-repo` it again. Changes nothing with
    /// `--dry-run`.
    DistrustRepo {
        /// The repo name.
        name: String,
    },
}
