//! Every flatpak command slacker-flatpak runs, in one place. The ones that
//! change an installation (update, uninstall) never get -y or
//! --noninteractive: flatpak asks, and the user answers in the window.

/// Which installation a command looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Inst {
    System,
    User,
}

impl Inst {
    pub fn flag(self) -> &'static str {
        match self {
            Inst::System => "--system",
            Inst::User => "--user",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Inst::System => "system",
            Inst::User => "user",
        }
    }

    /// How the window names the installation. "system" alone could be read
    /// as the Slackware system; these say it is Flatpak's.
    pub fn words(self) -> &'static str {
        match self {
            Inst::System => "system-wide Flatpak",
            Inst::User => "your user's Flatpak",
        }
    }

    pub fn from_label(s: &str) -> Option<Inst> {
        match s {
            "system" => Some(Inst::System),
            "user" => Some(Inst::User),
            _ => None,
        }
    }
}

/// The columns asked of `flatpak list`, in this order. parse::list reads them
/// back in the same order.
pub const LIST_COLUMNS: &str = "application,name,version,branch,arch,installation,origin,size,active,runtime,options";

/// The columns asked of `flatpak remotes`.
pub const REMOTE_COLUMNS: &str = "name,title,url,priority,options";

pub fn version() -> Vec<String> {
    args(&["--version"])
}

pub fn installations() -> Vec<String> {
    args(&["--installations"])
}

pub fn list_apps() -> Vec<String> {
    args(&["list", "--app", &format!("--columns={LIST_COLUMNS}")])
}

pub fn list_runtimes() -> Vec<String> {
    args(&["list", "--runtime", &format!("--columns={LIST_COLUMNS}")])
}

/// `flatpak remotes --show-disabled`: without it a disabled remote is not
/// listed at all.
pub fn remotes() -> Vec<String> {
    args(&["remotes", "--show-disabled", &format!("--columns={REMOTE_COLUMNS}")])
}

/// `flatpak remote-modify --user|--system --enable|--disable REMOTE`. Only
/// this switch; nothing else about the remote is changed.
pub fn remote_enable(inst: Inst, remote: &str, enable: bool) -> Result<Vec<String>, String> {
    valid_remote(remote)?;
    Ok(args(&["remote-modify", inst.flag(), if enable { "--enable" } else { "--disable" }, remote]))
}

/// `flatpak remote-add --user|--system --if-not-exists NAME FILE`, FILE an
/// https .flatpakrepo (it carries the URL and the key). flatpak asks nothing
/// here, so the caller asks first. Never --no-gpg-verify.
pub fn remote_add(inst: Inst, name: &str, repo_file: &str) -> Result<Vec<String>, String> {
    valid_remote(name)?;
    let ok = repo_file
        .strip_prefix("https://")
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && repo_file.ends_with(".flatpakrepo")
        && repo_file.bytes().all(|b| b.is_ascii_graphic());
    if !ok {
        return Err(format!("not an https .flatpakrepo address: {repo_file:?}"));
    }
    Ok(args(&["remote-add", inst.flag(), "--if-not-exists", name, repo_file]))
}

/// `flatpak update --appstream --user|--system REMOTE`: downloads the
/// remote's catalog (names, icons), which remote-add does not. Installs
/// nothing.
pub fn update_appstream(inst: Inst, remote: &str) -> Result<Vec<String>, String> {
    valid_remote(remote)?;
    Ok(args(&["update", "--appstream", inst.flag(), remote]))
}

/// `flatpak remote-delete --user|--system NAME`. Never --force: when
/// something is still installed from it, flatpak lists it and asks [y/n]
/// whether to remove that too, so this runs in the transaction window.
pub fn remote_delete(inst: Inst, name: &str) -> Result<Vec<String>, String> {
    valid_remote(name)?;
    Ok(args(&["remote-delete", inst.flag(), name]))
}

/// `flatpak install --reinstall --user|--system REMOTE ID//BRANCH`: removes
/// and installs it again from its remote; flatpak lists it and asks.
pub fn reinstall(inst: Inst, remote: &str, id: &str, branch: &str) -> Result<Vec<String>, String> {
    valid_remote(remote)?;
    Ok(args(&["install", "--reinstall", inst.flag(), remote, &app_ref(id, branch)?]))
}

/// `flatpak info --show-permissions --user|--system ID//BRANCH`.
pub fn permissions(inst: Inst, id: &str, branch: &str) -> Result<Vec<String>, String> {
    Ok(args(&["info", "--show-permissions", inst.flag(), &app_ref(id, branch)?]))
}

