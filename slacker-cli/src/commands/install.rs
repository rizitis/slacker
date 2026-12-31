//! install, upgrade, reinstall, remove, download, upgrade-all, install-new.

use crate::cli::Cli;
use crate::commands::new_config::{cmd_new_config, preset_key};
use crate::config::{Config, NewConfigAfter};
use crate::pkgdb::{name_matches, split_exact, PkgDb};
use crate::{
    at_prefix_hint, bl_installed, closest, collect, confirm, confirm_conflicts, detect_conflicts,
    execute_plan, expand_with_deps, guard_shell_expansion, hilite_keys,
    hint_freeze_pin, in_graphical_session, installed_from, installed_source_label, is_foundational,
    note_optional_suggests, parallel_fetch, parse_selection, print_plan, print_table,
    priority_display, reject_mixed_selectors, report_batch_failures, report_conflicts,
    report_pinned_in_plan, show_plan, summarize_outcomes, validate_exact, validate_selector, DlItem, InstallAction,
    Outcome, PlanItem, PlanRow,
};
use crate::{banner, config, newconfig, pkg, repo, system, ui};
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

/// Print a resolved plan as a coloured table. `frozen` are blacklisted names
/// left untouched (purple); `protected` are names kept because an installed
/// source of higher-or-equal priority already owns them (blue). Version is
/// never compared — only source priority decides.
/// Heads-up at match time: how many packages matched the pattern(s) but were
/// left out because they are frozen (blacklisted), and which. Keeps the picker's
/// "matched N" count from being confusing. Prints nothing when none were frozen.
fn note_frozen_excluded(frozen: &[String]) {
    if frozen.is_empty() {
        return;
    }
    println!(
        "{}",
        ui::purple(&format!(
            "  {} also matched but {} frozen (skipped): {}",
            frozen.len(),
            if frozen.len() == 1 { "is" } else { "are" },
            frozen.join(", ")
        ))
    );
    println!("{}", ui::dim("    run `unfrozen <name>` to include"));
}

/// install-new counts the frozen packages instead of naming them.
///
/// Every other install path names them, and should: there the user typed a
/// name, so "you asked for this one and it is frozen" is the answer to the
/// question they asked. install-new asks nothing. It offers whatever the repos
/// hold that is not installed, and on a system with a long blacklist the frozen
/// names outnumber the packages actually on offer and used to be printed twice
/// in the same run, burying the only part anybody reads. One dim line keeps the
/// trail for somebody wondering why a package is never offered.
fn note_frozen_count(frozen: &[String]) {
    if frozen.is_empty() {
        return;
    }
    println!(
        "  {}",
        ui::dim(&format!(
            "{} frozen {} skipped (run `frozen` to list them)",
            frozen.len(),
            if frozen.len() == 1 { "package" } else { "packages" }
        ))
    );
}

/// Heads-up at match time: installed packages that matched the pattern but were
/// left out because a pin points them at a repo that does not (yet) provide
/// them — so they don't just vanish from the list without explanation.
fn note_pin_excluded(pins: &[(String, String)]) {
    for (name, repo) in pins {
        println!(
            "{}",
            ui::purple(&format!(
                "  {name} matched but is pinned to '{repo}', which does not provide it (skipped)"
            ))
        );
    }
    if !pins.is_empty() {
        println!(
            "{}",
            ui::dim("    re-pin elsewhere, or `unpin <name>` to use its normal source")
        );
    }
}

/// Say which packages an `@repo` selection left alone because they are pinned to
/// another repo: (name, pinned repo, the repo selected).
fn note_pinned_away(list: &[(String, String, String)]) {
    for (name, pin, repo) in list {
        println!(
            "{}",
            ui::purple(&format!("  {name} is pinned to '{pin}': not taken from '{repo}' (skipped)"))
        );
    }
}

/// Of `@a @b` selected together a pin to one of them picks that one, not the
/// higher priority.
fn pin_among<'a>(db: &'a PkgDb, patterns: &[String], p: &'a repo::AvailPkg) -> &'a repo::AvailPkg {
    match db.pinned_to(&p.id.name) {
        Some(pin) if pin != p.repo && pinned_elsewhere(db, patterns, p).is_some()
            && patterns.iter().any(|x| x.strip_prefix('@') == Some(pin)) =>
        {
            db.resolve(&format!("{pin}:{}", p.id.name)).unwrap_or(p)
        }
        _ => p,
    }
}

/// Is `p`, matched by an `@repo` selection, pinned to another repo? An explicit
/// `repo:name` among the patterns is the user's own override of the pin.
fn pinned_elsewhere(db: &PkgDb, patterns: &[String], p: &repo::AvailPkg) -> Option<String> {
    let pin = db.pinned_to(&p.id.name).filter(|r| *r != p.repo)?;
    let explicit = patterns.iter().filter(|x| !x.starts_with('@') && x.contains(':')).any(|x| {
        db.match_pattern(x).iter().any(|m| m.id.name == p.id.name && m.repo == p.repo)
    });
    (!explicit).then(|| pin.to_string())
}

/// The major-version token of a Slackware version: its first dot/underscore
/// component when it starts with a digit ("74.2" -> "74", "3.1.4" -> "3",
/// "2.40" -> "2"). None if the version is non-numeric (e.g. a date/hash).
fn major_token(version: &str) -> Option<&str> {
    let first = version.split(['.', '_']).next()?;
    first
        .chars()
        .next()
        .filter(char::is_ascii_digit)
        .map(|_| first)
}

/// After an upgrade plan is shown, advise doing the upgrade from a console when
/// it bumps the MAJOR version of a foundational library. Purely advisory: the
/// caller's confirmation prompt proceeds unchanged. No-op otherwise.
fn advise_console_for_foundational(plan: &[PlanItem]) {
    // (name, from-version, to-version) for foundational major-version bumps.
    let mut hits: Vec<(&str, &str, &str)> = Vec::new();
    for it in plan {
        if !matches!(it.action, InstallAction::Upgrade) {
            continue;
        }
        if !is_foundational(&it.pkg.id.name) {
            continue;
        }
        let Some(from_vab) = &it.from else { continue };
        let old_v = from_vab.split('-').next().unwrap_or("");
        let new_v = it.pkg.id.version.as_str();
        if let (Some(a), Some(b)) = (major_token(old_v), major_token(new_v)) {
            if a != b {
                hits.push((it.pkg.id.name.as_str(), old_v, new_v));
            }
        }
    }
    if hits.is_empty() {
        return;
    }

    let wn = hits.iter().map(|(n, _, _)| n.len()).max().unwrap_or(0).max(7);
    let wf = hits.iter().map(|(_, f, _)| f.len()).max().unwrap_or(0).max(4);
    let wt = hits.iter().map(|(_, _, t)| t.len()).max().unwrap_or(0).max(2);
    let bar = "━".repeat(70);

    println!();
    println!("{}", ui::orange(&format!("  {bar}")));
    println!(
        "{}",
        ui::orange("  ►  FOUNDATIONAL UPGRADE — a core library changes major version")
    );
    println!("{}", ui::orange(&format!("  {bar}")));
    println!();
    println!(
        "     {}   {}   {}",
        ui::white(&format!("{:<wn$}", "Package")),
        ui::white(&format!("{:<wf$}", "From")),
        ui::white("To")
    );
    println!(
        "     {}   {}   {}",
        "─".repeat(wn),
        "─".repeat(wf),
        "─".repeat(wt)
    );
    for (n, f, t) in &hits {
        println!(
            "     {}   {}   {}",
            ui::orange(&format!("{n:<wn$}")),
            ui::white(&format!("{f:<wf$}")),
            ui::white(t)
        );
    }
    println!();
    println!(
        "  {}",
        ui::white("These apply more cleanly with no graphical session running")
    );
    println!(
        "  {}",
        ui::white("(ldconfig/relinking and stateful services).")
    );
    if in_graphical_session() {
        println!(
            "  {}",
            ui::orange("You are in a graphical session — logging out and upgrading from a")
        );
        println!("  {}", ui::orange("console (tty) is recommended."));
    } else {
        println!("  {}", ui::dim("You are on a console — good to go."));
    }
    println!("{}", ui::orange(&format!("  {bar}")));
    println!();
}

/// Read-only: for packages in the plan whose *name* is also offered by other
/// repos, list those alternatives. The plan's build is NOT always the priority
/// winner. A package the user asked for is the pin or priority winner that
/// `collect` chose, or the build named with `repo:name`. A dependency comes
/// from its parent's repo (`add_with_deps` looks only there), and a protected
/// dependency the user chose to "replace" comes from the repo that asked for
/// it, so either can sit below a higher-priority repo offering the same name.
/// This only surfaces what was NOT applied, so the user can answer "n" at the
/// prompt and pin / switch a repo. It never reads or changes the plan's choice.
/// Returns, per package: (name, chosen-source, [other-sources]).
pub(crate) fn plan_alternatives(db: &PkgDb, plan: &[PlanItem]) -> Vec<(String, String, Vec<String>)> {
    let src = |a: &repo::AvailPkg| {
        format!(
            "{} {}-{}-{} ({})",
            a.repo,
            a.id.version,
            a.id.arch,
            a.id.build,
            db.repo_priority(&a.repo),
        )
    };
    let mut out = Vec::new();
    for item in plan {
        let cands = db.candidates(&item.pkg.id.name);
        if cands.len() < 2 {
            continue; // only one repo offers this name — nothing to surface
        }
        let others: Vec<String> =
            cands.iter().filter(|c| c.repo != item.pkg.repo).map(|c| src(c)).collect();
        if !others.is_empty() {
            out.push((item.pkg.id.name.clone(), src(&item.pkg), others));
        }
    }
    out
}

