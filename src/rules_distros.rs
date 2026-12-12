use crate::command::Cmd;
use crate::rules::Rule;
use crate::utils::{close_matches, replace_argument};

fn one(s: String) -> Vec<String> {
    vec![s]
}

fn unwrap_sudo(c: &Cmd) -> (Cmd, bool) {
    if c.app() == "sudo" && c.parts.len() > 1 {
        let rest = c.script.strip_prefix("sudo").unwrap_or(&c.script).trim_start();
        (Cmd::new(rest, &c.output), true)
    } else {
        (c.clone(), false)
    }
}

fn with_sudo(had_sudo: bool, s: String) -> String {
    if had_sudo { format!("sudo {}", s) } else { s }
}

// ---------- Arch Linux (pacman, yay, paru) ----------
const ARCH_OPS: &[&str] = &[
    "-S", "-Syu", "-Syyu", "-Su", "-Ss", "-Si", "-Sc", "-Scc",
    "-R", "-Rs", "-Rns", "-Q", "-Qs", "-Qi", "-Ql", "-Qo", "-U",
];

fn arch_flags_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    let out = inner.out_lower();
    inner.is_app(&["pacman", "yay", "paru"])
        && inner.parts.len() >= 2
        && (out.contains("invalid option") || out.contains("no operation specified"))
}

fn arch_flags_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = &inner.parts[1];
    let ops: Vec<String> = ARCH_OPS.iter().map(|s| s.to_string()).collect();
    let mut matches = close_matches(bad, &ops, 3, 0.55);
    // Common lowercase flag fixes like `-syu` -> `-Syu`, `-ss` -> `-Ss`, `-rns` -> `-Rns`
    let upper_fix = if bad.starts_with('-') && bad.len() >= 2 {
        let mut chars: Vec<char> = bad.chars().collect();
        chars[1] = chars[1].to_ascii_uppercase();
        let candidate: String = chars.into_iter().collect();
        if ARCH_OPS.contains(&candidate.as_str()) { Some(candidate) } else { None }
    } else {
        None
    };
    if let Some(uf) = upper_fix {
        matches.retain(|m| m != &uf);
        matches.insert(0, uf);
    }
    let keep_sudo = had_sudo && inner.app() == "pacman";
    matches
        .into_iter()
        .map(|m| with_sudo(keep_sudo, replace_argument(&inner.script, bad, &m)))
        .collect()
}

fn arch_aur_nosudo_m(c: &Cmd) -> bool {
    let (inner, had_sudo) = unwrap_sudo(c);
    had_sudo
        && inner.is_app(&["yay", "paru"])
        && (inner.out_lower().contains("as root") || inner.out_lower().contains("root"))
}

fn arch_aur_nosudo_f(c: &Cmd) -> Vec<String> {
    let (inner, _) = unwrap_sudo(c);
    one(inner.script)
}

fn pacman_sudo_m(c: &Cmd) -> bool {
    c.app() == "pacman" && c.out_lower().contains("unless you are root")
}

fn pacman_sudo_f(c: &Cmd) -> Vec<String> {
    one(format!("sudo {}", c.script))
}

// ---------- Gentoo (emerge, eselect) ----------
const EMERGE_OPTS: &[&str] = &[
    "--sync", "--ask", "--update", "--deep", "--newuse", "--depclean",
    "--unmerge", "--oneshot", "--verbose", "--pretend", "--search", "--info",
];

fn emerge_sudo_m(c: &Cmd) -> bool {
    c.app() == "emerge" && c.out_lower().contains("superuser access is required")
}

fn emerge_sudo_f(c: &Cmd) -> Vec<String> {
    one(format!("sudo {}", c.script))
}

fn emerge_opt_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "emerge" && inner.out_lower().contains("no such option:")
}

