//! `search`, `file-search`, `info`: read-only package lookups.

use crate::config::Config;
use crate::pkgdb::PkgDb;
use crate::{bl_installed, closest, installed_source_label, repo_of_package_path, Outcome};
use crate::{manifest, pkg, repo, system, ui};
use std::collections::HashSet;

/// Pick the candidate a `search` hit should display. `search` returns the
/// priority winner per name, but when the package is INSTALLED we want the
/// candidate matching the installed source, so the `[repo]` label names where
/// it actually came from — not merely the highest-priority repo. The exact
/// installed build is preferred: official builds carry no tag in the main tree
/// and in patches/extra/testing alike, so a tag alone would name the first of
/// those, not the one the build came from. Failing that, the same build tag.
/// The line always shows the INSTALLED version (see `print_search_row`), never
/// this candidate's.
///
/// `None` means there is no candidate that describes the installed state, and
/// the caller distinguishes the two ways that happens:
///   * nothing installed — the line describes what an `install` would fetch, so
///     the caller shows the priority winner;
///   * installed from a source that is not a configured repo (an `_SBo`,
///     `_local` or otherwise foreign build tag) — the caller labels the line
///     from the installed build tag itself. Falling back to the winner here
///     would print another repo's name and version next to the word
///     "installed", attributing the package to a repo it never came from.
pub(crate) fn search_display<'a>(
    installed: Option<&pkg::PkgId>,
    candidates: &[&'a repo::AvailPkg],
) -> Option<&'a repo::AvailPkg> {
    let i = installed?;
    candidates
        .iter()
        .copied()
        .find(|c| c.id.tag() == i.tag())
        .or_else(|| candidates.iter().copied().find(|c| c.id.build_tag() == i.build_tag()))
}

/// The `(also: ...)` entries of a `search` line: the first candidate of every
/// repo (candidates come priority-ordered) other than the line's own `label`.
/// The label's repo is listed too when its build is not the installed one, so
/// an update that repo offers is not hidden behind the installed version.
pub(crate) fn also_entries(
    candidates: &[&repo::AvailPkg],
    label: &str,
    installed: Option<&pkg::PkgId>,
) -> Vec<String> {
    let mut seen_repos: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for c in candidates {
        let r = c.repo.as_str();
        if seen_repos.contains(&r) {
            continue;
        }
        seen_repos.push(r);
        let is_the_line = r == label && installed.map_or(true, |i| c.id.tag() == i.tag());
        if !is_the_line {
            out.push(format!("{r} {}-{}", c.id.name, c.id.version));
        }
    }
    out
}

/// A line of `search` output: a package some repo offers, or (partial search
/// only) an installed one that no repo offers.
enum SearchRow<'a> {
    Offered(&'a repo::AvailPkg),
    InstalledOnly(&'a pkg::PkgId),
}

impl SearchRow<'_> {
    fn name(&self) -> &str {
        match self {
            SearchRow::Offered(p) => &p.id.name,
            SearchRow::InstalledOnly(i) => &i.name,
        }
    }
}

/// What `search TERM` lists, sorted by name with the exact name first. A
/// partial search also lists installed packages that no repo offers (local and
/// SBo builds); the exact search reports that case in words, as it always did.
fn search_rows<'a>(
    db: &'a PkgDb,
    installed: &'a [pkg::PkgId],
    term: &str,
    partial: bool,
) -> Vec<SearchRow<'a>> {
    let mut rows: Vec<SearchRow> = db.search(term, partial).into_iter().map(SearchRow::Offered).collect();
    if partial {
        let needle = term.to_lowercase();
        let mut seen: HashSet<&str> = HashSet::new();
        for i in installed {
            if i.name.to_lowercase().contains(&needle)
                && db.candidates(&i.name).is_empty()
                && seen.insert(i.name.as_str())
            {
                rows.push(SearchRow::InstalledOnly(i));
            }
        }
        rows.sort_by(|a, b| {
            let exact = |r: &SearchRow| !r.name().eq_ignore_ascii_case(term);
            exact(a).cmp(&exact(b)).then_with(|| a.name().cmp(b.name()))
        });
    }
    rows
}