/// Direct-`.dep` differences of an alternative build relative to the chosen one:
/// `(added, removed)` — deps the alternative declares that the chosen does not,
/// and deps the chosen declares that the alternative does not. Pure (no I/O), so
/// it is unit-tested; both inputs are expected sorted and de-duplicated.
fn dep_delta(chosen: &[String], alt: &[String]) -> (Vec<String>, Vec<String>) {
    let added = alt.iter().filter(|d| !chosen.contains(d)).cloned().collect();
    let removed = chosen.iter().filter(|d| !alt.contains(d)).cloned().collect();
    (added, removed)
}

/// Fetch and normalise a candidate's declared dependencies from its own repo's
/// `.dep` file (one small request; a 404 simply yields an empty list, i.e. "no
/// declared deps"). Sorted and de-duplicated so `dep_delta` output is stable.
fn fetch_dep_names(cfg: &Config, avail: &repo::AvailPkg) -> Vec<String> {
    let Some(r) = cfg.repos.iter().find(|r| r.name == avail.repo) else {
        return Vec::new();
    };
    let mut v = repo::fetch_dep(r, avail);
    v.sort();
    v.dedup();
    v
}

/// Styled informational note, shown after the plan and before the prompt, so a
/// cross-repo collision is visible before the user commits. For every planned
/// package (target or dependency) whose *name* is also offered by other repos,
/// it lists each alternative build with its version (flagged same/different)
/// and, when dependency resolution is on, an on-the-fly diff of that repo's
/// declared `.dep` against the chosen one. The chosen build's line says WHY it
/// was chosen (dependency of its parent, pinned, priority winner, or the user's
/// choice), because for dependencies and "replace" answers it is not the
/// priority winner. Do not go back to one "priority winner" label for every
/// chosen build: an earlier version did that and it was wrong. Purely
/// informational: answer "n" to switch.
/// Empty -> prints nothing.
fn show_plan_alternatives(cfg: &Config, db: &PkgDb, plan: &[PlanItem], resolve: bool) {
    if plan_alternatives(db, plan).is_empty() {
        return;
    }
    let verstr = |a: &repo::AvailPkg| format!("{}-{}-{}", a.id.version, a.id.arch, a.id.build);
    println!(
        "\n{}",
        ui::blue("Also offered by other repos (answer 'n' to pin a different build):")
    );
    for item in plan {
        let cands = db.candidates(&item.pkg.id.name);
        let others: Vec<&repo::AvailPkg> =
            cands.iter().copied().filter(|c| c.repo != item.pkg.repo).collect();
        if cands.len() < 2 || others.is_empty() {
            continue;
        }
        let wr = cands.iter().map(|&c| c.repo.len()).max().unwrap_or(0);
        let wv = cands.iter().map(|&c| verstr(c).len()).max().unwrap_or(0);
        let row = |a: &repo::AvailPkg, prio: i32| {
            format!(
                "    {}  {}  {}",
                ui::white(&format!("{:<wr$}", a.repo)),
                ui::dim(&format!("{:<wv$}", verstr(a))),
                ui::dim(&format!("(prio {prio})")),
            )
        };
        println!("  {}", ui::cyan(&item.pkg.id.name));
        // Why this build: a dependency comes from its parent's repo; a package
        // asked for is the pin or the priority winner; anything else was picked
        // by the user (a `repo:name`, or "replace" at a protected dependency).
        let why = match &item.dep_for {
            Some(parent) => format!("dependency of {parent}, from its repo"),
            None if cfg.pinned_repo(&item.pkg.id.name) == Some(item.pkg.repo.as_str()) => {
                "pinned".to_string()
            }
            None if db
                .resolve_unfrozen(&item.pkg.id.name)
                .is_some_and(|w| w.repo == item.pkg.repo) =>
            {
                "priority winner".to_string()
            }
            None => "your choice".to_string(),
        };
        println!(
            "{}  {}",
            row(&item.pkg, db.repo_priority(&item.pkg.repo)),
            ui::green(&format!("\u{2190} installing ({why})"))
        );
        let chosen_deps = if resolve { fetch_dep_names(cfg, &item.pkg) } else { Vec::new() };
        for &c in &others {
            let same = c.id.version == item.pkg.id.version;
            let vtag = if same {
                ui::dim("same version")
            } else {
                ui::yellow(&format!(
                    "different version ({} vs {})",
                    c.id.version, item.pkg.id.version
                ))
            };
            println!("{}  {}", row(c, db.repo_priority(&c.repo)), vtag);
            if resolve {
                let alt_deps = fetch_dep_names(cfg, c);
                let (added, removed) = dep_delta(&chosen_deps, &alt_deps);
                if added.is_empty() && removed.is_empty() {
                    println!("        {}", ui::dim("deps: identical"));
                } else {
                    let mut parts: Vec<String> = Vec::new();
                    for a in &added {
                        parts.push(ui::green(&format!("+{a}")));
                    }
                    for r in &removed {
                        parts.push(ui::red(&format!("-{r}")));
                    }
                    println!("        {} {}", ui::dim("deps:"), parts.join("  "));
                }
            }
        }
    }
}

/// If `m` is a `repo:name` pin whose repo is unknown, return the corrected
/// `closest_repo:name`; used so a mistyped pin repo (`conrad:vlc`) is caught as
/// `conraid:vlc`. None when there is no pin, the repo is valid, or nothing close.
fn fix_pin_repo(db: &PkgDb, m: &str) -> Option<String> {
    let (r, name) = m.split_once(':')?;
    let repos = db.all_repos();
    if repos.iter().any(|x| x == r) {
        return None; // repo part is fine — the name is the problem
    }
    let s = closest(r, repos.iter().map(|x| x.as_str()))?;
    Some(format!("{s}:{name}"))
}

/// Refuse to act when any argument matched nothing.
///
/// The details were already printed by the caller's miss report (with typo and
/// pin suggestions), so this only states that nothing was done and names the
/// arguments at fault.
///
/// Acting on the rest is the worst outcome available: the user asked for N
/// things, the tool understood N-1, and a partial result looks exactly like a
/// complete one. `download fontforge ponce` (a forgotten `:`) fetched fontforge
/// from *conraid* while the user was reading "no match for 'ponce'", and a
/// mistyped `remove` argument would take out the packages that did match — with
/// nothing to undo it. Re-running a corrected command costs seconds; a partial
/// install, upgrade or removal costs much more.
///
/// This generalises the judgement already made in `guard_shell_expansion`,
/// which refuses a whole command for the same reason in one narrow case.
/// `-y` does NOT bypass it: "don't ask me" is not "act on what you did not
/// understand".
///
/// It belongs at the command level, on user-supplied patterns only. Inside
/// `collect` it would break the internal `@repo`-only callers (`install-new`,
/// `dist_install_new`), which legitimately ignore misses: an empty repo — a
/// `patches` tree on -current, say — yields a miss and must stay harmless.
pub(crate) fn abort_on_misses(misses: &[String]) -> Result<(), String> {
    if misses.is_empty() {
        return Ok(());
    }
    let what = if misses.len() == 1 { "argument" } else { "arguments" };
    Err(format!(
        "nothing was done — {} {what} matched no package: {}\n  \
         fix or drop {} and run the command again",
        misses.len(),
        misses.join(", "),
        if misses.len() == 1 { "it" } else { "them" },
    ))
}

/// When a bare argument matched no package but names a REPO or a build TAG, the
/// user almost certainly meant a selector and lost its punctuation — a dropped
/// `:` in `download fontforge ponce`, or a missing `@` in `upgrade conraid`.
/// Suggesting the closest package name there is actively misleading (`ponce` ->
/// `poke`), so name what the word really is and give both selector forms.
///
/// Returns `None` for anything else, leaving the ordinary typo help in place.
/// A `repo:name` argument is not considered: it already carries its repo, and
/// `fix_pin_repo` handles a mistyped one.
pub(crate) fn selector_miss_hint(db: &PkgDb, miss: &str) -> Option<String> {
    if miss.starts_with('@') || miss.contains(':') {
        return None;
    }
    let miss = split_exact(miss).0;
    if db.is_repo(miss) {
        return Some(format!(
            "it is a repo, not a package; for one package from it use \
             '{miss}:<package>', for all of it use '@{miss}'"
        ));
    }
    if db.tag_in_use(miss) {
        return Some(format!(
            "it is a build tag, not a package; for the packages carrying it use \
             '@{miss}'"
        ));
    }
    None
}

/// Report package-name misses with guidance instead of a bare "no match":
///   * if the database is empty the real problem is missing metadata, so point
///     at `slacker update` (printed once);
///   * a `repo:name` pin with a mistyped repo suggests the closest repo;
///   * otherwise suggest the closest available name (the pin is kept on the
///     suggestion, so `alienbob:cvlc` -> `alienbob:vlc`).
/// Printed to stderr, matching the previous "no match for ..." behaviour.
fn report_pkg_misses(db: &PkgDb, misses: &[String]) {
    if misses.is_empty() {
        return;
    }
    if db.is_empty() {
        eprintln!("no repository metadata yet — run `slacker update` first");
        return;
    }
    for m in misses {
        if let Some(hint) = selector_miss_hint(db, m) {
            eprintln!("no match for '{m}' — {hint}");
            continue;
        }
        if let Some(fixed) = fix_pin_repo(db, m) {
            eprintln!("no match for '{m}' — did you mean '{fixed}'?");
            continue;
        }
        let (pin, name) = match m.split_once(':') {
            Some((r, n)) => (Some(r), n),
            None => (None, m.as_str()),
        };
        let (name, exact) = split_exact(name);
        let mut msg = format!("no match for '{m}'");
        if let Some(s) = closest(name, db.available_names()).filter(|s| !exact || s != name) {
            let s = if exact { format!("{s}=") } else { s };
            let suggestion = pin.map_or_else(|| s.clone(), |r| format!("{r}:{s}"));
            msg.push_str(&format!(" — did you mean '{suggestion}'?"));
        }
        eprintln!("{msg}");
    }
}

