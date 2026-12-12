use crate::command::{run_capture, Cmd};
use crate::utils::*;
use std::path::Path;

pub struct Rule {
    pub name: &'static str,
    pub priority: i32,
    pub matches: fn(&Cmd) -> bool,
    pub fix: fn(&Cmd) -> Vec<String>,
}

fn one(s: String) -> Vec<String> {
    vec![s]
}

fn git_cmd(c: &Cmd) -> bool {
    c.app() == "git"
}

// ---------- sudo ----------
fn sudo_m(c: &Cmd) -> bool {
    if c.parts.is_empty() || c.app() == "sudo" {
        return false;
    }
    let o = c.out_lower();
    [
        "permission denied", "eacces", "pkg: permission denied", "must be root", "need to be root",
        "need root", "needs to be run as root", "only root can do that", "you don't have access to the history db.",
        "authentication is required", "edspermissionerror", "you don't have write permissions",
        "use `sudo`", "sudorequirederror", "error: insufficient privileges", "you cannot perform this operation unless you are root",
        "could not open lock file", "unable to lock directory", "unable to lock the administration directory",
        "requested operation requires superuser privilege", "must be run as root", "are you root?",
        "operation not permitted",
    ]
    .iter()
    .any(|p| o.contains(p))
}
fn sudo_f(c: &Cmd) -> Vec<String> {
    if c.script.contains("&&") || c.script.contains('>') {
        one(format!("sudo sh -c \"{}\"", c.script.replace('"', "\\\"")))
    } else {
        one(format!("sudo {}", c.script))
    }
}

// ---------- cd ----------
fn cd_parent_m(c: &Cmd) -> bool {
    c.script == "cd.."
}
fn cd_parent_f(_: &Cmd) -> Vec<String> {
    one("cd ..".into())
}
fn cd_nosuch(c: &Cmd) -> bool {
    c.app() == "cd" && c.parts.len() > 1 && c.out_lower().contains("no such file or directory")
}
fn cd_mkdir_f(c: &Cmd) -> Vec<String> {
    let d = quote(&c.parts[1]);
    one(format!("mkdir -p {} && cd {}", d, d))
}
fn cd_corr_m(c: &Cmd) -> bool {
    cd_nosuch(c) && !cd_corr_f(c).is_empty()
}
fn cd_corr_f(c: &Cmd) -> Vec<String> {
    let target = c.parts[1].trim_end_matches('/').to_string();
    let mut cur = String::new();
    let mut fixed = Vec::new();
    if target.starts_with('/') {
        cur.push('/');
    }
    for comp in target.split('/').filter(|x| !x.is_empty()) {
        let base = if cur.is_empty() { ".".to_string() } else { cur.clone() };
        let p = Path::new(&base).join(comp);
        let name = if p.is_dir() || comp == ".." || comp == "." {
            comp.to_string()
        } else {
            let dirs: Vec<String> = std::fs::read_dir(&base)
                .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
                .unwrap_or_default();
            let lower: Vec<String> = dirs.iter().map(|d| d.to_lowercase()).collect();
            if let Some(i) = lower.iter().position(|d| *d == comp.to_lowercase()) {
                dirs[i].clone()
            } else if let Some(m) = get_closest(comp, &dirs) {
                m
            } else {
                return vec![];
            }
        };
        fixed.push(name.clone());
        cur = if cur.is_empty() { name } else if cur.ends_with('/') { format!("{}{}", cur, name) } else { format!("{}/{}", cur, name) };
    }
    let prefix = if target.starts_with('/') { "/" } else { "" };
    one(format!("cd {}", quote(&format!("{}{}", prefix, fixed.join("/")))))
}