pub(crate) fn cmd_search(cfg: &Config, term: &str, partial: bool) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    let rows = search_rows(&db, &installed, term, partial);
    if !rows.is_empty() {
        for row in &rows {
            print_search_row(cfg, &db, &installed, row);
        }
        return Ok(Outcome::Ok);
    }
    if db.is_empty() {
        println!("No package metadata yet — run `slacker update` first.");
    } else if partial {
        let mut msg = format!("No package with '{term}' in its name.");
        if let Some(s) = closest(term, db.available_names()) {
            msg.push_str(&format!(" Did you mean '{s}'?"));
        }
        println!("{msg}");
        println!(
            "{}",
            ui::dim(&format!(
                "search looks at package names only — try `slacker file-search {term}` for a file."
            ))
        );
    } else if let Some(i) = system::installed_by_name_ci(&installed, term) {
        // Nothing in any repo, but it IS on the system: a local or SBo build.
        // Say so — sending the user to `info` without a word about it reads
        // as "this does not exist", which is false.
        //
        // Matched case-insensitively, like `PkgDb::search` above: matching
        // exactly here would apply two different rules in one command, and
        // the builds this branch exists for (SBo/local) are the ones with
        // capitals in their names. The lines below name the package by its
        // real id, not by what was typed, so the suggested `info` command
        // works as printed.
        println!("No repo offers '{}', but it is installed: {}", i.name, i.tag());
        println!(
            "{}",
            ui::dim(&format!(
                "it came from outside the configured repos, so nothing can upgrade it — \
                 `slacker info {}`.",
                i.name
            ))
        );
    } else {
        let mut msg = format!("No package named '{term}'.");
        let near = closest(term, db.available_names());
        if let Some(s) = &near {
            msg.push_str(&format!(" Did you mean '{s}'?"));
        }
        println!("{msg}");
        // Every command suggested here works as printed: `info` only for the
        // name that exists.
        let hint = match &near {
            Some(s) => format!(
                "search matches exact names — try `slacker search {term} --partial`, `slacker info {s}`, \
                 or `slacker file-search {term}` for a file."
            ),
            None => format!(
                "search matches exact names — try `slacker search {term} --partial`, \
                 or `slacker file-search {term}` for a file."
            ),
        };
        println!("{}", ui::dim(&hint));
    }
    Ok(Outcome::NothingFound)
}