/// Report names that name no *installed* package (for upgrade/reinstall/remove):
///   * a `repo:name` pin with a mistyped repo suggests the closest repo;
///   * if the name exists in a repo, it simply was not installed — point at
///     `slacker install`;
///   * otherwise suggest the closest installed name (typo help).
fn report_installed_misses(db: &PkgDb, installed: &[pkg::PkgId], misses: &[String]) {
    for m in misses {
        if let Some(hint) = selector_miss_hint(db, m) {
            eprintln!("'{m}' is not installed — {hint}");
            continue;
        }
        if let Some(fixed) = fix_pin_repo(db, m) {
            eprintln!("'{m}' is not installed — did you mean '{fixed}'?");
            continue;
        }
        let typed = m.rsplit(':').next().unwrap_or(m); // strip any repo: pin
        let (name, exact) = split_exact(typed);
        if !db.candidates(name).is_empty() {
            eprintln!("'{m}' is not installed — install it first with `slacker install {typed}`");
        } else {
            let mut msg = format!("'{m}' is not installed");
            if let Some(s) = closest(name, installed.iter().map(|p| p.name.as_str())) {
                let eq = if exact { "=" } else { "" };
                msg.push_str(&format!(" — did you mean '{s}{eq}'?"));
            }
            eprintln!("{msg}");
        }
    }
}

/// Resolve upgrade/reinstall PATTERNs into available candidates, restricted to
/// *installed* packages and honouring build-tag source priority.
///
/// Two guarantees that `collect` (used for fresh installs) does not provide:
///
/// 1. For `@repo`/`@tag` the source that matters is where a package was built
///    (its build tag), not which repos merely ship that name. `@conraid` selects
///    the installed packages carrying conraid's tag (`cf`) and upgrades each
///    from conraid — it does NOT pull in an SBo-built `webkit2gtk4.1` just
///    because conraid also publishes that name. (Mirrors how `remove` treats @.)
///
/// 2. No selection may migrate an installed package to a *lower*-priority
///    source (e.g. an `_SBo` package, priority 100, down to conraid's 80). The
///    explicit `repo:name` pin is the deliberate override and bypasses this;
///    everything else — bare name, substring, series, `@repo`, `@tag` — is
///    held to the same source-priority rule `upgrade-all` uses.
fn collect_installed_targets<'a>(
    cfg: &Config,
    db: &'a PkgDb,
    installed: &[pkg::PkgId],
    patterns: &[String],
) -> Result<(Vec<&'a repo::AvailPkg>, Vec<String>, Vec<String>), String> {
    let tag_prios = &cfg.tag_priorities[..];
    let mut pinned_away: Vec<(String, String, String)> = Vec::new();
    for pat in patterns {
        validate_selector(db, pat)?;
    }
    reject_mixed_selectors(db, patterns)?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut protected = Vec::new(); // names kept because their source has priority
    let mut misses = Vec::new(); // plain names that matched no installed package
    for pat in patterns {
        if let Some(rest) = pat.strip_prefix('@') {
            // @repo -> installed packages whose build tag belongs to that repo
            // @_tag -> installed packages carrying that build tag
            let is_repo = db.is_repo(rest);
            let tags: HashSet<String> = if is_repo {
                db.repo_build_tags(rest)
            } else {
                std::iter::once(rest.to_string()).collect()
            };
            for inst in installed {
                // Installed from this very repo, as its pkgtools record or the
                // lists say (`installed_from`).
                let from_here = is_repo && installed_from(cfg, Some(db), inst) == Some(rest);
                if !(from_here || tags.contains(inst.build_tag())) || !seen.insert(inst.name.clone()) {
                    continue;
                }
                // @repo: candidate from that same repo (no migration). @tag: the
                // winning candidate for the name.
                let cand = if is_repo {
                    db.resolve(&format!("{rest}:{}", inst.name))
                } else {
                    db.resolve(&inst.name)
                };
                if let Some(c) = cand {
                    let pin = db.pinned_to(&inst.name);
                    // A pin decides the source, in either direction, as in
                    // upgrade-all: never from another repo, always from its own.
                    if let Some(p) = pin.filter(|p| *p != c.repo) {
                        if c.id.is_other_revision_of(inst) {
                            pinned_away.push((inst.name.clone(), p.to_string(), c.repo.clone()));
                        }
                        continue;
                    }
                    // A package that came from this repo does not change source
                    // here, so priority does not hold it, unless the user gave
                    // its build tag a priority of its own.
                    let own = from_here && !tag_prios.iter().any(|t| t.tag == inst.build_tag());
                    if pin.is_some() || own || db.upgrade_respects_priority(inst, c, tag_prios) {
                        out.push(c);
                    } else {
                        protected.push(kept_detail(db, inst, c, tag_prios));
                    }
                }
            }
        } else {
            // Plain name / substring / series, or an explicit `repo:name` pin.
            // Only the pin bypasses the source-priority guard.
            let pinned = pat.split_once(':').is_some();
            let mut hit = false;
            for p in db.match_pattern(pat) {
                let Some(inst) = installed.iter().find(|i| i.name == p.id.name) else {
                    continue;
                };
                hit = true;
                if !seen.insert(p.id.name.clone()) {
                    continue;
                }
                // Nor does a persistent pin on the name (`match_pattern` took
                // its candidate from the pinned repo).
                let pinned = pinned || db.pinned_to(&p.id.name) == Some(p.repo.as_str());
                if !pinned && !db.upgrade_respects_priority(inst, p, tag_prios) {
                    protected.push(kept_detail(db, inst, p, tag_prios));
                    continue;
                }
                out.push(p);
            }
            // A plain name that matched no installed package is a miss — the
            // caller turns it into a "not installed / did you mean" hint.
            if !hit {
                misses.push(pat.clone());
            }
        }
    }
    guard_shell_expansion(&misses)?;
    note_pinned_away(&pinned_away);
    Ok((out, protected, misses))
}

/// One "kept (priority)" detail line, explaining why an installed package was
/// not replaced — e.g. `webkit2gtk4.1  installed _SBo (100) — conraid (80) not
/// applied`. Source priority alone decides; versions are never compared.
///
/// A package whose build tag has no priority at all is a different case: it is
/// not outranking anything, it simply cannot be ranked, so it is kept as a
/// fail-safe. That is a configuration gap the user can close, so the line grows
/// a hint naming the two ways out — give the tag a priority, or remove the
/// package and install it from a repo.
fn kept_detail(
    db: &PkgDb,
    inst: &pkg::PkgId,
    cand: &repo::AvailPkg,
    tag_prios: &[crate::config::TagPriority],
) -> String {
    let prio = db.installed_priority(inst, tag_prios);
    let mut line = format!(
        "{}  installed {} ({}) — {} ({}) not applied",
        inst.name,
        installed_source_label(inst),
        priority_display(prio),
        cand.repo,
        db.repo_priority(&cand.repo),
    );
    let tag = inst.build_tag();
    if prio == i32::MAX && !tag.is_empty() {
        line.push_str(&format!(
            "\n      you installed {} from {}, but that tag has no priority in `repos`, \
             so it cannot be ranked.\n      It is kept for safety. Either give the tag a \
             priority (e.g. `100  {}  {}`) or `removepkg {}` and install it from a repo.",
            inst.name,
            tag,
            tag.trim_start_matches('_'),
            tag,
            inst.name,
        ));
    }
    line
}

pub(crate) fn cmd_install(cli: &Cli, cfg: &Config, patterns: &[String]) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    let (matched, misses) = collect(&db, patterns)?;
    report_pkg_misses(&db, &misses);
    // A miss means the argument named no package in any repo; do not install a
    // subset of what was asked for.
    abort_on_misses(&misses)?;
    // install = only packages that are not already installed and not blacklisted
    let mut frozen = Vec::new();
    let mut already = Vec::new();
    let mut pinned_away = Vec::new();
    let todo: Vec<_> = matched
        .into_iter()
        .map(|p| pin_among(&db, patterns, p))
        .filter(|p| {
            if p.frozen {
                frozen.push(p.id.name.clone());
                return false;
            }
            if system::is_installed(&installed, &p.id.name) {
                already.push(p.id.name.clone());
                return false;
            }
            if let Some(pin) = pinned_elsewhere(&db, patterns, p) {
                pinned_away.push((p.id.name.clone(), pin, p.repo.clone()));
                return false;
            }
            true
        })
        .collect();
    note_pinned_away(&pinned_away);

    if todo.is_empty() {
        // Still show why nothing will happen (frozen / already installed).
        show_plan(&[], &frozen, &already);
        // If the only reason is that they are already installed, nudge toward the
        // command that actually does something with an installed package.
        if frozen.is_empty() && !already.is_empty() {
            let one = &already[0];
            println!(
                "{}",
                ui::dim(&format!(
                    "already installed — use `slacker upgrade {one}` for a newer build, \
                     or `slacker reinstall {one}`."
                ))
            );
        }
        println!("Nothing to install.");
        return Ok(Outcome::NothingFound);
    }
    note_frozen_excluded(&frozen);
    // Did the picker actually prompt? (same condition select_packages uses to
    // skip asking). Only then print the "-> selected:" closer below, so the
    // numbered prompt is never read as referring to the dependency plan.
    let picker_asked = todo.len() > 1 && !cli.yes && !cli.dry_run;
    let todo = select_packages(todo, "install", &installed, cli.yes, cli.dry_run);
    if todo.is_empty() {
        println!("Nothing selected.");
        return Ok(Outcome::Ok);
    }
    if picker_asked {
        note_selected(&todo);
    }
    let resolve = cfg.resolve_deps && !cli.no_deps;
    let roots = todo.into_iter().map(|p| (p.clone(), InstallAction::Install)).collect();
    let plan = expand_with_deps(cfg, &db, &installed, roots, resolve, cli.dry_run || cli.yes, cli.dry_run, true)?;
    // `already` is shown via the same blue "kept" line as priority skips — both
    // mean "installed, leaving it alone".
    show_plan(&plan, &frozen, &already);
    report_pinned_in_plan(cfg, &plan);
    hint_freeze_pin();
    show_plan_alternatives(cfg, &db, &plan, resolve);
    note_optional_suggests(&plan, resolve);
    let conflicts = detect_conflicts(&plan, &installed, resolve);
    report_conflicts(&conflicts);
    advise_console_for_foundational(&plan);
    if !crate::space::confirm_space(cfg, &plan, cli.yes, cli.dry_run) {
        return Ok(Outcome::Ok);
    }
    if cli.dry_run {
        println!("(dry-run: nothing changed)");
        return Ok(Outcome::Ok);
    }
    if !confirm_conflicts("Proceed with installation?", &conflicts, cli.yes)? {
        return Ok(Outcome::Ok);
    }
    let before_cfgs = pending_configs();
    execute_plan(cfg, &plan, cli.yes)?;
    report_pending_configs(cli, cfg, &before_cfgs);
    Ok(Outcome::Ok)
}

