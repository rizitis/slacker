//! The Gaming view's lists and its read-only checks. Nothing here runs
//! flatpak or changes anything; window.rs shows these and builds the commands
//! from commands.rs.
//!
//! Game launchers on Flathub bring their 32-bit libraries as Flatpak runtime
//! extensions (Compat.i386, GL32), not from the host, so the Slackware system
//! needs no multilib for them.

use std::path::Path;

/// A remote the Gaming view can add for the user.
pub struct GameRemote {
    pub name: &'static str,
    pub title: &'static str,
    pub what: &'static str,
    /// The remote's .flatpakrepo file (it carries the URL and the key).
    pub repo_file: &'static str,
    /// The project's own page with its instructions.
    pub site: &'static str,
    /// Its tag on the page: whether it is needed.
    pub need: &'static str,
}

pub const REMOTES: &[GameRemote] = &[
    GameRemote {
        name: "flathub",
        title: "Flathub",
        what: "Steam, Lutris, Heroic, Bottles and the rest, and the runtimes they all need.",
        repo_file: "https://dl.flathub.org/repo/flathub.flatpakrepo",
        site: "https://flathub.org/setup",
        need: "needed",
    },
    GameRemote {
        name: "flathub-beta",
        title: "Flathub Beta",
        what: "Beta versions of Flathub applications, for testing. Not needed to play.",
        repo_file: "https://flathub.org/beta-repo/flathub-beta.flatpakrepo",
        site: "https://discourse.flathub.org/t/how-to-use-flathub-beta/2111",
        need: "optional",
    },
    GameRemote {
        name: "GeForceNOW",
        title: "GeForce NOW (NVIDIA)",
        what: "NVIDIA's own remote for its cloud gaming app. The app's runtime comes from Flathub.",
        repo_file: "https://international.download.nvidia.com/GFNLinux/flatpak/geforcenow.flatpakrepo",
        site: "https://www.nvidia.com/en-us/geforce-now/download/",
        need: "only for GeForce NOW",
    },
];

/// A launcher plays games; a tool is an add-on for the launchers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Launcher,
    Tool,
}

/// An application the Gaming view offers.
pub struct GameApp {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    /// When to pick it.
    pub pick: &'static str,
    pub remote: &'static str,
    /// Used when the remote has no appstream entry for it (GeForce NOW).
    pub branch: &'static str,
    pub kind: Kind,
    /// Runs Windows games through Wine or Proton, which needs the 32-bit GL
    /// extension.
    pub wine: bool,
    /// Runs games on this computer, so the Vulkan layers can apply to it.
    /// Tools do not, and GeForce NOW only shows a video stream.
    pub layers: bool,
}