/// Print one line of `search` output.
fn print_search_row(cfg: &Config, db: &PkgDb, installed: &[pkg::PkgId], row: &SearchRow) {
    let p = match row {
        SearchRow::Offered(p) => *p,
        SearchRow::InstalledOnly(i) => {
            println!(
                "{} {} {}{}  ",
                ui::cyan(&format!("[{}]", installed_source_label(i))),
                ui::green(&format!("{:<11}", "installed")),
                ui::white(&i.name),
                ui::dim(&format!("-{}", i.version)),
            );
            return;
        }
    };
    // `p` is the priority-winner candidate that `search` returns. When the
    // package is installed the line must describe the INSTALLED build: the
    // candidate matching it when some repo ships that build, otherwise the
    // installed id itself — an `_SBo`/local build that no configured repo
    // can account for. The blacklist test stays on the winner `p`, so the
    // frozen/blacklisted marking is unchanged.
    let inst = system::installed_by_name(installed, &p.id.name);
    let cands = db.candidates(&p.id.name);
    let shown = search_display(inst, &cands);
    // The repo slacker installed it from, when the pkgtools record says so.
    let from = inst.and_then(|i| {
        let l = system::record_location(&cfg.pkg_db_dir.join(i.tag()))?;
        repo_of_package_path(cfg, &l)
    });

    // Source label, name and version, taken from whichever of the three the
    // line is really about. An installed package always shows its installed
    // version: the matching candidate only names the repo, and may already be
    // newer (after `update`, before the upgrade).
    let (label, name, version) = match (shown, inst) {
        (_, Some(i)) if from.is_some() => {
            (from.unwrap_or_default().to_string(), i.name.as_str(), i.version.as_str())
        }
        (Some(c), Some(i)) => (c.repo.clone(), i.name.as_str(), i.version.as_str()),
        (Some(c), None) => (c.repo.clone(), c.id.name.as_str(), c.id.version.as_str()),
        (None, Some(i)) => (
            installed_source_label(i).to_string(),
            i.name.as_str(),
            i.version.as_str(),
        ),
        (None, None) => (p.repo.clone(), p.id.name.as_str(), p.id.version.as_str()),
    };
    let summary = shown.map_or(p.summary.as_str(), |c| c.summary.as_str());

    let mark = if inst.is_some() {
        ui::green(&format!("{:<11}", "installed"))
    } else {
        ui::red(&format!("{:<11}", "uninstalled"))
    };
    let bl = if p.frozen {
        ui::purple(" [blacklisted]")
    } else {
        String::new()
    };
    // Surface the other repos that ship this name (search shows one winner
    // per name); `info <name>` gives the full per-repo candidate list.
    // Each is named as `<repo> <name>-<version>`: another repo may carry
    // something entirely different (e.g. testing shipping a whole other
    // kernel series), and a bare repo name would hide that until `info` is
    // run. The package name is repeated rather than joined to the repo with
    // a dash, so `testing kernel-generic-7.1.7` cannot be misread as a repo
    // called "testing-7.1.7". `candidates` is priority-ordered, so the first
    // entry seen for a repo is the one that repo would resolve to — later
    // builds of the same name in the same repo are not listed.
    let others = also_entries(&cands, &label, inst);
    let also = if others.is_empty() {
        String::new()
    } else {
        ui::dim(&format!("  (also: {})", others.join(", ")))
    };
    println!(
        "{} {} {}{}  {}{}{}",
        ui::cyan(&format!("[{label}]")),
        mark,
        ui::white(name),
        ui::dim(&format!("-{version}")),
        summary,
        bl,
        also
    );
}

/// True when the package filename of a file-search hit names a build that is
/// actually installed — the EXACT name-version-arch-build, not merely some other
/// build of the same name. `installed_tags` is the set of installed full tags. A
/// non-package filename (e.g. a `*.tar.xz` source tarball listed in a MANIFEST)
/// doesn't parse to a PkgId and is reported not installed, which is correct.
fn hit_build_installed(package_filename: &str, installed_tags: &HashSet<String>) -> bool {
    pkg::PkgId::parse(package_filename)
        .map(|p| installed_tags.contains(&p.tag()))
        .unwrap_or(false)
}