pub(crate) fn cmd_upgrade(cli: &Cli, cfg: &Config, patterns: &[String]) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    let (cands, protected, misses) =
        collect_installed_targets(cfg, &db, &installed, patterns)?;
    report_installed_misses(&db, &installed, &misses);
    // A miss means the argument named nothing installed; do not upgrade a
    // subset of what was asked for.
    abort_on_misses(&misses)?;
    let mut frozen = Vec::new();
    let todo: Vec<_> = cands
        .into_iter()
        .filter(|p| {
            if p.frozen {
                frozen.push(p.id.name.clone());
                return false;
            }
            // `upgrade` acts only on packages that actually have a newer
            // revision available — or the same version from a HIGHER-priority
            // source, a genuine source migration, kept consistent with
            // `upgrade-all`. A package already at the offered version+build from
            // an equal-priority source has nothing to do, so it is dropped here.
            // Without this, `upgrade @repo` lists every installed package in the
            // repo (and would re-run upgradepkg over each), not just those with a
            // pending update. `reinstall` shares collect_installed_targets and
            // deliberately KEEPS the same-version candidate — which is why this
            // filter lives here, in the upgrade command, not in that function.
            if let Some(inst) = system::installed_by_name(&installed, &p.id.name) {
                let higher = db.repo_priority(&p.repo)
                    > db.installed_priority(inst, &cfg.tag_priorities);
                if !higher && !inst.is_other_revision_of(&p.id) {
                    return false;
                }
            }
            true
        })
        .collect();
    if todo.is_empty() {
        show_plan(&[], &frozen, &protected);
        println!("Nothing to upgrade.");
        return Ok(Outcome::NothingFound);
    }
    let mut pin_excluded: Vec<(String, String)> = patterns
        .iter()
        .flat_map(|pat| db.pin_excluded(pat, &installed))
        .collect();
    pin_excluded.sort();
    pin_excluded.dedup();
    note_pin_excluded(&pin_excluded);
    note_frozen_excluded(&frozen);
    let todo = select_packages(todo, "upgrade", &installed, cli.yes, cli.dry_run);
    if todo.is_empty() {
        println!("Nothing selected.");
        return Ok(Outcome::Ok);
    }
    let resolve = cfg.resolve_deps && !cli.no_deps;
    let roots = todo.into_iter().map(|p| (p.clone(), InstallAction::Upgrade)).collect();
    let plan = expand_with_deps(cfg, &db, &installed, roots, resolve, cli.dry_run || cli.yes, cli.dry_run, true)?;
    show_plan(&plan, &frozen, &protected);
    report_pinned_in_plan(cfg, &plan);
    hint_freeze_pin();
    note_optional_suggests(&plan, resolve);
    let conflicts = detect_conflicts(&plan, &installed, resolve);
    report_conflicts(&conflicts);
    advise_console_for_foundational(&plan);
    if !crate::space::confirm_space(cfg, &plan, cli.yes, cli.dry_run) {
        return Ok(Outcome::Ok);
    }
    if cli.dry_run {
        println!("(dry-run: nothing changed)");
        return Ok(Outcome::Ok);
    }
    if !confirm_conflicts("Proceed with upgrade?", &conflicts, cli.yes)? {
        return Ok(Outcome::Ok);
    }
    let before_cfgs = pending_configs();
    execute_plan(cfg, &plan, cli.yes)?;
    report_pending_configs(cli, cfg, &before_cfgs);
    Ok(Outcome::Ok)
}

pub(crate) fn cmd_reinstall(cli: &Cli, cfg: &Config, patterns: &[String]) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    let (cands, protected, misses) =
        collect_installed_targets(cfg, &db, &installed, patterns)?;
    report_installed_misses(&db, &installed, &misses);
    // A miss means the argument named nothing installed; do not reinstall a
    // subset of what was asked for.
    abort_on_misses(&misses)?;
    let mut frozen = Vec::new();
    let todo: Vec<_> = cands
        .into_iter()
        .filter(|p| {
            if p.frozen {
                frozen.push(p.id.name.clone());
                return false;
            }
            true
        })
        .collect();
    if todo.is_empty() {
        show_plan(&[], &frozen, &protected);
        println!("Nothing to reinstall.");
        return Ok(Outcome::NothingFound);
    }
    let mut pin_excluded: Vec<(String, String)> = patterns
        .iter()
        .flat_map(|pat| db.pin_excluded(pat, &installed))
        .collect();
    pin_excluded.sort();
    pin_excluded.dedup();
    note_pin_excluded(&pin_excluded);
    note_frozen_excluded(&frozen);
    let todo = select_packages(todo, "reinstall", &installed, cli.yes, cli.dry_run);
    if todo.is_empty() {
        println!("Nothing selected.");
        return Ok(Outcome::Ok);
    }
    let resolve = cfg.resolve_deps && !cli.no_deps;
    let roots = todo.into_iter().map(|p| (p.clone(), InstallAction::Reinstall)).collect();
    let plan = expand_with_deps(cfg, &db, &installed, roots, resolve, cli.dry_run || cli.yes, cli.dry_run, true)?;
    show_plan(&plan, &frozen, &protected);
    report_pinned_in_plan(cfg, &plan);
    hint_freeze_pin();
    note_optional_suggests(&plan, resolve);
    let conflicts = detect_conflicts(&plan, &installed, resolve);
    report_conflicts(&conflicts);
    if !crate::space::confirm_space(cfg, &plan, cli.yes, cli.dry_run) {
        return Ok(Outcome::Ok);
    }
    if cli.dry_run {
        println!("(dry-run: nothing changed)");
        return Ok(Outcome::Ok);
    }
    if !confirm_conflicts("Proceed with reinstall?", &conflicts, cli.yes)? {
        return Ok(Outcome::Ok);
    }
    let before_cfgs = pending_configs();
    execute_plan(cfg, &plan, cli.yes)?;
    report_pending_configs(cli, cfg, &before_cfgs);
    Ok(Outcome::Ok)
}

/// `a/`, `kde/`: the series a `remove` argument names, if it is one (a word
/// followed by a single trailing `/`, not an `@` selector or `repo:name`).
fn series_selector(pat: &str) -> Option<&str> {
    let set = pat.strip_suffix('/')?;
    (!set.is_empty() && !set.contains(['/', ':', '@'])).then_some(set)
}