fn emerge_opt_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = inner
        .output
        .split("no such option:")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .unwrap_or("")
        .to_string();
    let ops: Vec<String> = EMERGE_OPTS.iter().map(|s| s.to_string()).collect();
    close_matches(&bad, &ops, 3, 0.55)
        .into_iter()
        .map(|m| with_sudo(had_sudo, replace_argument(&inner.script, &bad, &m)))
        .collect()
}

const ESELECT_MODS: &[&str] = &[
    "profile", "kernel", "python", "ruby", "java-vm", "locale", "editor", "pager", "opengl", "wine", "rust",
];

fn eselect_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "eselect" && inner.output.contains("Can't load module")
}

fn eselect_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = inner.parts.get(1).cloned().unwrap_or_default();
    let ops: Vec<String> = ESELECT_MODS.iter().map(|s| s.to_string()).collect();
    close_matches(&bad, &ops, 3, 0.55)
        .into_iter()
        .map(|m| with_sudo(had_sudo, replace_argument(&inner.script, &bad, &m)))
        .collect()
}

// ---------- Fedora / RHEL (dnf) ----------
const DNF_OPS: &[&str] = &[
    "install", "upgrade", "update", "remove", "autoremove", "search",
    "info", "list", "clean", "check-update", "reinstall", "provides", "history", "group",
];

fn dnf_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "dnf" && inner.parts.len() >= 2 && inner.output.contains("No such command:")
}

fn dnf_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = &inner.parts[1];
    let ops: Vec<String> = DNF_OPS.iter().map(|s| s.to_string()).collect();
    close_matches(bad, &ops, 3, 0.55)
        .into_iter()
        .map(|m| with_sudo(had_sudo, replace_argument(&inner.script, bad, &m)))
        .collect()
}

fn dnf_sudo_m(c: &Cmd) -> bool {
    c.app() == "dnf" && c.out_lower().contains("superuser privileges")
}

fn dnf_sudo_f(c: &Cmd) -> Vec<String> {
    one(format!("sudo {}", c.script))
}

// ---------- openSUSE (zypper) ----------
const ZYPPER_OPS: &[&str] = &[
    "install", "remove", "update", "upgrade", "dup", "dist-upgrade",
    "search", "info", "refresh", "clean", "repos", "packages",
];

fn zypper_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "zypper" && inner.parts.len() >= 2 && inner.output.contains("Unknown command")
}

fn zypper_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = &inner.parts[1];
    let ops: Vec<String> = ZYPPER_OPS.iter().map(|s| s.to_string()).collect();
    close_matches(bad, &ops, 3, 0.55)
        .into_iter()
        .map(|m| with_sudo(had_sudo, replace_argument(&inner.script, bad, &m)))
        .collect()
}

fn zypper_sudo_m(c: &Cmd) -> bool {
    c.app() == "zypper" && c.out_lower().contains("root privileges are required")
}

fn zypper_sudo_f(c: &Cmd) -> Vec<String> {
    one(format!("sudo {}", c.script))
}

// ---------- Alpine (apk) ----------
const APK_OPS: &[&str] = &[
    "add", "del", "update", "upgrade", "fix", "search", "info", "list", "cache", "policy", "verify",
];

fn apk_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "apk" && inner.parts.len() >= 2 && inner.output.contains("is not an apk command")
}

fn apk_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = &inner.parts[1];
    let ops: Vec<String> = APK_OPS.iter().map(|s| s.to_string()).collect();
    close_matches(bad, &ops, 3, 0.55)
        .into_iter()
        .map(|m| with_sudo(had_sudo, replace_argument(&inner.script, bad, &m)))
        .collect()
}

fn apk_sudo_m(c: &Cmd) -> bool {
    c.app() == "apk" && (c.out_lower().contains("permission denied") || c.out_lower().contains("unable to lock database"))
}

fn apk_sudo_f(c: &Cmd) -> Vec<String> {
    one(format!("sudo {}", c.script))
}