pub(crate) fn cmd_file_search(cfg: &Config, filename: &str) -> Result<Outcome, String> {
    // `update` keeps every repo's MANIFEST in the cache; file-search only
    // reads it. Repos without one are named at the end rather than silently
    // giving "not found".
    let unavailable: Vec<String> = cfg
        .repos
        .iter()
        .filter(|r| !repo::meta_path(r, &cfg.cache_dir, repo::MANIFEST).exists())
        .map(|r| r.name.clone())
        .collect();

    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    // Index installed packages by their full tag (name-version-arch-build) so a
    // hit is marked "installed" only when THAT EXACT build is on the system —
    // not merely when some other build of the same name is. file-search lists
    // every repo's copy of a file (e.g. slackware's xf86-input-libinput AND
    // testing's xlibre snapshot); keying on name alone made every candidate of
    // an installed name read "installed", which was misleading.
    let installed_tags: HashSet<String> = installed.iter().map(|i| i.tag()).collect();
    let hits = manifest::file_search(&cfg.repos, &cfg.cache_dir, filename)?;
    let found = !hits.is_empty();

    // file-search is a plain substring match over MANIFEST paths, not a glob.
    // If the query carries shell-wildcard characters the user almost certainly
    // meant them as globs, so flag that they are taken literally.
    let has_glob = filename.contains(['*', '?', '[', ']']);
    if has_glob {
        eprintln!(
            "{}",
            ui::yellow("note: file-search matches a literal substring, not a glob —")
        );
        eprintln!("      '*', '?', '[' and ']' are treated as ordinary characters, not wildcards.");
    }

    for h in hits {
        // A source tarball or other non-package filename won't parse to a PkgId
        // and so is never "installed" — correct, since it isn't a package.
        let mark = if hit_build_installed(&h.package, &installed_tags) {
            ui::green(&format!("{:<11}", "installed"))
        } else {
            ui::red(&format!("{:<11}", "uninstalled"))
        };
        println!(
            "{} {} {}: {}",
            ui::cyan(&format!("[{}]", h.repo)),
            mark,
            ui::white(&h.package),
            h.path
        );
    }

    // Repos with no MANIFEST in the cache: the repo serves none, it did not
    // match its CHECKSUMS.md5, or `update` has not run since this version.
    if !unavailable.is_empty() {
        eprintln!();
        eprintln!("note: no MANIFEST in the cache for: {}; results may be incomplete.", unavailable.join(", "));
        eprintln!("      `slacker update` (as root) fetches it where the repo serves one.");
    }

    if !found {
        if unavailable.is_empty() {
            println!("No package ships a file matching '{filename}'.");
            if has_glob {
                let stripped: String = filename
                    .chars()
                    .filter(|c| !matches!(c, '*' | '?' | '[' | ']'))
                    .collect();
                if !stripped.is_empty() && stripped != filename {
                    println!("Wildcards aren't supported here — try `slacker file-search {stripped}`.");
                }
            }
        }
        return Ok(Outcome::NothingFound);
    }
    Ok(Outcome::Ok)
}

/// One line of an `info --tree` table.
struct TreeRow {
    dep: String,
    status: &'static str,
    build: String,
    from: String,
    needed_by: String,
}

/// Every dependency of `root`, all levels down, read as the resolver reads it:
/// each package's `.dep` (else `PACKAGE REQUIRED`) from its repo, and each
/// dependency taken from the repo of the package that needs it. Each name once,
/// right after the package that first needs it. Read only.
fn dep_tree(cfg: &Config, db: &PkgDb, installed: &[pkg::PkgId], root: &repo::AvailPkg) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    let mut seen: HashSet<String> = HashSet::from([root.id.name.clone()]);
    tree_walk(cfg, db, installed, root, &mut seen, &mut rows, 0);
    rows
}