pub(crate) fn cmd_remove(cli: &Cli, cfg: &Config, patterns: &[String]) -> Result<Outcome, String> {
    for pat in patterns {
        validate_exact(pat)?;
    }
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    // Load the package DB if an @repo/@tag, `repo:name` or a `set/` selector is
    // used (needs it to tell which repo a package came from, or a package's
    // series), or if a freeze rule needs it:
    // a series (`a/`) or `@repo` rule matches an installed package only through
    // the repos' PACKAGE LOCATION / tags. There a repo without package data is
    // skipped with a note.
    let db = if patterns.iter().any(|p| p.starts_with('@') || p.contains(':') || series_selector(p).is_some()) {
        Some(PkgDb::load(cfg)?)
    } else if cfg.blacklist.iter().any(|r| r.needs_package_lists()) {
        let (db, missing) = PkgDb::load_available(cfg);
        if !missing.is_empty() {
            eprintln!(
                "{}",
                ui::yellow(&format!("note: no package data for {}", missing.join(", ")))
            );
            eprintln!(
                "  {}",
                ui::dim("series and @repo freeze rules cannot be checked for its packages (run `slacker update`)")
            );
        }
        Some(db)
    } else {
        None
    };

    let mut todo: Vec<&pkg::PkgId> = Vec::new();
    let mut frozen: Vec<String> = Vec::new();
    let mut misses: Vec<String> = Vec::new();
    let mut miss_pats: Vec<String> = Vec::new(); // raw patterns, for the shell-expansion gate
    let mut seen = HashSet::new();

    for pat in patterns {
        if let Some(rest) = pat.strip_prefix('@') {
            // @repo  -> installed packages that came from that repo, exactly
            //           what list-repos counts for it: a tagless build is the
            //           official repo's, any other goes by `repo_for_installed`.
            //           Not "any build tag the repo ships": a tag can be shared
            //           (extra/ ships alienbob's slackpkg+ as `alien`) and most
            //           subtrees ship tagless builds, so `@extras` used to take
            //           every alien package and every official one.
            // @_tag  -> installed packages carrying that build tag
            let db = db.as_ref().expect("db loaded for @ selector");
            validate_selector(db, pat)?;
            let is_repo = db.is_repo(rest);
            let from_here = |inst: &pkg::PkgId| {
                if !is_repo {
                    return inst.build_tag() == rest;
                }
                installed_from(cfg, Some(db), inst) == Some(rest)
            };
            for inst in &installed {
                if from_here(inst) && seen.insert(inst.name.clone()) {
                    if bl_installed(cfg, Some(db), inst) {
                        frozen.push(inst.name.clone());
                        continue;
                    }
                    todo.push(inst);
                }
            }
            continue;
        }
        // `set/` -> the installed official packages of that series (only the
        // official tree has series). Only with the trailing `/`; a bare word
        // stays a name.
        if let Some(set) = series_selector(pat) {
            let db = db.as_ref().expect("db loaded for a series/ selector");
            if !db.has_series(set) {
                return Err(format!("no series '{set}/' in the official tree"));
            }
            for inst in &installed {
                if db.series_of_installed(inst) == Some(set) && seen.insert(inst.name.clone()) {
                    if bl_installed(cfg, Some(db), inst) {
                        frozen.push(inst.name.clone());
                        continue;
                    }
                    todo.push(inst);
                }
            }
            continue;
        }
        // plain name / substring match against installed names; `name=` is the
        // whole name. `repo:name` takes only what came from that repo, told as
        // for `@repo` above (until 30 Dec 2026 the `repo:` was dropped).
        let (repo, term) = match pat.split_once(':') {
            Some((r, n)) => (Some(r), n),
            None => (None, pat.as_str()),
        };
        let (term, exact) = split_exact(term);
        if let (Some(r), Some(db)) = (repo, db.as_ref()) {
            if !db.is_repo(r) {
                miss_pats.push(pat.clone());
                let mut msg = format!("'{pat}': unknown repo '{r}'");
                if let Some(fixed) = fix_pin_repo(db, pat) {
                    msg.push_str(&format!(" — did you mean '{fixed}'?"));
                }
                misses.push(msg);
                continue;
            }
        }
        let mut hit = false;
        let mut elsewhere: Vec<String> = Vec::new(); // the name matched, the repo did not
        for inst in &installed {
            if name_matches(&inst.name, term, exact) {
                if let (Some(r), Some(db)) = (repo, db.as_ref()) {
                    let src = installed_from(cfg, Some(db), inst);
                    if src != Some(r) {
                        elsewhere.push(match src {
                            Some(s) => format!("{} is from {s}", inst.name),
                            None => format!("{} is from no configured repo", inst.name),
                        });
                        continue;
                    }
                }
                hit = true;
                if !seen.insert(inst.name.clone()) {
                    continue;
                }
                if bl_installed(cfg, db.as_ref(), inst) {
                    frozen.push(inst.name.clone());
                    continue;
                }
                todo.push(inst);
            }
        }
        // Named something that is not installed: say so (with a typo hint over
        // the installed set) rather than letting it vanish into "Nothing to remove".
        if !hit {
            miss_pats.push(pat.clone());
            let mut msg = format!("'{pat}' is not installed");
            if !elsewhere.is_empty() {
                let more = elsewhere.len().saturating_sub(3);
                elsewhere.truncate(3);
                msg.push_str(&format!(" — {}", elsewhere.join(", ")));
                if more > 0 {
                    msg.push_str(&format!(", +{more} more"));
                }
            } else if let Some(s) = closest(term, installed.iter().map(|p| p.name.as_str())) {
                let eq = if exact { "=" } else { "" };
                msg.push_str(&format!(" — did you mean '{s}{eq}'?"));
            }
            misses.push(msg);
        }
    }
    guard_shell_expansion(&miss_pats)?;
    for m in &misses {
        eprintln!("{m}");
    }
    // A miss means the argument named nothing installed. Removal is the one
    // action with nothing to undo it, so a mistyped argument must not be
    // allowed to take out the packages that did match. `miss_pats` holds the
    // raw arguments; `misses` holds their already-printed explanations.
    abort_on_misses(&miss_pats)?;
    if todo.is_empty() {
        if !frozen.is_empty() {
            println!("{}", ui::purple("  frozen (blacklisted — left unchanged):"));
            for n in &frozen {
                println!("    {}", ui::white(n));
            }
        }
        println!("Nothing to remove.");
        return Ok(Outcome::NothingFound);
    }
    note_frozen_excluded(&frozen);
    let todo = select_packages_pkgid(todo, "remove", cli.yes, cli.dry_run);
    if todo.is_empty() {
        println!("Nothing selected.");
        return Ok(Outcome::Ok);
    }
    let rows: Vec<PlanRow> = todo
        .iter()
        .map(|p| PlanRow {
            action: "remove",
            color: ui::red,
            name: p.name.clone(),
            version: format!("{}-{}-{}", p.version, p.arch, p.build),
            repo: {
                let t = p.build_tag();
                if t.is_empty() { "-".to_string() } else { t.to_string() }
            },
            note: String::new(),
        })
        .collect();
    print_table(&rows);
    if !frozen.is_empty() {
        println!("{}", ui::purple("  frozen (blacklisted — left unchanged):"));
        for n in &frozen {
            println!("    {}", ui::white(n));
        }
    }
    if cli.dry_run {
        println!("(dry-run: nothing changed)");
        return Ok(Outcome::Ok);
    }
    if !confirm("Proceed with removal?", cli.yes) {
        return Ok(Outcome::Ok);
    }
    for p in &todo {
        system::remove_package(&p.tag())?;
    }
    Ok(Outcome::Ok)
}

pub(crate) fn cmd_download(
    cli: &Cli,
    cfg: &Config,
    patterns: &[String],
    output: Option<&str>,
) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    let (matched, misses) = collect(&db, patterns)?;
    report_pkg_misses(&db, &misses);
    // A miss means the argument named nothing downloadable; do not fetch a
    // different package than the one that was asked for.
    abort_on_misses(&misses)?;
    if matched.is_empty() {
        println!("Nothing to download.");
        return Ok(Outcome::NothingFound);
    }

    // Where to save: a user-given directory, or the package cache by default.
    let out_dir = output.map(std::path::PathBuf::from);
    if let Some(dir) = &out_dir {
        std::fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    }
    let dest_label = match &out_dir {
        Some(d) => d.display().to_string(),
        None => cfg.cache_dir.join("packages").display().to_string(),
    };

    // dry-run: list everything that matches, change nothing.
    if cli.dry_run {
        for p in &matched {
            println!(
                "  {} {} {}",
                ui::green("would download"),
                ui::cyan(&format!("[{}]", p.repo)),
                ui::white(&p.filename)
            );
        }
        println!("(dry-run: nothing downloaded)");
        return Ok(Outcome::Ok);
    }

    // Present the matched packages and let the user choose which to fetch — the
    // same numbered-selection UI as install/upgrade/reinstall. A single match,
    // or `-y`, takes everything without a prompt.
    let matched = select_packages(matched, "download", &[], cli.yes, cli.dry_run);
    if matched.is_empty() {
        println!("Nothing selected.");
        return Ok(Outcome::Ok);
    }
    println!(
        "{}",
        ui::blue(&format!(
            "Downloading {} package(s) into {dest_label}.",
            matched.len()
        ))
    );

    // Build the work list (repo + safe destination per package). An unsafe
    // filename is a path-traversal red flag — a hard error, not a skip.
    let mut items: Vec<DlItem> = Vec::with_capacity(matched.len());
    for p in &matched {
        let r = cfg.repo_by_name(&p.repo).ok_or("internal repo lookup failed")?;
        if !pkg::is_safe_filename(&p.filename) {
            return Err(format!(
                "repo '{}' supplied an unsafe package filename {:?} — refusing \
                 (possible path-traversal attack)",
                p.repo, p.filename
            ));
        }
        let dest = match &out_dir {
            Some(d) => d.join(&p.filename),
            None => system::cached_pkg_path(&cfg.cache_dir, &p.repo, &p.filename),
        };
        items.push(DlItem { repo: r, pkg: p, dest });
    }

    // Single package: the same download as many (the live progress line,
    // issue #27); a failure stops the command, as there is nothing else.
    if items.len() == 1 {
        let it = &items[0];
        match parallel_fetch(cfg, &items, 1).pop().map(|o| o.result) {
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(e),
            None => return Err(format!("{}: the download did not finish", it.pkg.id.name)),
        }
        println!(
            "{} {}",
            ui::green("downloaded:"),
            ui::dim(&it.dest.display().to_string())
        );
        return Ok(Outcome::Ok);
    }

    // Several packages: download + verify in parallel, best-effort. A package
    // that fails is skipped and reported; the rest still land on disk.
    let outcomes = parallel_fetch(cfg, &items, cfg.max_parallel);
    let (ready, dl_failed) = summarize_outcomes(&outcomes, items.len());
    let ok = ready.iter().filter(|&&b| b).count();
    report_batch_failures(items.len(), ok, &dl_failed, &[]);
    if dl_failed.is_empty() {
        println!(
            "{}",
            ui::green(&format!("Downloaded {ok} package(s) into {dest_label}."))
        );
    }
    Ok(Outcome::Ok)
}