// ---------- Void Linux (xbps) ----------
fn xbps_sudo_m(c: &Cmd) -> bool {
    c.is_app(&["xbps-install", "xbps-remove"]) && c.out_lower().contains("permission denied")
}

fn xbps_sudo_f(c: &Cmd) -> Vec<String> {
    one(format!("sudo {}", c.script))
}

macro_rules! r {
    ($n:expr, $p:expr, $m:expr, $f:expr) => {
        Rule { name: $n, priority: $p, matches: $m, fix: $f }
    };
}

pub fn all() -> Vec<Rule> {
    vec![
        r!("arch_pkg_flags", 950, arch_flags_m, arch_flags_f),
        r!("arch_aur_no_sudo", 900, arch_aur_nosudo_m, arch_aur_nosudo_f),
        r!("pacman_needs_sudo", 900, pacman_sudo_m, pacman_sudo_f),
        r!("emerge_needs_sudo", 900, emerge_sudo_m, emerge_sudo_f),
        r!("emerge_invalid_option", 950, emerge_opt_m, emerge_opt_f),
        r!("eselect_module", 950, eselect_m, eselect_f),
        r!("dnf_unknown_command", 950, dnf_m, dnf_f),
        r!("dnf_needs_sudo", 900, dnf_sudo_m, dnf_sudo_f),
        r!("zypper_unknown_command", 950, zypper_m, zypper_f),
        r!("zypper_needs_sudo", 900, zypper_sudo_m, zypper_sudo_f),
        r!("apk_unknown_command", 950, apk_m, apk_f),
        r!("apk_needs_sudo", 900, apk_sudo_m, apk_sudo_f),
        r!("xbps_needs_sudo", 900, xbps_sudo_m, xbps_sudo_f),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(m: fn(&Cmd) -> bool, f: fn(&Cmd) -> Vec<String>, s: &str, o: &str) -> Option<String> {
        let c = Cmd::new(s, o);
        if m(&c) { f(&c).into_iter().next() } else { None }
    }

    #[test]
    fn t_arch() {
        assert_eq!(
            fx(arch_flags_m, arch_flags_f, "sudo pacman -syu", "error: invalid option '-y'"),
            Some("sudo pacman -Syu".into())
        );
        assert_eq!(
            fx(arch_flags_m, arch_flags_f, "yay -Suy", "error: invalid option '-u'"),
            Some("yay -Syu".into())
        );
        assert_eq!(
            fx(arch_aur_nosudo_m, arch_aur_nosudo_f, "sudo paru -Syu", "error: running paru as root is not allowed"),
            Some("paru -Syu".into())
        );
        assert_eq!(
            fx(pacman_sudo_m, pacman_sudo_f, "pacman -S neovim", "error: you cannot perform this operation unless you are root."),
            Some("sudo pacman -S neovim".into())
        );
    }

    #[test]
    fn t_gentoo_fedora_suse_alpine() {
        assert_eq!(
            fx(emerge_sudo_m, emerge_sudo_f, "emerge -av neovim", "emerge: superuser access is required"),
            Some("sudo emerge -av neovim".into())
        );
        assert_eq!(
            fx(emerge_opt_m, emerge_opt_f, "sudo emerge --sycn", "emerge: error: no such option: --sycn"),
            Some("sudo emerge --sync".into())
        );
        assert_eq!(
            fx(eselect_m, eselect_f, "eselect profle list", "!!! Error: Can't load module profle"),
            Some("eselect profile list".into())
        );
        assert_eq!(
            fx(dnf_m, dnf_f, "sudo dnf upgraade", "No such command: upgraade"),
            Some("sudo dnf upgrade".into())
        );
        assert_eq!(
            fx(zypper_m, zypper_f, "sudo zypper upgraade", "Unknown command 'upgraade'"),
            Some("sudo zypper upgrade".into())
        );
        assert_eq!(
            fx(apk_m, apk_f, "apk ad curl", "ERROR: 'ad' is not an apk command"),
            Some("apk add curl".into())
        );
    }
}