// ---------- git ----------
fn git_not_cmd_m(c: &Cmd) -> bool {
    git_cmd(c) && c.output.contains(" is not a git command") && c.output.contains("The most similar command")
}
fn git_not_cmd_f(c: &Cmd) -> Vec<String> {
    let broken = c.parts.get(1).cloned().unwrap_or_default();
    let mut found = Vec::new();
    let mut on = false;
    for l in c.output.lines() {
        if l.contains("The most similar command") {
            on = true;
            continue;
        }
        if on {
            let t = l.trim();
            if !t.is_empty() {
                found.push(t.to_string());
            }
        }
    }
    found.into_iter().map(|f| replace_argument(&c.script, &broken, &f)).collect()
}
fn git_push_m(c: &Cmd) -> bool {
    git_cmd(c) && c.parts.contains(&"push".to_string()) && c.output.contains("git push --set-upstream")
}
fn git_push_f(c: &Cmd) -> Vec<String> {
    for l in c.output.lines() {
        let t = l.trim();
        if t.starts_with("git push --set-upstream") {
            return one(t.to_string());
        }
    }
    vec![]
}
fn git_add_m(c: &Cmd) -> bool {
    git_cmd(c) && c.output.contains("did not match any file(s) known to git") && !c.parts.contains(&"checkout".to_string()) && !c.parts.contains(&"add".to_string())
}
fn git_add_f(c: &Cmd) -> Vec<String> {
    if let (Some(a), Some(b)) = (c.output.find("error: pathspec '"), c.output.find("' did not match")) {
        let s = a + "error: pathspec '".len();
        if s < b {
            return one(format!("git add -- {} && {}", quote(&c.output[s..b]), c.script));
        }
    }
    vec![]
}
fn git_checkout_m(c: &Cmd) -> bool {
    git_cmd(c) && c.parts.get(1).map(|s| s == "checkout").unwrap_or(false) && c.output.contains("did not match any file(s) known to git")
}
fn git_branches() -> Vec<String> {
    run_capture("git branch -a --format='%(refname:short)' 2>/dev/null", 5)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().trim_start_matches("origin/").to_string())
        .filter(|l| !l.is_empty())
        .collect()
}
fn git_checkout_f(c: &Cmd) -> Vec<String> {
    let mut out = Vec::new();
    if let (Some(a), Some(b)) = (c.output.find("error: pathspec '"), c.output.find("' did not match")) {
        let s = a + "error: pathspec '".len();
        if s < b {
            let missing = &c.output[s..b];
            for m in close_matches(missing, &git_branches(), 3, 0.6) {
                out.push(replace_argument(&c.script, missing, &m));
            }
            out.push(format!("git branch {} && {}", quote(missing), c.script));
            out.push(c.script.replacen("checkout", "checkout -b", 1));
        }
    }
    out
}
fn git_branch_del_m(c: &Cmd) -> bool {
    git_cmd(c) && c.parts.contains(&"branch".to_string()) && c.parts.contains(&"-d".to_string()) && c.output.contains("If you are sure you want to delete it")
}
fn git_branch_del_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen(" -d ", " -D ", 1))
}
fn git_diff_m(c: &Cmd) -> bool {
    git_cmd(c) && c.parts.get(1).map(|s| s == "diff").unwrap_or(false) && !c.parts.iter().any(|p| p == "--staged" || p == "--cached")
}
fn git_diff_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("diff", "diff --staged", 1))
}
fn git_pull_m(c: &Cmd) -> bool {
    git_cmd(c) && c.parts.contains(&"pull".to_string()) && c.output.contains("set-upstream")
}
fn git_pull_f(c: &Cmd) -> Vec<String> {
    for l in c.output.lines() {
        let t = l.trim();
        if t.starts_with("git branch --set-upstream-to") {
            return one(format!("{} && {}", t, c.script));
        }
    }
    vec![]
}
fn git_amend_m(c: &Cmd) -> bool {
    git_cmd(c) && c.script.contains("commit") && !c.script.contains("--amend")
}
fn git_amend_f(c: &Cmd) -> Vec<String> {
    one(format!("{} --amend", c.script))
}
fn git_stash_m(c: &Cmd) -> bool {
    git_cmd(c) && c.output.contains("Please commit your changes or stash them before you")
}
fn git_stash_f(c: &Cmd) -> Vec<String> {
    one(format!("git stash && {}", c.script))
}
fn git_pop_m(c: &Cmd) -> bool {
    git_cmd(c) && c.parts.get(1).map(|s| s == "stash").unwrap_or(false) && c.parts.len() == 2 && false
}