pub(crate) fn cmd_upgrade_all(cli: &Cli, cfg: &Config) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;
    // upgrades_for already treats a frozen candidate as absent and falls through
    // to the next non-frozen candidate by priority (never below the installed
    // source's priority). `held` are packages whose only newer candidate is
    // frozen — reported as frozen/skipped so the user sees the freeze took
    // effect, rather than a silent drop.
    let (ups, held) = db.upgrades_for(&installed, &cfg.tag_priorities);
    note_frozen_excluded(&held);
    if ups.is_empty() {
        println!("Everything is up to date.");
        return Ok(Outcome::Ok);
    }
    // Let the user deselect upgrades before anything is resolved or applied.
    // This is the same select-before-resolve step install/upgrade/reinstall use:
    // dependencies are then computed only for what is kept, so the dep resolver
    // is never re-run on a trimmed plan. Skipped under --yes/--dry-run or a
    // single upgrade (select_packages returns the input unchanged there).
    let chosen = select_packages(
        ups.iter().map(|u| u.available).collect(),
        "upgrade",
        &installed,
        cli.yes,
        cli.dry_run,
    );
    if chosen.is_empty() {
        println!("Nothing selected.");
        return Ok(Outcome::Ok);
    }
    let self_upgrade = chosen.iter().any(|a| crate::carries_slacker_binary(&a.id.name));
    let resolve = cfg.resolve_deps && !cli.no_deps;
    let roots: Vec<_> =
        chosen.iter().map(|&a| (a.clone(), InstallAction::Upgrade)).collect();

    // Resolve dependencies up front, so the complete plan — including any new
    // packages pulled in as dependencies — is shown *before* we ask to proceed.
    // In a dry-run we keep installed versions for conflicts (no prompts).
    let plan = expand_with_deps(cfg, &db, &installed, roots, resolve, cli.dry_run || cli.yes, cli.dry_run, false)?;

    print_plan(&plan);
    report_pinned_in_plan(cfg, &plan);
    hint_freeze_pin();

    note_optional_suggests(&plan, resolve);
    let conflicts = detect_conflicts(&plan, &installed, resolve);
    report_conflicts(&conflicts);
    advise_console_for_foundational(&plan);
    if !crate::space::confirm_space(cfg, &plan, cli.yes, cli.dry_run) {
        return Ok(Outcome::Ok);
    }
    if cli.dry_run {
        println!("(dry-run: nothing changed)");
        return Ok(Outcome::Ok);
    }
    if !confirm_conflicts("Proceed with upgrade-all?", &conflicts, cli.yes)? {
        return Ok(Outcome::Ok);
    }
    let before_cfgs = pending_configs();
    execute_plan(cfg, &plan, cli.yes)?;
    report_pending_configs(cli, cfg, &before_cfgs);
    // A nod to the official tree when this upgrade actually touched it (a package
    // from the main slackware repo or one of its subtrees: patches/extra/...).
    if plan
        .iter()
        .any(|it| cfg.repo_by_name(&it.pkg.repo).is_some_and(|r| r.official || r.subtree))
        && config::banner_enabled(&cfg.config_dir)
    {
        banner::show();
    }
    if self_upgrade {
        println!("slacker upgraded itself; running the command again is optional, not mandatory.");
        return Ok(Outcome::SelfUpgrade);
    }
    Ok(Outcome::Ok)
}

pub(crate) fn cmd_install_new(cli: &Cli, cfg: &Config, repos: &[String]) -> Result<Outcome, String> {
    let db = PkgDb::load(cfg)?;
    let installed = system::installed_packages(&cfg.pkg_db_dir)?;

    // Which repos to scan for newly-added packages:
    //   - no argument  -> the official repo(s) PLUS any Slackware distribution
    //     subtree (extra/patches/testing/pasture) the user has ranked ABOVE the
    //     base official repo. A subtree is part of the official distribution;
    //     ranking it over the base is an explicit "I want its packages" (e.g.
    //     patches at 200, or conraid's testing bumped to 105), so install-new
    //     treats it as official too. A subtree left at or below the base stays
    //     opt-in. `collect` then dedups per name to the priority winner (and
    //     falls back off a frozen candidate), so the higher subtree wins only
    //     when it actually offers the package and is not frozen.
    //   - repo name(s) -> exactly those, so the user can opt in to any repo
    //     explicitly (e.g. `slacker install-new alienbob`, or a low-ranked
    //     subtree the default scan skips).
    let selected: Vec<&config::Repo> = if repos.is_empty() {
        let off_prio = cfg.official_repo_priority();
        cfg.repos
            .iter()
            .filter(|r| {
                r.official || (r.subtree && off_prio.is_some_and(|op| r.priority > op))
            })
            .collect()
    } else {
        let mut out = Vec::new();
        for name in repos {
            match cfg.repos.iter().find(|r| &r.name == name) {
                Some(r) => out.push(r),
                None => {
                    return Err(format!(
                        "install-new: unknown repo '{name}'{}",
                        at_prefix_hint(cfg, name)
                    ))
                }
            }
        }
        out
    };
    if selected.is_empty() {
        return Err("install-new: no official repo configured; name a repo explicitly".into());
    }

    // install-new offers every package the selected repos provide that is NOT
    // already installed and NOT frozen — the same "fill what's missing" logic as
    // `install @<repo>` (collect -> match_pattern, then drop installed/frozen).
    // Compared against the live installed set, it catches both genuinely-new
    // distribution packages AND anything the user removed, robustly across any
    // number of updates.
    //
    // NOTE: this replaced the earlier "names added since the last update"
    // behaviour, which diffed PACKAGES.TXT.prev. That baseline is overwritten on
    // every `update` (so additions were lost after a second update) and never
    // caught packages the user had removed. The old prev-diff machinery
    // (repo::previous_names + PkgDb::newly_added, and the PACKAGES.TXT.prev that
    // `update_repo` still keeps) is intentionally LEFT IN PLACE, unused, in case
    // it is needed again later or elsewhere — see the notes at those functions.
    //
    // Scope is official-only by default (immutable/third-party repos are not
    // pulled in unless named); the blacklist filter keeps frozen packages out.
    let at: Vec<String> = selected.iter().map(|r| format!("@{}", r.name)).collect();
    let (matched, _misses) = collect(&db, &at)?;
    let mut frozen = Vec::new();
    let mut pinned_away = Vec::new();
    let todo: Vec<_> = matched
        .into_iter()
        .map(|p| pin_among(&db, &at, p))
        .filter(|p| {
            if p.frozen {
                frozen.push(p.id.name.clone());
                return false;
            }
            if system::is_installed(&installed, &p.id.name) {
                return false;
            }
            if let Some(pin) = pinned_elsewhere(&db, &at, p) {
                pinned_away.push((p.id.name.clone(), pin, p.repo.clone()));
                return false;
            }
            true
        })
        .collect();
    note_pinned_away(&pinned_away);
    if todo.is_empty() {
        println!("No new packages to install.");
        note_frozen_count(&frozen);
        return Ok(Outcome::NothingFound);
    }
    // Let the user deselect before resolving deps (same select-before-resolve
    // step the other install paths use; skipped under --yes/--dry-run/single).
    note_frozen_count(&frozen);
    let todo = select_packages(todo, "install", &installed, cli.yes, cli.dry_run);
    if todo.is_empty() {
        println!("Nothing selected.");
        return Ok(Outcome::Ok);
    }
    let resolve = cfg.resolve_deps && !cli.no_deps;
    let roots = todo.into_iter().map(|p| (p.clone(), InstallAction::Install)).collect();
    // Resolve dependencies up front so any extra packages pulled in are shown
    // before we ask to proceed (dry-run keeps installed versions, no prompts).
    let plan = expand_with_deps(cfg, &db, &installed, roots, resolve, cli.dry_run || cli.yes, cli.dry_run, false)?;
    // No frozen list here: it was already counted above, once per run.
    show_plan(&plan, &[], &[]);
    report_pinned_in_plan(cfg, &plan);
    hint_freeze_pin();
    show_plan_alternatives(cfg, &db, &plan, resolve);
    note_optional_suggests(&plan, resolve);
    let conflicts = detect_conflicts(&plan, &installed, resolve);
    report_conflicts(&conflicts);
    if !crate::space::confirm_space(cfg, &plan, cli.yes, cli.dry_run) {
        return Ok(Outcome::Ok);
    }
    if cli.dry_run {
        println!("(dry-run: nothing changed)");
        return Ok(Outcome::Ok);
    }
    if !confirm_conflicts("Install new packages?", &conflicts, cli.yes)? {
        return Ok(Outcome::Ok);
    }
    let before_cfgs = pending_configs();
    execute_plan(cfg, &plan, cli.yes)?;
    report_pending_configs(cli, cfg, &before_cfgs);
    Ok(Outcome::Ok)
}

/// Parse a keep-selection like "1 3 5", "1,3,5" or "2-4" into a set of 1-based
/// indices, ignoring anything out of range or unparseable.
/// Like `select_packages` but for installed `PkgId`s (used by remove).
fn select_packages_pkgid<'a>(
    pkgs: Vec<&'a pkg::PkgId>,
    verb: &str,
    assume_yes: bool,
    dry_run: bool,
) -> Vec<&'a pkg::PkgId> {
    if pkgs.len() <= 1 || assume_yes || dry_run {
        return pkgs;
    }
    println!("{}", ui::blue(&format!("'{verb}' matched {} packages:", pkgs.len())));
    for (i, p) in pkgs.iter().enumerate() {
        println!(
            "  {}) {}{}",
            ui::dim(&format!("{:>3}", i + 1)),
            ui::white(&p.name),
            ui::dim(&format!("-{}-{}-{}", p.version, p.arch, p.build))
        );
    }
    print!(
        "{} ",
        hilite_keys(&format!(
            "Enter numbers to {verb} (e.g. 1 3 5 or 2-4), [Enter] for all, [n] to cancel:"
        ))
    );
    std::io::stdout().flush().ok();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return Vec::new();
    }
    let t = line.trim();
    if t.eq_ignore_ascii_case("n") {
        return Vec::new();
    }
    if t.is_empty() {
        return pkgs;
    }
    let sel = parse_selection(t, pkgs.len());
    if sel.is_empty() {
        println!("    {}", ui::blue(&format!("didn't understand {t:?} — nothing selected.")));
        return Vec::new();
    }
    pkgs.into_iter()
        .enumerate()
        .filter(|(i, _)| sel.contains(&(i + 1)))
        .map(|(_, p)| p)
        .collect()
}