/// `flatpak info --user|--system ID//BRANCH`.
pub fn info(inst: Inst, id: &str, branch: &str) -> Result<Vec<String>, String> {
    Ok(args(&["info", inst.flag(), &app_ref(id, branch)?]))
}

/// The columns asked of `flatpak remote-ls --updates`.
pub const UPDATE_COLUMNS: &str = "application,name,version,branch,arch,origin,download-size";

/// `flatpak remote-ls --updates --user|--system REMOTE`. One remote at a
/// time: a remote that cannot be reached then hides only its own updates.
pub fn check_updates(inst: Inst, remote: &str) -> Result<Vec<String>, String> {
    valid_remote(remote)?;
    Ok(args(&["remote-ls", "--updates", inst.flag(), &format!("--columns={UPDATE_COLUMNS}"), remote]))
}

/// `flatpak update --user|--system`: everything in one installation.
pub fn update(inst: Inst) -> Vec<String> {
    args(&["update", inst.flag()])
}

/// `flatpak update --user|--system ID//BRANCH`: one application or runtime
/// (flatpak adds what it needs and lists everything before asking).
pub fn update_one(inst: Inst, id: &str, branch: &str) -> Result<Vec<String>, String> {
    Ok(args(&["update", inst.flag(), &app_ref(id, branch)?]))
}

/// `flatpak uninstall --user|--system ID//BRANCH`. The application's data in
/// ~/.var/app stays (no --delete-data).
pub fn uninstall(inst: Inst, id: &str, branch: &str) -> Result<Vec<String>, String> {
    Ok(args(&["uninstall", inst.flag(), &app_ref(id, branch)?]))
}

/// `flatpak uninstall --unused --user|--system`.
pub fn uninstall_unused(inst: Inst) -> Vec<String> {
    args(&["uninstall", "--unused", inst.flag()])
}

/// `flatpak uninstall --delete-data` with no ref: flatpak finds the data in
/// ~/.var/app that no installed application owns and asks about each one
/// ([y/n]) before deleting it, with what the permission store holds for it.
/// No --user or --system on purpose: flatpak then checks ownership against
/// every installation, so the data of an application installed system-wide
/// is never taken for unused.
pub fn delete_unused_data() -> Vec<String> {
    args(&["uninstall", "--delete-data"])
}

/// `flatpak --default-arch`, for finding the appstream icons.
pub fn default_arch() -> Vec<String> {
    args(&["--default-arch"])
}

/// `flatpak remote-info --user|--system --show-metadata REMOTE ID//BRANCH`:
/// what an application asks for, before it is installed.
pub fn remote_info(inst: Inst, remote: &str, id: &str, branch: &str) -> Result<Vec<String>, String> {
    valid_remote(remote)?;
    Ok(args(&["remote-info", inst.flag(), "--show-metadata", remote, &app_ref(id, branch)?]))
}

/// `flatpak install --user|--system REMOTE ID//BRANCH`. flatpak lists what
/// it will install (runtimes too) and asks.
pub fn install(inst: Inst, remote: &str, id: &str, branch: &str) -> Result<Vec<String>, String> {
    valid_remote(remote)?;
    Ok(args(&["install", inst.flag(), remote, &app_ref(id, branch)?]))
}

/// `flatpak run --user|--system --branch=BRANCH ID`: starts an installed
/// application from the installation it is in.
pub fn run_app(inst: Inst, id: &str, branch: &str) -> Result<Vec<String>, String> {
    valid_id(id)?;
    valid_branch(branch)?;
    Ok(args(&["run", inst.flag(), &format!("--branch={branch}"), id]))
}

/// `flatpak pin --user|--system`: which runtimes are kept on purpose.
/// `flatpak ps --columns=application`: the applications running now, one
/// line per instance. Reads only.
pub fn running() -> Vec<String> {
    args(&["ps", "--columns=application"])
}

pub fn pins(inst: Inst) -> Vec<String> {
    args(&["pin", inst.flag()])
}

/// `flatpak repair --user|--system --dry-run`: checks every installed ref
/// and changes nothing.
pub fn repair_check(inst: Inst) -> Vec<String> {
    args(&["repair", inst.flag(), "--dry-run"])
}

/// `flatpak repair --user|--system`: deletes what is damaged and downloads
/// it again. It asks nothing. The GUI runs only --user (after its own
/// dialog); without root, flatpak turns --system into --dry-run, so that
/// one is only shown, for a terminal.
pub fn repair(inst: Inst) -> Vec<String> {
    args(&["repair", inst.flag()])
}