pub const APPS: &[GameApp] = &[
    GameApp {
        id: "com.valvesoftware.Steam",
        name: "Steam",
        what: "Steam with Proton for Windows games. Flathub's package, not Valve's own.",
        pick: "Start here if you have a Steam library.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Launcher,
        wine: true,
        layers: true,
    },
    GameApp {
        id: "com.heroicgameslauncher.hgl",
        name: "Heroic Games Launcher",
        what: "Epic, GOG and Amazon games.",
        pick: "Start here if your games are on those stores.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Launcher,
        wine: true,
        layers: true,
    },
    GameApp {
        id: "net.lutris.Lutris",
        name: "Lutris",
        what: "Games from many stores and installers in one library.",
        pick: "Pick it if your games are spread over several stores.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Launcher,
        wine: true,
        layers: true,
    },
    GameApp {
        id: "com.usebottles.bottles",
        name: "Bottles",
        what: "Windows programs and games with Wine, each in its own bottle.",
        pick: "Pick it for a Windows game that no store above has.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Launcher,
        wine: true,
        layers: true,
    },
    GameApp {
        id: "com.vysp3r.ProtonPlus",
        name: "ProtonPlus",
        what: "Installs and updates Proton-GE, Wine-GE, DXVK and VKD3D for the launchers.",
        pick: "Not needed to play.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Tool,
        wine: false,
        layers: false,
    },
    GameApp {
        id: "net.davidotek.pupgui2",
        name: "ProtonUp-Qt",
        what: "Installs Proton-GE and other compatibility tools for Steam, Lutris and Heroic.",
        pick: "Not needed to play.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Tool,
        wine: false,
        layers: false,
    },
    GameApp {
        id: "com.github.Matoking.protontricks",
        name: "Protontricks",
        what: "Runs Winetricks in a Steam game's Proton prefix, for the extra Windows libraries some games need.",
        pick: "Not needed to play. Steam libraries outside Steam's own folder need a filesystem permission (Flatseal).",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Tool,
        wine: false,
        layers: false,
    },
    GameApp {
        id: "com.github.tchx84.Flatseal",
        name: "Flatseal",
        what: "Shows and changes the permissions of installed Flatpak applications.",
        pick: "Not needed to play. Use it to give Steam or Protontricks a game library on another disk.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Tool,
        wine: false,
        layers: false,
    },
    GameApp {
        id: "org.libretro.RetroArch",
        name: "RetroArch",
        what: "Front end for emulators of older consoles.",
        pick: "Pick it for old console games you own.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Launcher,
        wine: false,
        layers: true,
    },
    GameApp {
        id: "org.prismlauncher.PrismLauncher",
        name: "Prism Launcher",
        what: "Minecraft, with several separate installations.",
        pick: "Pick it for Minecraft Java Edition.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Launcher,
        wine: false,
        layers: true,
    },
    GameApp {
        id: "org.vinegarhq.Sober",
        name: "Sober",
        what: "Roblox.",
        pick: "Pick it for Roblox.",
        remote: "flathub",
        branch: "stable",
        kind: Kind::Launcher,
        wine: false,
        layers: true,
    },
    GameApp {
        id: "com.nvidia.geforcenow",
        name: "GeForce NOW",
        what: "NVIDIA's cloud gaming app: the games run on NVIDIA's servers.",
        pick: "Needs a GeForce NOW account and its remote.",
        remote: "GeForceNOW",
        branch: "master",
        kind: Kind::Launcher,
        wine: false,
        layers: false,
    },
];

/// Vulkan layers, one per org.freedesktop.Platform branch.
pub const LAYERS: &[(&str, &str, &str)] = &[
    (
        "org.freedesktop.Platform.VulkanLayer.MangoHud",
        "MangoHud",
        "On-screen FPS, frame times, CPU and GPU load. Steam: MANGOHUD=1 %command% in a game's launch options.",
    ),
    (
        "org.freedesktop.Platform.VulkanLayer.gamescope",
        "gamescope",
        "Valve's micro-compositor: scaling, frame limit, HDR. Steam: gamescope -- %command%.",
    ),
    (
        "org.freedesktop.Platform.VulkanLayer.vkBasalt",
        "vkBasalt",
        "Post-processing: sharpening (CAS), FXAA, SMAA. Steam: ENABLE_VKBASALT=1 %command% in a game's launch options.",
    ),
];

/// The runtime the layers extend.
pub const PLATFORM: &str = "org.freedesktop.Platform";

/// The branch of the NVIDIA GL extensions on Flathub.
pub const NVIDIA_GL_BRANCH: &str = "1.4";

/// The branches of the Vulkan layers an application or runtime takes, from
/// its metadata file: the `[Extension org.freedesktop.Platform.VulkanLayer]`
/// group's `versions` (a ;-list) or `version`, else its own branch (see
/// flatpak-metadata(5)). None when it has no such extension point.
pub fn layer_branches(metadata: &str, own_branch: &str) -> Option<Vec<String>> {
    let want = format!("[Extension {PLATFORM}.VulkanLayer]");
    let mut inside = false;
    let (mut version, mut versions) = (None, None);
    let mut found = false;
    for line in metadata.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == want;
            found |= inside;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "version" => version = Some(v.trim().to_string()),
                "versions" => versions = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }
    if !found {
        return None;
    }
    let list: Vec<String> = match (versions, version) {
        (Some(vs), _) => vs.split(';').map(str::trim).filter(|b| !b.is_empty()).map(String::from).collect(),
        (None, Some(v)) if !v.is_empty() => vec![v],
        _ => vec![own_branch.to_string()],
    };
    Some(list)
}