// ---------- command not found ----------
fn unwrap_sudo(c: &Cmd) -> (Cmd, bool) {
    if c.app() == "sudo" && c.parts.len() > 1 {
        let rest = c.script.trim_start().strip_prefix("sudo").unwrap_or(&c.script).trim_start();
        (Cmd::new(rest, &c.output), true)
    } else {
        (c.clone(), false)
    }
}
fn no_cmd_m(c: &Cmd) -> bool {
    let (inner, had_sudo) = unwrap_sudo(c);
    let found = if had_sudo { which_sudo(inner.app()).is_some() } else { which(inner.app()).is_some() };
    if inner.parts.is_empty() || inner.app().contains('/') || found {
        return false;
    }
    let out = inner.out_lower();
    let nf = out.contains("not found")
        || (had_sudo && (out.contains("password is required") || out.is_empty()));
    nf && !no_cmd_f(c).is_empty()
}
fn no_cmd_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let exes = all_executables_with_sbin(had_sudo);
    let mut out = Vec::new();
    for m in close_matches(inner.app(), &exes, 3, 0.6) {
        let fixed = format!("{}{}", m, &inner.script[inner.app().len().min(inner.script.len())..]);
        if (m == "apt" || m == "apt-get") && inner.parts.len() >= 2 {
            let sub = &inner.parts[1];
            let ops: Vec<String> = if m == "apt" { APT_OPS } else { APT_GET_OPS }.iter().map(|s| s.to_string()).collect();
            if !ops.iter().any(|o| o == sub) {
                if let Some(best_op) = close_matches(sub, &ops, 1, 0.6).into_iter().next() {
                    let fixed2 = replace_argument(&fixed, sub, &best_op);
                    out.push(if had_sudo { format!("sudo {}", fixed2) } else { fixed2 });
                }
            }
        }
        out.push(if had_sudo { format!("sudo {}", fixed) } else { fixed });
    }
    out
}
fn apt_nf_m(c: &Cmd) -> bool {
    !c.parts.is_empty() && c.out_lower().contains("command not found") && !apt_nf_f(c).is_empty()
}
fn apt_nf_f(c: &Cmd) -> Vec<String> {
    let cnf = "/usr/lib/command-not-found";
    if !Path::new(cnf).exists() {
        return vec![];
    }
    let o = run_capture(&format!("{} --no-failure-msg {} 2>&1", cnf, quote(c.app())), 5).unwrap_or_default();
    let mut v = Vec::new();
    for l in o.lines() {
        let t = l.trim();
        if t.contains("apt install") {
            v.push(format!("{} && {}", t, c.script));
        }
    }
    v
}

// ---------- apt ----------
const APT_OPS: &[&str] = &[
    "list", "search", "show", "install", "reinstall", "remove", "autoremove", "update", "upgrade",
    "full-upgrade", "edit-sources", "satisfy", "purge", "autopurge", "clean", "autoclean", "policy",
];
const APT_GET_OPS: &[&str] = &[
    "update", "upgrade", "install", "remove", "purge", "source", "build-dep", "dist-upgrade", "dselect-upgrade",
    "clean", "autoclean", "check", "changelog", "download", "autoremove", "autopurge",
];
fn apt_inv_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    if !inner.is_app(&["apt", "apt-get", "apt-cache"]) {
        return false;
    }
    if inner.output.contains("Invalid operation") {
        return true;
    }
    // Fallback when sudo -n requires password or locale differs: check unknown subcommand directly
    if let Some(op) = inner.parts.get(1) {
        if !op.starts_with('-') {
            let ops = if inner.app() == "apt" { APT_OPS } else { APT_GET_OPS };
            return !ops.contains(&op.as_str()) && !close_matches(op, &ops.iter().map(|s| s.to_string()).collect::<Vec<_>>(), 1, 0.6).is_empty();
        }
    }
    false
}
fn apt_inv_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = inner
        .output
        .split("Invalid operation")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .map(|s| s.to_string())
        .or_else(|| inner.parts.get(1).cloned())
        .unwrap_or_default();
    let ops: Vec<String> = if inner.app() == "apt" { APT_OPS } else { APT_GET_OPS }.iter().map(|s| s.to_string()).collect();
    close_matches(&bad, &ops, 3, 0.6).into_iter().map(|m| {
        let fixed = replace_argument(&inner.script, &bad, &m);
        if had_sudo { format!("sudo {}", fixed) } else { fixed }
    }).collect()
}
fn apt_upg_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "apt" && inner.parts.get(1).map(|s| s == "upgrade").unwrap_or(false) && inner.output.contains("apt list --upgradable")
}
fn apt_upg_f(c: &Cmd) -> Vec<String> {
    let (_, had_sudo) = unwrap_sudo(c);
    one(if had_sudo { "sudo apt list --upgradable".into() } else { "apt list --upgradable".into() })
}
fn apt_nf_pkg_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.is_app(&["apt", "apt-get"]) && inner.output.contains("Unable to locate package")
}
fn apt_nf_pkg_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let pkg = inner.output.split("Unable to locate package").nth(1).map(|s| s.trim().lines().next().unwrap_or("").trim().to_string()).unwrap_or_default();
    let out = run_capture(&format!("apt-cache pkgnames 2>/dev/null"), 8).unwrap_or_default();
    let names: Vec<String> = out.lines().map(|s| s.to_string()).collect();
    close_matches(&pkg, &names, 3, 0.7).into_iter().map(|m| {
        let fixed = replace_argument(&inner.script, &pkg, &m);
        if had_sudo { format!("sudo {}", fixed) } else { fixed }
    }).collect()
}