/// The command line as it would be typed, for display.
pub fn display(argv: &[String]) -> String {
    let mut s = String::from("flatpak");
    for a in argv {
        s.push(' ');
        s.push_str(a);
    }
    s
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// `ID//BRANCH`, after checking both. The values come from flatpak's own
/// output, but they still pass the same check before going back to it.
fn app_ref(id: &str, branch: &str) -> Result<String, String> {
    valid_id(id)?;
    valid_branch(branch)?;
    Ok(format!("{id}//{branch}"))
}

/// A flatpak application ID: at least three dot-separated parts of
/// [A-Za-z0-9_-], none empty, the first character not a digit or '-'.
pub fn valid_id(id: &str) -> Result<(), String> {
    let bad = || Err(format!("not a flatpak application ID: {id:?}"));
    if id.is_empty() || id.len() > 255 || id.starts_with('-') {
        return bad();
    }
    let parts: Vec<&str> = id.split('.').collect();
    if parts.len() < 3 {
        return bad();
    }
    for p in parts {
        let Some(first) = p.chars().next() else { return bad() };
        if first.is_ascii_digit() || first == '-' {
            return bad();
        }
        if !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return bad();
        }
    }
    Ok(())
}

/// A remote name: [A-Za-z0-9_.-], not empty, not starting with '-' or '.'.
pub fn valid_remote(r: &str) -> Result<(), String> {
    if r.is_empty()
        || r.starts_with('-')
        || r.starts_with('.')
        || !r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    {
        return Err(format!("not a flatpak remote name: {r:?}"));
    }
    Ok(())
}