/// Where Flathub stands for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteState {
    Missing,
    Disabled,
    Ready,
}

/// What the Next step box needs to know.
pub struct State {
    pub flathub: RemoteState,
    /// A launcher (not a tool) installed, in either installation.
    pub launcher: bool,
    /// A launcher that runs Windows games through Wine or Proton.
    pub wine: bool,
    /// With the NVIDIA driver loaded: whether its GL and GL32 extensions are
    /// installed.
    pub nvidia: Option<(bool, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    AddFlathub,
    EnableFlathub,
    InstallLauncher,
    NvidiaGl,
    NvidiaGl32,
    Ready,
}

/// The one thing to do next, in this order. Only what is needed to play;
/// the optional rows never come up here.
pub fn next_step(s: &State) -> Step {
    match s.flathub {
        RemoteState::Missing => return Step::AddFlathub,
        RemoteState::Disabled => return Step::EnableFlathub,
        RemoteState::Ready => {}
    }
    if !s.launcher {
        return Step::InstallLauncher;
    }
    match s.nvidia {
        Some((false, _)) => Step::NvidiaGl,
        Some((true, false)) if s.wine => Step::NvidiaGl32,
        _ => Step::Ready,
    }
}

/// The NVIDIA kernel module's version, e.g. "580.126.09", if it is loaded.
pub fn nvidia_version() -> Option<String> {
    let v = std::fs::read_to_string("/sys/module/nvidia/version").ok()?;
    let v = v.trim();
    nvidia_suffix(v).map(|_| v.to_string())
}

/// "580.126.09" → "nvidia-580-126-09", the end of the GL extension's ID.
/// Only digits and dots, two or three parts; anything else is not trusted.
pub fn nvidia_suffix(version: &str) -> Option<String> {
    let parts: Vec<&str> = version.split('.').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some(format!("nvidia-{}", parts.join("-")))
}

/// The two GL extensions for a driver: (64-bit, 32-bit).
pub fn nvidia_extensions(version: &str) -> Option<(String, String)> {
    let s = nvidia_suffix(version)?;
    Some((format!("{PLATFORM}.GL.{s}"), format!("{PLATFORM}.GL32.{s}")))
}

/// What a device node is like for this user: /dev/uinput (Steam Input makes
/// its virtual controllers there) or /dev/ntsync (Wine and Proton use it).
#[derive(Debug, PartialEq, Eq)]
pub enum DevNode {
    Missing,
    NotWritable,
    Writable,
}

pub fn uinput() -> DevNode {
    dev_node_at(Path::new("/dev/uinput"))
}

/// NT synchronization in the kernel (CONFIG_NTSYNC, Linux 6.14 and later).
/// Wine and Proton use it when the device is there; the Steam Flatpak sees it
/// without any permission of its own. On Slackware it is a module that is not
/// loaded by itself.
pub fn ntsync() -> DevNode {
    dev_node_at(Path::new("/dev/ntsync"))
}

fn dev_node_at(p: &Path) -> DevNode {
    if !p.exists() {
        return DevNode::Missing;
    }
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()) else { return DevNode::NotWritable };
    // access(2) only looks; nothing is opened.
    if unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0 {
        DevNode::Writable
    } else {
        DevNode::NotWritable
    }
}

/// Where udev rules files live; /etc first (it overrides the others).
const UDEV_RULE_DIRS: &[&str] = &["/etc/udev/rules.d", "/lib/udev/rules.d", "/usr/lib/udev/rules.d"];

/// Whether Valve's controller rules (steam-devices) are installed: a rules
/// file named *steam-input* or one that names Valve's USB vendor id (28de).
/// Without them hidraw stays root's, so Steam Input cannot use PlayStation
/// and Switch controllers fully. Xbox controllers (xpad) and uinput get the
/// logged-in user's access from elogind's own uaccess rules.
pub fn valve_controller_rules() -> bool {
    valve_rules_in(UDEV_RULE_DIRS.iter().map(Path::new))
}