// ---------- pip / python / cargo ----------
fn pip_m(c: &Cmd) -> bool {
    c.is_app(&["pip", "pip3"]) && c.output.contains("unknown command") && c.output.contains("maybe you meant")
}
fn pip_f(c: &Cmd) -> Vec<String> {
    let bad = c.output.split("unknown command \"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("");
    let good = c.output.split("maybe you meant \"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("");
    if bad.is_empty() || good.is_empty() { vec![] } else { one(replace_argument(&c.script, bad, good)) }
}
fn py_cmd_m(c: &Cmd) -> bool {
    c.app().ends_with(".py") && c.out_lower().contains("permission denied")
}
fn py_cmd_f(c: &Cmd) -> Vec<String> {
    one(format!("python {}", c.script))
}
fn py_exec_m(c: &Cmd) -> bool {
    c.is_app(&["python", "python3"]) && c.parts.len() > 1 && !c.parts[1].ends_with(".py") && !c.parts[1].starts_with('-') && c.out_lower().contains("can't open file")
}
fn py_exec_f(c: &Cmd) -> Vec<String> {
    one(format!("{}.py", c.script))
}
const CARGO_OPS: &[&str] = &[
    "build", "run", "test", "check", "clean", "doc", "new", "init", "add",
    "remove", "update", "install", "uninstall", "clippy", "fmt", "bench", "publish", "search",
];
fn cargo_m(c: &Cmd) -> bool {
    c.app() == "cargo" && c.output.contains("no such command")
}
fn cargo_f(c: &Cmd) -> Vec<String> {
    let bad = c.parts.get(1).cloned().unwrap_or_default();
    if let Some(good) = c.output.split("Did you mean `").nth(1).and_then(|s| s.split('`').next()).filter(|s| !s.is_empty()) {
        return one(replace_argument(&c.script, &bad, good));
    }
    let ops: Vec<String> = CARGO_OPS.iter().map(|s| s.to_string()).collect();
    close_matches(&bad, &ops, 3, 0.55)
        .into_iter()
        .map(|m| replace_argument(&c.script, &bad, &m))
        .collect()
}

// ---------- coreutils ----------
fn mkdir_p_m(c: &Cmd) -> bool {
    c.app() == "mkdir" && c.out_lower().contains("no such file or directory")
}
fn mkdir_p_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("mkdir", "mkdir -p", 1))
}
fn ls_lah_m(c: &Cmd) -> bool {
    c.parts.first().map(|s| s == "ls").unwrap_or(false) && !c.parts.iter().any(|p| p.starts_with('-') && p.contains('l') && p.contains('a'))
}
fn ls_lah_f(c: &Cmd) -> Vec<String> {
    one(format!("{} -lah", c.script))
}
fn ls_all_m(c: &Cmd) -> bool {
    c.app() == "ls" && c.output.trim().is_empty()
}
fn ls_all_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("ls", "ls -A", 1))
}
fn sl_ls_m(c: &Cmd) -> bool {
    c.script == "sl"
}
fn sl_ls_f(_: &Cmd) -> Vec<String> {
    one("ls".into())
}
fn rm_dir_m(c: &Cmd) -> bool {
    c.app() == "rm" && c.out_lower().contains("is a directory") && !c.out_lower().contains("rm -r")
}
fn rm_dir_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("rm", "rm -rf", 1))
}
fn rm_root_m(c: &Cmd) -> bool {
    c.parts.iter().any(|p| p == "rm") && c.parts.contains(&"/".to_string()) && !c.parts.contains(&"--no-preserve-root".to_string()) && c.output.contains("--no-preserve-root")
}
fn rm_root_f(c: &Cmd) -> Vec<String> {
    one(format!("{} --no-preserve-root", c.script))
}
fn cp_dir_m(c: &Cmd) -> bool {
    c.app() == "cp" && c.out_lower().contains("omitting directory")
}
fn cp_dir_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("cp", "cp -a", 1))
}
fn cat_dir_m(c: &Cmd) -> bool {
    c.app() == "cat" && c.output.starts_with("cat: ") && c.output.trim_end().ends_with("Is a directory")
}
fn cat_dir_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("cat", "ls", 1))
}
fn grep_rec_m(c: &Cmd) -> bool {
    c.app() == "grep" && c.out_lower().contains("is a directory")
}
fn grep_rec_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("grep", "grep -r", 1))
}
fn touch_m(c: &Cmd) -> bool {
    c.app() == "touch" && c.output.contains("No such file or directory")
}
fn touch_f(c: &Cmd) -> Vec<String> {
    let t = c.parts.get(1).cloned().unwrap_or_default();
    match Path::new(&t).parent().and_then(|p| p.to_str()) {
        Some(d) if !d.is_empty() => one(format!("mkdir -p {} && {}", quote(d), c.script)),
        _ => vec![],
    }
}
fn chmod_x_m(c: &Cmd) -> bool {
    c.app().starts_with("./") && c.out_lower().contains("permission denied") && Path::new(c.app()).exists()
}
fn chmod_x_f(c: &Cmd) -> Vec<String> {
    one(format!("chmod +x {} && {}", quote(&c.app()[2..]), c.script))
}
fn has_exists_m(c: &Cmd) -> bool {
    !c.parts.is_empty() && !c.app().contains('/') && c.out_lower().contains("not found") && Path::new(c.app()).is_file() && which(c.app()).is_none()
}
fn has_exists_f(c: &Cmd) -> Vec<String> {
    one(format!("./{}", c.script))
}
fn quotes_m(c: &Cmd) -> bool {
    c.parts.len() > 1 && c.script.contains('\'') && c.script.contains('"') && false
}
fn man_m(c: &Cmd) -> bool {
    c.app() == "man" && c.output.contains("No manual entry for")
}
fn man_f(c: &Cmd) -> Vec<String> {
    let a = c.parts.get(1).cloned().unwrap_or_default();
    vec![format!("{} --help", a)]
}
const SYSTEMCTL_OPS: &[&str] = &[
    "start", "stop", "restart", "reload", "enable", "disable", "status",
    "is-active", "is-enabled", "mask", "unmask", "daemon-reload", "list-units",
];
fn systemctl_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "systemctl"
        && inner.parts.len() >= 2
        && (inner.out_lower().contains("unknown operation") || inner.output.contains("Unknown command verb"))
}
fn systemctl_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let ops: Vec<String> = SYSTEMCTL_OPS.iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    // If user swapped service and subcommand (e.g. `systemctl ssh status`), swap them back first
    if inner.parts.len() >= 3 && SYSTEMCTL_OPS.contains(&inner.parts[2].as_str()) {
        let mut p = inner.parts.clone();
        p.swap(1, 2);
        let fixed = join_quoted(&p);
        out.push(if had_sudo { format!("sudo {}", fixed) } else { fixed });
    }
    if let Some(bad) = inner.parts.get(1) {
        for m in close_matches(bad, &ops, 3, 0.6) {
            let fixed = replace_argument(&inner.script, bad, &m);
            out.push(if had_sudo { format!("sudo {}", fixed) } else { fixed });
        }
    }
    out
}
fn ln_m(c: &Cmd) -> bool {
    c.app() == "ln" && c.out_lower().contains("failed to create") && c.out_lower().contains("file exists")
}
fn ln_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("ln", "ln -sf", 1))
}
fn tar_m(c: &Cmd) -> bool {
    c.app() == "tar" && c.output.contains("tar: You must specify one of the")
}
fn tar_f(c: &Cmd) -> Vec<String> {
    one(format!("{} -xvf", c.script).replace(&format!("{} -xvf", c.script), &c.script.replacen("tar ", "tar -xvf ", 1)))
}