/// A branch: [A-Za-z0-9_.-], not empty, not starting with '-'.
pub fn valid_branch(b: &str) -> Result<(), String> {
    if b.is_empty()
        || b.starts_with('-')
        || !b.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    {
        return Err(format!("not a flatpak branch: {b:?}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_read_only_and_exact() {
        assert_eq!(display(&list_apps()), format!("flatpak list --app --columns={LIST_COLUMNS}"));
        assert_eq!(display(&remotes()), format!("flatpak remotes --show-disabled --columns={REMOTE_COLUMNS}"));
        assert_eq!(
            display(&remote_enable(Inst::System, "flathub", false).unwrap()),
            "flatpak remote-modify --system --disable flathub"
        );
        assert_eq!(
            display(&remote_enable(Inst::User, "sober", true).unwrap()),
            "flatpak remote-modify --user --enable sober"
        );
        assert!(remote_enable(Inst::User, "--url=x", true).is_err());
        assert_eq!(
            permissions(Inst::User, "org.vinegarhq.Sober", "stable").unwrap(),
            vec!["info", "--show-permissions", "--user", "org.vinegarhq.Sober//stable"]
        );
        assert_eq!(
            info(Inst::System, "org.gnome.Platform", "51").unwrap(),
            vec!["info", "--system", "org.gnome.Platform//51"]
        );
    }

    #[test]
    fn ids_and_branches_are_checked() {
        for ok in ["org.vinegarhq.Sober", "com.obsproject.Studio", "org.freedesktop.Platform.GL.nvidia-595-99-02", "dev.zed.Zed-Preview"] {
            assert!(valid_id(ok).is_ok(), "{ok}");
        }
        for bad in ["", "sober", "org.sober", "-org.a.b", "org..a", "org.a.b c", "org.a.b;rm", "org.1a.b", "org.a.b/x", "--user"] {
            assert!(valid_id(bad).is_err(), "{bad}");
        }
        for ok in ["stable", "24.08", "26.08-extra", "24.08extra", "master", "3.22"] {
            assert!(valid_branch(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-x", "a b", "a/b", "a//b"] {
            assert!(valid_branch(bad).is_err(), "{bad}");
        }
        assert!(permissions(Inst::User, "--system", "stable").is_err());
        for ok in ["flathub", "sober", "breezydesktop-origin", "flathub-beta"] {
            assert!(valid_remote(ok).is_ok(), "{ok}");
        }
        for bad in ["", "-x", "--system", ".hidden", "a b", "a/b"] {
            assert!(valid_remote(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn remotes_are_added_only_from_https_repo_files() {
        assert_eq!(
            display(&remote_add(Inst::User, "flathub", "https://dl.flathub.org/repo/flathub.flatpakrepo").unwrap()),
            "flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo"
        );
        for bad in [
            "http://dl.flathub.org/repo/flathub.flatpakrepo",
            "file:///tmp/x.flatpakrepo",
            "https://",
            "https:///x.flatpakrepo",
            "https://example.org/repo",
            "https://example.org/a b.flatpakrepo",
            "--no-gpg-verify",
        ] {
            assert!(remote_add(Inst::User, "x", bad).is_err(), "{bad}");
        }
        assert!(remote_add(Inst::User, "--no-gpg-verify", "https://example.org/x.flatpakrepo").is_err());
        let a = remote_add(Inst::System, "GeForceNOW", "https://example.org/g.flatpakrepo").unwrap();
        assert!(!a.iter().any(|x| x == "--no-gpg-verify" || x == "-y" || x == "--noninteractive"));
        assert_eq!(display(&update_appstream(Inst::User, "GeForceNOW").unwrap()), "flatpak update --appstream --user GeForceNOW");
        assert!(update_appstream(Inst::User, "-x").is_err());
        assert_eq!(display(&remote_delete(Inst::User, "GeForceNOW").unwrap()), "flatpak remote-delete --user GeForceNOW");
        assert!(remote_delete(Inst::User, "--force").is_err());
        assert_eq!(
            display(&reinstall(Inst::System, "flathub", "com.valvesoftware.Steam", "stable").unwrap()),
            "flatpak install --reinstall --system flathub com.valvesoftware.Steam//stable"
        );
        assert!(reinstall(Inst::User, "flathub", "--x", "stable").is_err());
    }

    #[test]
    fn unused_data_is_left_to_flatpak_to_find_and_ask_about() {
        let a = delete_unused_data();
        assert_eq!(display(&a), "flatpak uninstall --delete-data");
        // No installation flag (see delete_unused_data), no ref, nothing answered.
        for forbidden in ["--user", "--system", "-y", "--assumeyes", "--noninteractive"] {
            assert!(!a.iter().any(|x| x == forbidden), "{forbidden}");
        }
    }

    #[test]
    fn run_and_install_commands() {
        assert_eq!(
            display(&run_app(Inst::System, "org.gnome.baobab", "stable").unwrap()),
            "flatpak run --system --branch=stable org.gnome.baobab"
        );
        assert!(run_app(Inst::User, "--command=sh", "stable").is_err());
        assert_eq!(display(&pins(Inst::System)), "flatpak pin --system");
        assert_eq!(display(&repair_check(Inst::User)), "flatpak repair --user --dry-run");
        assert!(repair_check(Inst::System).iter().any(|a| a == "--dry-run"));
        assert_eq!(display(&repair(Inst::User)), "flatpak repair --user");
        assert_eq!(display(&running()), "flatpak ps --columns=application");
        assert!(run_app(Inst::User, "org.gnome.baobab", "-x").is_err());
        assert_eq!(
            display(&install(Inst::User, "flathub", "org.gnome.baobab", "stable").unwrap()),
            "flatpak install --user flathub org.gnome.baobab//stable"
        );
        assert_eq!(
            display(&remote_info(Inst::System, "flathub", "org.gnome.baobab", "stable").unwrap()),
            "flatpak remote-info --system --show-metadata flathub org.gnome.baobab//stable"
        );
        assert!(install(Inst::User, "-x", "org.gnome.baobab", "stable").is_err());
        assert!(install(Inst::User, "flathub", "baobab", "stable").is_err());
    }

    #[test]
    fn changes_never_answer_for_the_user() {
        let all = [
            install(Inst::User, "flathub", "org.gnome.baobab", "stable").unwrap(),
            reinstall(Inst::User, "flathub", "org.gnome.baobab", "stable").unwrap(),
            remote_delete(Inst::User, "flathub").unwrap(),
            update(Inst::User),
            update(Inst::System),
            uninstall(Inst::User, "org.vinegarhq.Sober", "stable").unwrap(),
            uninstall_unused(Inst::System),
            repair(Inst::User),
        ];
        for a in &all {
            for forbidden in ["-y", "--assumeyes", "--noninteractive", "--delete-data", "--no-gpg-verify", "--force"] {
                assert!(!a.iter().any(|x| x == forbidden), "{forbidden} in {a:?}");
            }
        }
        assert_eq!(display(&update(Inst::System)), "flatpak update --system");
        assert_eq!(
            display(&uninstall(Inst::User, "org.vinegarhq.Sober", "stable").unwrap()),
            "flatpak uninstall --user org.vinegarhq.Sober//stable"
        );
        assert_eq!(
            check_updates(Inst::User, "flathub").unwrap(),
            vec!["remote-ls", "--updates", "--user", &format!("--columns={UPDATE_COLUMNS}"), "flathub"]
        );
        assert!(check_updates(Inst::User, "--system").is_err());
    }
}