fn valve_rules_in<'a>(dirs: impl Iterator<Item = &'a Path>) -> bool {
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if !name.ends_with(".rules") {
                continue;
            }
            if name.contains("steam-input") {
                return true;
            }
            // Rules files are small; a broken or unreadable one is skipped.
            if let Ok(text) = std::fs::read_to_string(e.path()) {
                if text.lines().any(|l| !l.trim_start().starts_with('#') && l.to_lowercase().contains("\"28de\"")) {
                    return true;
                }
            }
        }
    }
    false
}

/// vm.max_map_count, if it can be read.
pub fn max_map_count() -> Option<u64> {
    std::fs::read_to_string("/proc/sys/vm/max_map_count").ok()?.trim().parse().ok()
}

/// The value several distributions now set by default; some games crash
/// below it.
pub const MAP_COUNT_WANT: u64 = 1_048_576;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;

    #[test]
    fn the_lists_pass_the_same_checks_as_everything_else() {
        for r in REMOTES {
            assert!(commands::valid_remote(r.name).is_ok(), "{}", r.name);
            assert!(commands::remote_add(commands::Inst::User, r.name, r.repo_file).is_ok(), "{}", r.repo_file);
            assert!(r.site.starts_with("https://"));
        }
        for a in APPS {
            assert!(commands::valid_id(a.id).is_ok(), "{}", a.id);
            assert!(commands::valid_branch(a.branch).is_ok());
            assert!(REMOTES.iter().any(|r| r.name == a.remote), "{} from an unknown remote", a.id);
            // A tool is never the thing that makes the page say "ready".
            assert!(!(a.kind == Kind::Tool && a.wine), "{}", a.id);
            assert!(!(a.kind == Kind::Tool && a.layers), "{}", a.id);
        }
        assert!(APPS.iter().any(|a| a.kind == Kind::Launcher && a.wine));
        assert!(!APPS.iter().any(|a| a.id == "com.nvidia.geforcenow" && a.layers));
        for (id, _, _) in LAYERS {
            assert!(commands::valid_id(id).is_ok(), "{id}");
            assert!(id.starts_with(&format!("{PLATFORM}.VulkanLayer.")));
        }
    }

    #[test]
    fn nvidia_versions_become_extension_ids() {
        assert_eq!(nvidia_suffix("580.126.09").as_deref(), Some("nvidia-580-126-09"));
        assert_eq!(nvidia_suffix("535.98").as_deref(), Some("nvidia-535-98"));
        for bad in ["", "580", "580.", ".1.2", "580.1.2.3", "580.a.1", "580-1-2", "580.1.2\n", "../x"] {
            assert_eq!(nvidia_suffix(bad), None, "{bad:?}");
        }
        let (gl, gl32) = nvidia_extensions("590.48.01").unwrap();
        assert_eq!(gl, "org.freedesktop.Platform.GL.nvidia-590-48-01");
        assert_eq!(gl32, "org.freedesktop.Platform.GL32.nvidia-590-48-01");
        assert!(commands::valid_id(&gl).is_ok() && commands::valid_id(&gl32).is_ok());
        assert!(commands::valid_branch(NVIDIA_GL_BRANCH).is_ok());
    }

    #[test]
    fn layer_branches_come_from_the_extension_point() {
        let fd = "[Runtime]\nname=org.freedesktop.Platform\n\n[Extension org.freedesktop.Platform.VulkanLayer]\n\
                  directory=lib/extensions/vulkan\nsubdirectories=true\nversion=24.08\n\n[Extension org.freedesktop.Platform.GL]\nversion=1.4\n";
        assert_eq!(layer_branches(fd, "24.08"), Some(vec!["24.08".to_string()]));
        let gnome = "[Runtime]\nname=org.gnome.Platform\n[Extension org.freedesktop.Platform.VulkanLayer]\nversions=25.08;25.08-extra\n";
        assert_eq!(layer_branches(gnome, "49"), Some(vec!["25.08".to_string(), "25.08-extra".to_string()]));
        // No version key: the runtime's own branch (flatpak-metadata(5)).
        let bare = "[Extension org.freedesktop.Platform.VulkanLayer]\ndirectory=x\n";
        assert_eq!(layer_branches(bare, "24.08"), Some(vec!["24.08".to_string()]));
        // The GL group's version is not taken for the layers.
        assert_eq!(layer_branches("[Extension org.freedesktop.Platform.GL]\nversion=1.4\n", "24.08"), None);
        assert_eq!(layer_branches("", "24.08"), None);
    }

    /// `flatpak info --show-metadata` on r-tz's system (2026-12-03): GNOME
    /// writes "key = value", KDE 6.10 "key=value".
    #[test]
    fn layer_branches_from_real_runtimes() {
        let gnome51 = "[Runtime]\nname=org.gnome.Platform\n\n[Extension org.freedesktop.Platform.VulkanLayer]\n\
                       version = 26.08\ndirectory = lib/extensions/vulkan\nsubdirectories = true\n\
                       no-autodownload = true\nmerge-dirs = share/vulkan/implicit_layer.d;share/vulkan/explicit_layer.d;\n";
        assert_eq!(layer_branches(gnome51, "51"), Some(vec!["26.08".to_string()]));
        let kde610 = "[Runtime]\nname=org.kde.Platform\n\n[Extension org.freedesktop.Platform.VulkanLayer]\n\
                      version=25.08\ndirectory=lib/extensions/vulkan\n";
        assert_eq!(layer_branches(kde610, "6.10"), Some(vec!["25.08".to_string()]));
    }

    #[test]
    fn the_next_step_is_only_what_is_needed() {
        let mut s = State { flathub: RemoteState::Missing, launcher: false, wine: false, nvidia: Some((false, false)) };
        assert_eq!(next_step(&s), Step::AddFlathub);
        s.flathub = RemoteState::Disabled;
        assert_eq!(next_step(&s), Step::EnableFlathub);
        s.flathub = RemoteState::Ready;
        assert_eq!(next_step(&s), Step::InstallLauncher);
        s.launcher = true;
        assert_eq!(next_step(&s), Step::NvidiaGl);
        s.nvidia = Some((true, false));
        // GL32 only matters for Wine and Proton.
        assert_eq!(next_step(&s), Step::Ready);
        s.wine = true;
        assert_eq!(next_step(&s), Step::NvidiaGl32);
        s.nvidia = Some((true, true));
        assert_eq!(next_step(&s), Step::Ready);
        s.nvidia = None;
        assert_eq!(next_step(&s), Step::Ready);
    }

    #[test]
    fn valve_rules_found_by_name_or_vendor() {
        let base = std::env::temp_dir().join(format!("sf-rules-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("70-uaccess.rules"), "SUBSYSTEM==\"input\", TAG+=\"uaccess\"\n# 28de in a comment\n").unwrap();
        assert!(!valve_rules_in([a.as_path(), b.as_path(), Path::new("/nonexistent")].into_iter()));
        std::fs::write(b.join("99-pads.rules"), "KERNEL==\"hidraw*\", ATTRS{idVendor}==\"28de\", TAG+=\"uaccess\"\n").unwrap();
        assert!(valve_rules_in([a.as_path(), b.as_path()].into_iter()));
        std::fs::remove_file(b.join("99-pads.rules")).unwrap();
        std::fs::write(b.join("60-steam-input.rules"), "").unwrap();
        assert!(valve_rules_in([a.as_path(), b.as_path()].into_iter()));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn dev_node_states() {
        assert_eq!(dev_node_at(Path::new("/nonexistent/uinput")), DevNode::Missing);
        let dir = std::env::temp_dir().join(format!("sf-uinput-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("uinput");
        std::fs::write(&f, b"").unwrap();
        assert_eq!(dev_node_at(&f), DevNode::Writable);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