/// When a pattern matched more than one package, show a numbered list and let
/// the user pick which to act on: Enter = all, numbers/ranges (`1 3 5` or
/// `2-4`) = those only, `n` = cancel. A single match is returned unchanged.
/// With --yes (or in a dry-run preview) all matches are kept without asking.
fn select_packages<'a>(
    pkgs: Vec<&'a repo::AvailPkg>,
    verb: &str,
    installed: &[pkg::PkgId],
    assume_yes: bool,
    dry_run: bool,
) -> Vec<&'a repo::AvailPkg> {
    if pkgs.len() <= 1 || assume_yes || dry_run {
        return pkgs;
    }
    println!("{}", ui::blue(&format!("'{verb}' matched {} packages:", pkgs.len())));
    for (i, p) in pkgs.iter().enumerate() {
        // The target build: name in white, the rest dim (as before).
        let target = format!(
            "{}{}",
            ui::white(&p.id.name),
            ui::dim(&format!("-{}-{}-{}", p.id.version, p.id.arch, p.id.build))
        );
        // When this name is already installed as a DIFFERENT build, show the
        // full-tag transition `old -> new`, so the user sees exactly which build
        // is being replaced — the case that matters when a name is offered by
        // several repos and an accidental cross-repo change is the worry. A
        // fresh install (nothing installed by this name) or a same-build
        // reinstall shows the target alone. `download` passes an empty installed
        // set here, since a download replaces nothing.
        let shown = match system::installed_by_name(installed, &p.id.name) {
            Some(inst) if inst.tag() != p.id.tag() => {
                format!("{} {}", ui::dim(&format!("{} ->", inst.tag())), target)
            }
            _ => target,
        };
        println!(
            "  {}) {} {}",
            ui::dim(&format!("{:>3}", i + 1)),
            ui::cyan(&format!("[{}]", p.repo)),
            shown
        );
    }
    print!(
        "{} ",
        hilite_keys(&format!(
            "Enter numbers to {verb} (e.g. 1 3 5 or 2-4), [Enter] for all, [n] to cancel:"
        ))
    );
    std::io::stdout().flush().ok();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return Vec::new();
    }
    let t = line.trim();
    if t.eq_ignore_ascii_case("n") {
        return Vec::new();
    }
    if t.is_empty() {
        return pkgs;
    }
    let sel = parse_selection(t, pkgs.len());
    if sel.is_empty() {
        println!("    {}", ui::blue(&format!("didn't understand {t:?} — nothing selected.")));
        return Vec::new();
    }
    pkgs.into_iter()
        .enumerate()
        .filter(|(i, _)| sel.contains(&(i + 1)))
        .map(|(_, p)| p)
        .collect()
}

/// Close the numbered picker visually (plain `install` only): one dim line
/// confirming what was selected. Without it, the "Enter numbers ..." prompt
/// sits directly above the (unnumbered) dependency plan and reads as if the
/// numbers applied to the deps — with resolve-stock, official installs now
/// print large dep tables, so that misreading would hit everyone. The other
/// picker users (upgrade / reinstall / download / install-new) keep their
/// output exactly as before.
fn note_selected(chosen: &[&repo::AvailPkg]) {
    if chosen.is_empty() {
        return;
    }
    let names: Vec<String> =
        chosen.iter().map(|p| format!("{} ({})", p.id.name, p.repo)).collect();
    println!("  {}", ui::dim(&format!("-> selected: {}", names.join(", "))));
}

/// What the filesystem says about one .new file at one moment: device, inode,
/// change time (seconds, nanoseconds), size and modification time. installpkg
/// unpacks with `tar --unlink-first`, so a package that ships a .new again
/// gives it a new inode and change time even when its content, size and
/// modification time (taken from the package) are the same as before.
type ConfigStamp = (u64, u64, i64, i64, u64, i64);

/// The .new files of one moment, each with its stamp. Held in memory for the
/// length of one command only: nothing is written anywhere, and nothing is
/// kept between runs.
pub(crate) type PendingConfigs = std::collections::HashMap<PathBuf, Option<ConfigStamp>>;

fn config_stamp(path: &std::path::Path) -> Option<ConfigStamp> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).ok()?;
    Some((m.dev(), m.ino(), m.ctime(), m.ctime_nsec(), m.size(), m.mtime()))
}

/// The *.new config files on disk now: taken before packages are applied, so
/// `report_pending_configs` can tell this run's from older ones.
pub(crate) fn pending_configs() -> PendingConfigs {
    newconfig::find_new_configs(&newconfig::default_roots())
        .into_iter()
        .map(|nc| {
            let stamp = config_stamp(&nc.new_file);
            (nc.new_file, stamp)
        })
        .collect()
}

/// Whether a .new file found after the packages were applied is this run's: it
/// was not there before, or it was and has been written again since (a
/// reinstall, or an upgrade that ships a newer .new over one still pending). A
/// file whose stamp cannot be read either time is taken as unchanged, so an
/// old pending file is never reported as new by mistake.
fn is_fresh_config(before: &PendingConfigs, path: &std::path::Path, now: Option<ConfigStamp>) -> bool {
    match before.get(path) {
        None => true,
        Some(was) => match (was, now) {
            (Some(a), Some(b)) => *a != b,
            _ => false,
        },
    }
}

/// What to do about the .new files a command just left behind.
#[derive(Debug, PartialEq)]
enum AfterConfigs {
    /// Print the reminder to run `slacker new-config`.
    Remind,
    /// Ask "Run new-config now? [Y/n]".
    Ask,
    /// Run new-config right away.
    Run,
}

/// new-config is chained only when someone is there to answer it: input and
/// output both a terminal, no --yes (cron, scripts, a Dockerfile `RUN ... -y`,
/// which must never have .new files removed behind their back) and not a dry
/// run, and only when this run left new .new files (older pending ones keep
/// the reminder, so they do not bring the menu back after every command).
fn after_configs(mode: NewConfigAfter, yes: bool, dry_run: bool, interactive: bool, fresh: bool) -> AfterConfigs {
    if yes || dry_run || !interactive || !fresh {
        return AfterConfigs::Remind;
    }
    match mode {
        NewConfigAfter::Ask => AfterConfigs::Ask,
        NewConfigAfter::Run => AfterConfigs::Run,
        NewConfigAfter::Off => AfterConfigs::Remind,
    }
}

/// "Run new-config now? [Y/n]". Enter or y runs it; n, anything else, or a
/// closed input (end of file: no one is typing, e.g. `docker run -t` without
/// `-i`) does not.
fn ask_run_new_config() -> bool {
    print!(
        "\n{} {}{}{}{}{} ",
        ui::blue("Run new-config now?"),
        ui::blue("["),
        ui::white("Y"),
        ui::blue("/"),
        ui::white("n"),
        ui::blue("]")
    );
    std::io::stdout().flush().ok();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => {
            println!();
            false
        }
        Ok(_) => matches!(line.trim().to_ascii_lowercase().as_str(), "" | "y" | "yes"),
    }
}

/// Run new-config inside this command. The packages are already installed, so
/// a failure here is reported but does not turn the command into an error.
fn run_new_config(cli: &Cli) {
    println!();
    if let Err(e) = cmd_new_config(cli, false) {
        eprintln!("{}", ui::red(&format!("new-config: {e}")));
    }
}

/// After packages are applied, report pending *.new config files, separating
/// ones created by this run from leftovers already on disk, and then either
/// point at `slacker new-config`, ask to run it, or run it (NEWCONFIG_AFTER,
/// see `after_configs`). Silent when there are none. `before` is the set of
/// .new files that existed prior to the operation (see `pending_configs`).
pub(crate) fn report_pending_configs(cli: &Cli, cfg: &Config, before: &PendingConfigs) {
    report_configs(cli, cfg, before);
    report_stale_programs(cfg);
}

/// After packages are applied: running programs that still use files an
/// upgrade replaced, as one line pointing at `slacker check-restart`. The same
/// scan as check-restart (about 1.5 s on a desktop), run quietly; nothing is
/// printed when there are none. These commands run as root, so every process
/// is seen. The count includes programs left by earlier upgrades.
fn report_stale_programs(cfg: &Config) {
    let n = crate::stale::scan(&cfg.pkg_db_dir, &cfg.adm_dir.join("removed_packages")).procs.len();
    if n == 0 {
        return;
    }
    println!("\n{}", ui::white(&format!("{n} running program(s) still use files an upgrade replaced.")));
    println!("  {}", ui::dim("Run `slacker check-restart` to see them, then restart them or reboot."));
}