fn tree_walk(
    cfg: &Config,
    db: &PkgDb,
    installed: &[pkg::PkgId],
    pkg: &repo::AvailPkg,
    seen: &mut HashSet<String>,
    rows: &mut Vec<TreeRow>,
    depth: usize,
) {
    // the same cap as the resolver: a hostile repo cannot recurse forever
    if depth > crate::MAX_DEP_DEPTH {
        return;
    }
    let Some(repo) = cfg.repo_by_name(&pkg.repo) else { return };
    for dep in repo::fetch_dep(repo, pkg) {
        if !seen.insert(dep.clone()) {
            continue;
        }
        let offered = db.resolve(&format!("{}:{dep}", pkg.repo));
        let inst = system::installed_by_name(installed, &dep);
        let frozen = offered.is_some_and(|o| o.frozen) || inst.is_some_and(|i| bl_installed(cfg, Some(db), i));
        let nodep = cfg.nodep_rule(&pkg.id.name, &dep);
        let built = |id: &pkg::PkgId| format!("{}-{}-{}", id.version, id.arch, id.build);
        let from_repo = |o: &repo::AvailPkg| format!("{} ({})", o.repo, db.repo_priority(&o.repo));
        let mut next = None;
        let is_nodep = nodep.is_some();
        let (status, build, from) = if let Some(rule) = nodep {
            ("nodep", offered.map(|o| built(&o.id)).unwrap_or_else(|| "-".into()), rule)
        } else if frozen {
            let b = inst.map(built).or_else(|| offered.map(|o| built(&o.id))).unwrap_or_else(|| "-".into());
            ("frozen", b, "blacklist".to_string())
        } else {
            match (inst, offered) {
                (Some(i), Some(o)) if i.tag() == o.id.tag() => {
                    next = Some(o);
                    ("installed", built(i), crate::installed_source(db, &cfg.tag_priorities, i))
                }
                (Some(i), Some(o)) => {
                    next = Some(o);
                    ("other build", built(i), crate::installed_source(db, &cfg.tag_priorities, i))
                }
                (Some(i), None) => ("installed", built(i), crate::installed_source(db, &cfg.tag_priorities, i)),
                (None, Some(o)) => {
                    next = Some(o);
                    ("new", built(&o.id), from_repo(o))
                }
                (None, None) => ("not found", "-".into(), format!("not in {}", pkg.repo)),
            }
        };
        // a nodep rule is per package: another package may still pull it in
        if is_nodep {
            seen.remove(&dep);
        }
        rows.push(TreeRow { dep, status, build, from, needed_by: pkg.id.name.clone() });
        if let Some(n) = next {
            tree_walk(cfg, db, installed, n, seen, rows, depth + 1);
        }
    }
}

/// `info --tree`: one table per repo build of the package (the same build
/// listed twice by a repo is shown once).
fn print_dep_trees(cfg: &Config, db: &PkgDb, installed: &[pkg::PkgId], candidates: &[&repo::AvailPkg]) {
    let mut done: HashSet<(String, String)> = HashSet::new();
    for p in candidates {
        if !done.insert((p.repo.clone(), p.id.tag())) {
            continue;
        }
        println!(
            "\n{} {}{}",
            ui::cyan(&format!("[{}]", p.repo)),
            ui::white(&p.id.name),
            ui::dim(&format!("-{}-{}-{}", p.id.version, p.id.arch, p.id.build))
        );
        let rows = dep_tree(cfg, db, installed, p);
        if rows.is_empty() {
            println!("  {}", ui::dim("no dependencies declared"));
            continue;
        }
        let heads = ["Dependency", "Status", "Build", "From", "Needed by"];
        let mut w = heads.map(str::len);
        for r in &rows {
            for (i, c) in [r.dep.len(), r.status.len(), r.build.len(), r.from.len()].into_iter().enumerate() {
                w[i] = w[i].max(c);
            }
        }
        println!(
            "  {}  {}  {}  {}  {}",
            ui::blue(&format!("{:<1$}", heads[0], w[0])),
            ui::blue(&format!("{:<1$}", heads[1], w[1])),
            ui::blue(&format!("{:<1$}", heads[2], w[2])),
            ui::blue(&format!("{:<1$}", heads[3], w[3])),
            ui::blue(heads[4]),
        );
        println!("  {}", ui::dim(&"-".repeat(w[0] + w[1] + w[2] + w[3] + 8 + heads[4].len())));
        for r in &rows {
            let st = format!("{:<1$}", r.status, w[1]);
            let st = match r.status {
                "installed" => ui::green(&st),
                "new" => ui::cyan(&st),
                "other build" => ui::yellow(&st),
                "not found" => ui::red(&st),
                _ => ui::purple(&st),
            };
            println!(
                "  {}  {}  {}  {}  {}",
                ui::white(&format!("{:<1$}", r.dep, w[0])),
                st,
                ui::dim(&format!("{:<1$}", r.build, w[2])),
                ui::dim(&format!("{:<1$}", r.from, w[3])),
                ui::dim(&r.needed_by),
            );
        }
    }
    if !cfg.resolve_deps {
        println!("\n{}", ui::dim("RESOLVE_DEPS=no: none of these are pulled in by install."));
    }
}