// ---------- flatpak ----------
const FLATPAK_OPS: &[&str] = &[
    "install", "update", "upgrade", "uninstall", "search", "list", "info", "run",
    "remote-ls", "remote-add", "remote-delete", "remotes", "repair",
    "history", "override", "permission-show", "kill", "ps",
];
fn flatpak_m(c: &Cmd) -> bool {
    let (inner, _) = unwrap_sudo(c);
    inner.app() == "flatpak"
        && inner.parts.len() >= 2
        && (inner.out_lower().contains("unknown command") || inner.out_lower().contains("is not a flatpak command"))
}
fn flatpak_f(c: &Cmd) -> Vec<String> {
    let (inner, had_sudo) = unwrap_sudo(c);
    let bad = &inner.parts[1];
    let ops: Vec<String> = FLATPAK_OPS.iter().map(|s| s.to_string()).collect();
    close_matches(bad, &ops, 3, 0.6)
        .into_iter()
        .map(|m| {
            let fixed = replace_argument(&inner.script, bad, &m);
            if had_sudo { format!("sudo {}", fixed) } else { fixed }
        })
        .collect()
}

macro_rules! r {
    ($n:expr, $p:expr, $m:expr, $f:expr) => {
        Rule { name: $n, priority: $p, matches: $m, fix: $f }
    };
}