fn report_configs(cli: &Cli, cfg: &Config, before: &PendingConfigs) {
    use std::io::IsTerminal;
    let current = newconfig::find_new_configs(&newconfig::default_roots());
    if current.is_empty() {
        return;
    }
    let (fresh, old): (Vec<_>, Vec<_>) = current
        .iter()
        .partition(|nc| is_fresh_config(before, &nc.new_file, config_stamp(&nc.new_file)));
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let next = after_configs(cfg.newconfig_after, cli.yes, cli.dry_run, interactive, !fresh.is_empty());
    if next == AfterConfigs::Run {
        // new-config lists the files itself.
        println!("\n{}", ui::blue("New configuration files were installed; running new-config:"));
        run_new_config(cli);
        return;
    }
    // A file with a NEWCONFIG_* rule is marked with it: new-config applies the
    // rule before anything else (NEWCONFIG_KEEP first of all), so such a file
    // never reaches the menu.
    let rules = config::newconfig_rules(&cli.config_dir);
    let line = |nc: &newconfig::NewConfig| match preset_key(&nc.target, &rules) {
        Some(key) => format!("  {}  {}", ui::white(&nc.new_file.display().to_string()), ui::dim(&format!("({key})"))),
        None => format!("  {}", ui::white(&nc.new_file.display().to_string())),
    };
    if !fresh.is_empty() {
        println!(
            "\n{}",
            ui::blue("New configuration files were installed (your current ones were kept):")
        );
        for nc in &fresh {
            println!("{}", line(nc));
        }
    }
    if !old.is_empty() {
        println!("\n{}", ui::blue("Configuration files still pending from before:"));
        for nc in &old {
            println!("{}", line(nc));
        }
    }
    if next == AfterConfigs::Ask && ask_run_new_config() {
        run_new_config(cli);
        return;
    }
    println!(
        "\n{}",
        ui::blue("Run `slacker new-config` to keep, overwrite, or merge them.")
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pin and the repo a package came from decide what `upgrade`/`reinstall`
    /// take, on real files: config, package lists and pkgtools records.
    #[test]
    fn pins_and_the_source_repo_decide_what_an_upgrade_takes() {
        let d = std::env::temp_dir().join(format!("slacker_pins_{}", std::process::id()));
        let w = |p: &str, t: &str| {
            let p = d.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        let list = |ids: &[&str]| {
            ids.iter().map(|i| format!("PACKAGE NAME:  {i}.txz\nPACKAGE LOCATION:  ./x\n\n")).collect::<String>()
        };
        w("adm/packages/hplip-1-x86_64-5", &format!(
            "PACKAGE NAME:     hplip-1-x86_64-5\nPACKAGE LOCATION: {}/cache/packages/testing/hplip-1-x86_64-5.txz\n",
            d.display()
        ));
        w("cache/repos/slackware/PACKAGES.TXT", &list(&["hplip-1-x86_64-4"]));
        w("cache/repos/testing/PACKAGES.TXT", &list(&["hplip-1-x86_64-6"]));
        w("etc/slacker.conf", &format!(
            "ARCH=x86_64\nCACHE_DIR={0}/cache\nSTATE_DIR={0}/state\nADM_DIR={0}/adm\nVERIFY=md5\n", d.display()
        ));
        w("etc/mirrors", "file:///nowhere/\n");
        w("etc/repos", "100 slackware mirror official\n85 testing mirror/testing subtree\n");
        let taken = |pin: &str, pattern: &str| -> Vec<String> {
            w("etc/blacklist", pin);
            let cfg = Config::load_dir(&d.join("etc")).unwrap();
            let db = PkgDb::load(&cfg).unwrap();
            let inst = system::installed_packages(&cfg.pkg_db_dir).unwrap();
            let (out, _, _) = collect_installed_targets(&cfg, &db, &inst, &[pattern.to_string()]).unwrap();
            out.iter().map(|p| format!("{}:{}", p.repo, p.id.build)).collect()
        };
        let pin = "@testing 100% hplip\n";
        assert!(taken(pin, "@slackware").is_empty()); // was: slackware:4
        assert_eq!(taken(pin, "@testing"), ["testing:6"]); // was: held by priority
        assert_eq!(taken(pin, "hplip"), ["testing:6"]); // was: held by priority
        assert_eq!(taken(pin, "slackware:hplip="), ["slackware:4"]); // the user's override
        // Without a pin priority decides, but its own repo may update it.
        assert_eq!(taken("", "hplip"), ["slackware:4"]);
        assert_eq!(taken("", "@testing"), ["testing:6"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn remove_takes_a_series_only_with_the_trailing_slash() {
        assert_eq!(series_selector("a/"), Some("a"));
        assert_eq!(series_selector("kde/"), Some("kde"));
        // a bare word stays a name
        assert_eq!(series_selector("a"), None);
        assert_eq!(series_selector("kde"), None);
        // not a series: empty, nested, an @ selector or repo:name
        assert_eq!(series_selector("/"), None);
        assert_eq!(series_selector("a/b/"), None);
        assert_eq!(series_selector("@gnome/"), None);
        assert_eq!(series_selector("slackware:a/"), None);
    }

    #[test]
    fn a_new_file_written_again_in_this_run_is_this_runs() {
        use std::path::Path;
        // (dev, inode, ctime s, ctime ns, size, mtime)
        let stamp: ConfigStamp = (1, 100, 5000, 7, 42, 4000);
        let mut before = PendingConfigs::new();
        before.insert(PathBuf::from("/etc/a.conf.new"), Some(stamp));
        before.insert(PathBuf::from("/etc/unreadable.conf.new"), None);
        let fresh = |p: &str, now| is_fresh_config(&before, Path::new(p), now);
        // not there before: this run's
        assert!(fresh("/etc/b.conf.new", Some(stamp)));
        assert!(fresh("/etc/b.conf.new", None));
        // there before and untouched: pending from before
        assert!(!fresh("/etc/a.conf.new", Some(stamp)));
        // reinstall: tar --unlink-first gives a new inode and change time, with
        // the same size and modification time (those come from the package)
        assert!(fresh("/etc/a.conf.new", Some((1, 101, 6000, 0, 42, 4000))));
        // rewritten in place: only the change time moves
        assert!(fresh("/etc/a.conf.new", Some((1, 100, 5000, 8, 42, 4000))));
        // a newer package's .new over the pending one
        assert!(fresh("/etc/a.conf.new", Some((1, 102, 6000, 0, 50, 5900))));
        // a stamp that could not be read, before or after, never makes a file new
        assert!(!fresh("/etc/a.conf.new", None));
        assert!(!fresh("/etc/unreadable.conf.new", Some(stamp)));
    }

    #[test]
    fn new_config_is_chained_only_with_someone_at_a_terminal() {
        use AfterConfigs::*;
        use NewConfigAfter as M;
        // (mode, yes, dry_run, interactive, fresh) -> what happens
        assert_eq!(after_configs(M::Ask, false, false, true, true), Ask);
        assert_eq!(after_configs(M::Run, false, false, true, true), Run);
        assert_eq!(after_configs(M::Off, false, false, true, true), Remind);
        for mode in [M::Ask, M::Run, M::Off] {
            // --yes: cron, scripts, Dockerfile RUN ... -y
            assert_eq!(after_configs(mode, true, false, true, true), Remind);
            assert_eq!(after_configs(mode, false, true, true, true), Remind);
            // no terminal: GUI, pipes, docker without -it, ssh without -t
            assert_eq!(after_configs(mode, false, false, false, true), Remind);
            // only older pending .new files
            assert_eq!(after_configs(mode, false, false, true, false), Remind);
        }
    }

    #[test]
    fn fix_pin_repo_catches_mistyped_repo() {
        let db = crate::pkgdb::PkgDb::for_test(
            Vec::new(),
            &[("slackware", 100), ("alienbob", 80), ("conraid", 70)],
            Some(100),
        );
        // mistyped repo in a pin -> corrected, name preserved
        assert_eq!(super::fix_pin_repo(&db, "conrad:vlc"), Some("conraid:vlc".into()));
        assert_eq!(super::fix_pin_repo(&db, "aleinbob:vlc"), Some("alienbob:vlc".into()));
        // valid repo -> the repo is fine (name handled elsewhere)
        assert_eq!(super::fix_pin_repo(&db, "alienbob:cvlc"), None);
        // no pin at all -> nothing to fix
        assert_eq!(super::fix_pin_repo(&db, "vlc"), None);
        // unrecognisable repo -> no suggestion
        assert_eq!(super::fix_pin_repo(&db, "zzzzzz:vlc"), None);
    }

    #[test]
    fn dep_delta_reports_added_and_removed() {
        // alt swaps qt5 for qt6, keeps ffmpeg -> +qt6 / -qt5
        let chosen = vec!["ffmpeg".to_string(), "qt5".to_string()];
        let alt = vec!["ffmpeg".to_string(), "qt6".to_string()];
        let (added, removed) = dep_delta(&chosen, &alt);
        assert_eq!(added, vec!["qt6".to_string()]);
        assert_eq!(removed, vec!["qt5".to_string()]);
        // identical lists -> no delta
        let (a2, r2) = dep_delta(&chosen, &chosen);
        assert!(a2.is_empty() && r2.is_empty());
        // alt declares no deps -> everything the chosen pulls is "removed"
        let (a3, r3) = dep_delta(&chosen, &[]);
        assert!(a3.is_empty());
        assert_eq!(r3, vec!["ffmpeg".to_string(), "qt5".to_string()]);
    }

    #[test]
    fn major_token_reads_first_numeric_component() {
        assert_eq!(major_token("74.2"), Some("74"));
        assert_eq!(major_token("3.1.4"), Some("3"));
        assert_eq!(major_token("2.40"), Some("2"));
        assert_eq!(major_token("76"), Some("76"));
        // Non-numeric (date/hash-style) versions have no major token.
        assert_eq!(major_token("20240101"), Some("20240101"));
        assert_eq!(major_token("git"), None);
    }

    #[test]
    fn major_bump_detected_across_versions() {
        // A real icu4c-style bump.
        assert_ne!(major_token("74.2"), major_token("76.1"));
        // A patch bump is NOT a major bump.
        assert_eq!(major_token("3.1.4"), major_token("3.2.0"));
    }
}