/// `info --rdeps`: per repo, the packages whose `PACKAGE REQUIRED:` line in
/// PACKAGES.TXT names `name`. Only that line is read (no `.dep`, no network),
/// so the answer is as good as the repo's PACKAGES.TXT; this is said in the
/// output. Read only.
fn print_rdeps(cfg: &Config, db: &PkgDb, installed: &[pkg::PkgId], name: &str) -> Outcome {
    let mut repos: Vec<&crate::config::Repo> = cfg.repos.iter().collect();
    repos.sort_by(|a, b| db.repo_priority(&b.name).cmp(&db.repo_priority(&a.name)).then(a.name.cmp(&b.name)));
    let mut found = false;
    let mut not_read: Vec<String> = Vec::new();
    for repo in repos {
        let mut seen: HashSet<String> = HashSet::new();
        let mut rows: Vec<(&repo::AvailPkg, String)> = Vec::new();
        for p in db.packages_of(&repo.name) {
            if !p.required.iter().any(|d| d == name) || !seen.insert(p.id.tag()) {
                continue;
            }
            // "other build" says which build is installed and where it came
            // from, as --tree does: the row is this repo's build, not yours.
            let st = match system::installed_by_name(installed, &p.id.name) {
                Some(i) if i.tag() == p.id.tag() => "yes".to_string(),
                Some(i) => format!(
                    "other build ({}-{}-{}, {})",
                    i.version,
                    i.arch,
                    i.build,
                    crate::installed_source(db, &cfg.tag_priorities, i)
                ),
                None => String::new(),
            };
            rows.push((p, st));
        }
        // A package with a `.dep` (listed in CHECKSUMS.md5) and an empty
        // PACKAGE REQUIRED: its dependencies are not seen here. Said, not guessed.
        let unseen = if repo::reads_dep_files(repo) {
            let sums = std::fs::read_to_string(repo.cache_subdir(&cfg.cache_dir).join("CHECKSUMS.md5")).unwrap_or_default();
            let deps: HashSet<&str> = sums
                .lines()
                .filter_map(|l| l.split_whitespace().nth(1))
                .filter_map(|f| f.rsplit('/').next())
                .filter_map(|f| f.strip_suffix(".dep"))
                .collect();
            let mut s: HashSet<String> = HashSet::new();
            for p in db.packages_of(&repo.name) {
                if p.required.is_empty() && deps.contains(p.id.tag().as_str()) {
                    s.insert(p.id.tag());
                }
            }
            s.len()
        } else {
            0
        };
        if unseen > 0 {
            not_read.push(format!("{} ({unseen} package(s) have only a .dep file)", repo.name));
        }
        if rows.is_empty() {
            continue;
        }
        found = true;
        println!("\n{} {}", ui::cyan(&format!("[{}]", repo.name)), ui::dim(&format!("({})", db.repo_priority(&repo.name))));
        {
            rows.sort_by(|a, b| a.0.id.name.cmp(&b.0.id.name));
            let build = |p: &repo::AvailPkg| format!("{}-{}-{}", p.id.version, p.id.arch, p.id.build);
            let heads = ["Package", "Build", "Installed"];
            let mut w = [heads[0].len(), heads[1].len()];
            for (p, _) in &rows {
                w[0] = w[0].max(p.id.name.len());
                w[1] = w[1].max(build(p).len());
            }
            println!(
                "  {}  {}  {}",
                ui::blue(&format!("{:<1$}", heads[0], w[0])),
                ui::blue(&format!("{:<1$}", heads[1], w[1])),
                ui::blue(heads[2])
            );
            let w2 = rows.iter().map(|(_, st)| st.len()).max().unwrap_or(0).max(heads[2].len());
            println!("  {}", ui::dim(&"-".repeat(w[0] + w[1] + 4 + w2)));
            for (p, st) in &rows {
                let st = if st == "yes" {
                    ui::green(st)
                } else if st.is_empty() {
                    String::new()
                } else {
                    ui::yellow(st)
                };
                println!(
                    "  {}  {}  {}",
                    ui::white(&format!("{:<1$}", p.id.name, w[0])),
                    ui::dim(&format!("{:<1$}", build(p), w[1])),
                    st
                );
            }
        }
    }
    if !found {
        println!("\nNo package lists '{name}' in PACKAGE REQUIRED in any repo.");
    }
    println!(
        "\n{}",
        ui::dim("Read from each repo's PACKAGES.TXT (PACKAGE REQUIRED) only. A repo that does not")
    );
    println!("{}", ui::dim("list its dependencies there correctly gives a wrong answer."));
    if !not_read.is_empty() {
        println!("{}", ui::dim(&format!("Not read: {}.", not_read.join(", "))));
    }
    if found {
        Outcome::Ok
    } else {
        Outcome::NothingFound
    }
}