pub fn all() -> Vec<Rule> {
    let _ = (git_pop_m as fn(&Cmd) -> bool, quotes_m as fn(&Cmd) -> bool);
    let mut v = base();
    v.extend(crate::rules_a::all());
    v.extend(crate::rules_b::all());
    v.extend(crate::rules_c::all());
    v.extend(crate::rules_d::all());
    v.extend(crate::rules_distros::all());
    v
}

fn base() -> Vec<Rule> {
    vec![
        r!("sudo", 100, sudo_m, sudo_f),
        r!("cd_parent", 100, cd_parent_m, cd_parent_f),
        r!("cd_correction", 900, cd_corr_m, cd_corr_f),
        r!("cd_mkdir", 1000, cd_nosuch, cd_mkdir_f),
        r!("git_not_command", 1000, git_not_cmd_m, git_not_cmd_f),
        r!("git_push", 1000, git_push_m, git_push_f),
        r!("git_add", 900, git_add_m, git_add_f),
        r!("git_checkout", 1000, git_checkout_m, git_checkout_f),
        r!("git_branch_delete", 1000, git_branch_del_m, git_branch_del_f),
        r!("git_diff_staged", 1000, git_diff_m, git_diff_f),
        r!("git_pull", 1000, git_pull_m, git_pull_f),
        r!("git_commit_amend", 1000, git_amend_m, git_amend_f),
        r!("git_stash", 1000, git_stash_m, git_stash_f),
        r!("no_command", 3000, no_cmd_m, no_cmd_f),
        r!("apt_get", 1000, apt_nf_m, apt_nf_f),
        r!("apt_invalid_operation", 1000, apt_inv_m, apt_inv_f),
        r!("apt_list_upgradable", 1000, apt_upg_m, apt_upg_f),
        r!("apt_package_not_found", 1000, apt_nf_pkg_m, apt_nf_pkg_f),
        r!("flatpak_unknown_command", 1000, flatpak_m, flatpak_f),
        r!("pip_unknown_command", 1000, pip_m, pip_f),
        r!("python_command", 1000, py_cmd_m, py_cmd_f),
        r!("python_execute", 1000, py_exec_m, py_exec_f),
        r!("cargo_no_command", 1000, cargo_m, cargo_f),
        r!("mkdir_p", 1000, mkdir_p_m, mkdir_p_f),
        r!("ls_lah", 1000, ls_lah_m, ls_lah_f),
        r!("ls_all", 1000, ls_all_m, ls_all_f),
        r!("sl_ls", 1000, sl_ls_m, sl_ls_f),
        r!("rm_dir", 1000, rm_dir_m, rm_dir_f),
        r!("rm_root", 1000, rm_root_m, rm_root_f),
        r!("cp_omitting_directory", 1000, cp_dir_m, cp_dir_f),
        r!("cat_dir", 1000, cat_dir_m, cat_dir_f),
        r!("grep_recursive", 1000, grep_rec_m, grep_rec_f),
        r!("touch", 1000, touch_m, touch_f),
        r!("chmod_x", 1000, chmod_x_m, chmod_x_f),
        r!("has_exists_script", 1000, has_exists_m, has_exists_f),
        r!("man", 1000, man_m, man_f),
        r!("systemctl", 1000, systemctl_m, systemctl_f),
        r!("ln_s_order", 1000, ln_m, ln_f),
        r!("tar_extract", 1000, tar_m, tar_f),
    ]
}