pub(crate) fn cmd_info(cfg: &Config, name: &str, tree: bool, rdeps: bool) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    if rdeps {
        if db.is_empty() {
            println!("No package metadata yet — run `slacker update` first.");
            return Ok(Outcome::NothingFound);
        }
        let installed = system::installed_packages(&cfg.pkg_db_dir)?;
        return Ok(print_rdeps(cfg, &db, &installed, name));
    }
    let candidates = db.candidates(name);
    // Read the installed set BEFORE deciding there is nothing to report: a
    // locally built package (an `_SBo` or own build) exists on the system while
    // no configured repo offers it, and saying "no package named X" about
    // something sitting in the package database is simply wrong.
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    let inst = system::installed_by_name(&installed, name);
    if candidates.is_empty() {
        if let Some(i) = inst {
            println!("{} {}", ui::blue("Installed:"), ui::green(&i.tag()));
            println!(
                "{}",
                ui::dim(&format!(
                    "No repo offers '{name}', so nothing can upgrade it — it came from \
                     outside the configured repos (a local or SBo build)."
                ))
            );
            // The pkgtools record already holds the description, sizes and file
            // list in readable form; point at it rather than reimplementing a
            // parser for a file the system publishes. `pkg_db_dir` is used (not
            // a hardcoded path) so the hint stays correct under a custom
            // PKG_DB_DIR.
            println!(
                "{}",
                ui::dim(&format!(
                    "package details: `cat {}`",
                    cfg.pkg_db_dir.join(i.tag()).display()
                ))
            );
            return Ok(Outcome::Ok);
        }
        if db.is_empty() {
            println!("No package metadata yet — run `slacker update` first.");
        } else {
            let mut msg = format!("No package named '{name}' in any repo.");
            if let Some(s) = closest(name, db.available_names()) {
                msg.push_str(&format!(" Did you mean '{s}'?"));
            }
            println!("{msg}");
        }
        return Ok(Outcome::NothingFound);
    }
    match inst {
        Some(i) => println!("{} {}", ui::blue("Installed:"), ui::green(&i.tag())),
        None => println!("{} {}", ui::blue("Installed:"), ui::dim("(none)")),
    }
    if tree {
        print_dep_trees(cfg, &db, &installed, &candidates);
        return Ok(Outcome::Ok);
    }
    println!("{}", ui::blue("Available candidates (highest priority first):"));
    // A repo that lists the same build more than once (the same file in two
    // directories) is shown once, its other series named on the series line.
    let mut shown: Vec<(&repo::AvailPkg, Vec<&str>)> = Vec::new();
    for p in candidates {
        match shown.iter_mut().find(|(q, _)| q.repo == p.repo && q.id == p.id && q.frozen == p.frozen) {
            Some((q, also)) => {
                if p.series != q.series && !also.contains(&p.series.as_str()) {
                    also.push(&p.series);
                }
            }
            None => shown.push((p, Vec::new())),
        }
    }
    for (i, (p, also)) in shown.into_iter().enumerate() {
        // a blank line between repos, so where one ends is plain to see
        if i > 0 {
            println!();
        }
        let csize = p.size_k.map(|k| format!("{k} K")).unwrap_or_else(|| "?".into());
        let usize_ = p.size_uncompressed_k.map(|k| format!("{k} K")).unwrap_or_else(|| "?".into());
        let md5 = if p.md5.is_some() { "md5 ok" } else { "no md5" };
        let bl = if p.frozen {
            ui::purple("  [blacklisted]")
        } else {
            String::new()
        };
        println!(
            "  {} {}{}{}",
            ui::cyan(&format!("[{}]", p.repo)),
            ui::white(&p.id.name),
            ui::dim(&format!("-{}-{}-{}", p.id.version, p.id.arch, p.id.build)),
            bl
        );
        println!(
            "        {}",
            ui::dim(&format!(
                "series: {}{}   compressed: {csize}   uncompressed: {usize_}   {md5}",
                p.series,
                if also.is_empty() { String::new() } else { format!(" (also listed in: {})", also.join(", ")) }
            ))
        );
        // What this build pulls in, read exactly as the resolver reads it (its
        // `.dep`, else `PACKAGE REQUIRED`), marking the ones that stay out: a
        // dependency exclusion for this package, or a frozen dependency.
        if let Some(repo) = cfg.repo_by_name(&p.repo) {
            let deps = repo::fetch_dep(repo, p);
            if !deps.is_empty() {
                let list: Vec<String> = deps
                    .iter()
                    .map(|d| {
                        let frozen = db.resolve(&format!("{}:{d}", p.repo)).is_some_and(|o| o.frozen)
                            || system::installed_by_name(&installed, d)
                                .is_some_and(|i| bl_installed(cfg, Some(&db), i));
                        match cfg.nodep_rule(&p.id.name, d) {
                            Some(rule) => format!("{d} (not pulled in: {rule})"),
                            None if frozen => format!("{d} (not pulled in: frozen)"),
                            None => d.clone(),
                        }
                    })
                    .collect();
                let off = if cfg.resolve_deps { "" } else { "   (RESOLVE_DEPS=no: none are pulled in)" };
                println!("        {}", ui::dim(&format!("requires: {}{off}", list.join(", "))));
            }
        }
        if !p.description.is_empty() {
            for line in p.description.lines() {
                println!("        {line}");
            }
        } else if !p.summary.is_empty() {
            println!("        {}", p.summary);
        }
    }
    Ok(Outcome::Ok)
}

#[cfg(test)]
mod tests {
    use super::hit_build_installed;
    use std::collections::HashSet;

    #[test]
    fn file_search_marks_only_the_exact_installed_build() {
        // Two repos ship the same file under the same package NAME but different
        // builds; only the build actually installed must read "installed".
        let installed_tags: HashSet<String> =
            ["xf86-input-libinput-1.5.0-x86_64-1".to_string()].into_iter().collect();
        // the installed slackware build
        assert!(hit_build_installed(
            "xf86-input-libinput-1.5.0-x86_64-1.txz",
            &installed_tags
        ));
        // a different (testing) build of the same name -> NOT installed
        assert!(!hit_build_installed(
            "xf86-input-libinput-20260202_4eb6691-x86_64-1.txz",
            &installed_tags
        ));
        // a source tarball (doesn't parse to a package) -> NOT installed
        assert!(!hit_build_installed(
            "xf86-input-libinput-20260202_4eb6691.tar.xz",
            &installed_tags
        ));
        // unrelated name -> NOT installed
        assert!(!hit_build_installed("bash-5.2.21-x86_64-1.txz", &installed_tags));
    }
}
