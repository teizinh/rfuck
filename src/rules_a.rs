use crate::command::{run_capture, Cmd};
use crate::rules::Rule;
use crate::utils::*;

macro_rules! r {
    ($n:expr, $p:expr, $m:expr, $f:expr) => {
        Rule { name: $n, priority: $p, matches: $m, fix: $f }
    };
}

fn one(s: String) -> Vec<String> {
    vec![s]
}

/// sudo_support: strip leading "sudo " for the inner command; returns (inner cmd, had_sudo).
fn unsudo(c: &Cmd) -> (Cmd, bool) {
    if c.parts.first().map(|s| s.as_str()) == Some("sudo") && c.parts.len() > 1 {
        let s = c.script.trim_start();
        let rest = s.strip_prefix("sudo").unwrap_or(s).trim_start();
        (Cmd::new(rest, &c.output), true)
    } else {
        (c.clone(), false)
    }
}
fn resudo(v: Vec<String>, sudo: bool) -> Vec<String> {
    if sudo {
        v.into_iter().map(|s| format!("sudo {}", s)).collect()
    } else {
        v
    }
}

fn replace_command(c: &Cmd, broken: &str, matched: &[String]) -> Vec<String> {
    close_matches(broken, matched, 3, 0.1)
        .iter()
        .map(|m| replace_argument(&c.script, broken, m.trim()))
        .collect()
}

// ---------- adb_unknown_command ----------
const ADB: &[&str] = &[
    "backup", "bugreport", "connect", "devices", "disable-verity", "disconnect", "enable-verity", "emu",
    "forward", "get-devpath", "get-serialno", "get-state", "install", "install-multiple", "jdwp", "keygen",
    "kill-server", "logcat", "pull", "push", "reboot", "reconnect", "restore", "reverse", "root", "run-as",
    "shell", "sideload", "start-server", "sync", "tcpip", "uninstall", "unroot", "usb", "wait-for",
];
fn adb_m(c: &Cmd) -> bool {
    c.app() == "adb" && c.output.starts_with("Android Debug Bridge version")
}
fn adb_f(c: &Cmd) -> Vec<String> {
    let cmds: Vec<String> = ADB.iter().map(|s| s.to_string()).collect();
    for (idx, arg) in c.parts.iter().skip(1).enumerate() {
        if !arg.starts_with('-') && !["-s", "-H", "-P", "-L"].contains(&c.parts[idx].as_str()) {
            return match get_closest(arg, &cmds) {
                Some(m) => one(replace_argument(&c.script, arg, &m)),
                None => vec![],
            };
        }
    }
    vec![]
}

// ---------- ag_literal ----------
fn ag_m(c: &Cmd) -> bool {
    c.app() == "ag" && c.output.ends_with("run ag with -Q\n")
}
fn ag_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("ag", "ag -Q", 1))
}

// ---------- apt_get_search ----------
fn aptsearch_m(c: &Cmd) -> bool {
    c.app() == "apt-get" && c.script.starts_with("apt-get search")
}
fn aptsearch_f(c: &Cmd) -> Vec<String> {
    one(format!("apt-cache{}", &c.script["apt-get".len()..]))
}

// ---------- aws_cli ----------
fn aws_m(c: &Cmd) -> bool {
    c.app() == "aws" && c.output.contains("usage:") && c.output.contains("maybe you meant:")
}
fn aws_f(c: &Cmd) -> Vec<String> {
    let start = "Invalid choice: '";
    let o = &c.output;
    let mistake = match o.find(start) {
        Some(i) => {
            let rest = &o[i + start.len()..];
            match rest.find("', maybe you meant:") {
                Some(j) => &rest[..j],
                None => return vec![],
            }
        }
        None => return vec![],
    };
    let mut out = vec![];
    for l in o.lines() {
        let t = l.trim_start();
        if let Some(r) = t.strip_prefix('*') {
            if r.starts_with(char::is_whitespace) {
                out.push(replace_argument(&c.script, mistake, &r[1..]));
            }
        }
    }
    out
}

// ---------- az_cli ----------
fn az_m(c: &Cmd) -> bool {
    c.app() == "az" && c.output.contains("is not in the") && c.output.contains("command group")
}
fn az_f(c: &Cmd) -> Vec<String> {
    let mut mistake = None;
    for l in c.output.lines() {
        if let Some(j) = l.find("' is not in the '") {
            if let Some(i) = l[..j].find(": '") {
                mistake = Some(l[i + 3..j].to_string());
                break;
            }
        }
    }
    let mistake = match mistake {
        Some(m) => m,
        None => return vec![],
    };
    let lines: Vec<&str> = c.output.lines().collect();
    let mut out = vec![];
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("The most similar choice to '") && l.ends_with("' is:") {
            if let Some(n) = lines.get(i + 1) {
                if n.starts_with(char::is_whitespace) {
                    out.push(replace_argument(&c.script, &mistake, n.trim_start()));
                }
            }
        }
    }
    out
}

// ---------- cd_cs ----------
fn cdcs_m(c: &Cmd) -> bool {
    c.app() == "cs"
}
fn cdcs_f(c: &Cmd) -> Vec<String> {
    one(format!("cd{}", c.script.get(2..).unwrap_or("")))
}

// ---------- conda_mistype ----------
fn conda_pairs(o: &str) -> Vec<String> {
    let mut v = vec![];
    let mut rest = o;
    while let Some(i) = rest.find("'conda ") {
        let r = &rest[i + 7..];
        match r.find('\'') {
            Some(j) => {
                v.push(r[..j].to_string());
                rest = &r[j + 1..];
            }
            None => break,
        }
    }
    v
}
fn conda_m(c: &Cmd) -> bool {
    c.app() == "conda" && c.output.contains("Did you mean 'conda")
}
fn conda_f(c: &Cmd) -> Vec<String> {
    let m = conda_pairs(&c.output);
    if m.len() < 2 {
        return vec![];
    }
    replace_command(c, &m[0], &[m[1].clone()])
}

// ---------- cp_create_destination ----------
fn cpdest_m(c: &Cmd) -> bool {
    c.is_app(&["cp", "mv"])
        && (c.output.contains("No such file or directory")
            || (c.output.starts_with("cp: directory") && c.output.trim_end().ends_with("does not exist")))
}
fn cpdest_f(c: &Cmd) -> Vec<String> {
    match c.parts.last() {
        Some(l) => one(format!("mkdir -p {} && {}", l, c.script)),
        None => vec![],
    }
}

// ---------- cpp11 ----------
fn cpp11_m(c: &Cmd) -> bool {
    c.is_app(&["g++", "clang++"])
        && (c.output.contains("This file requires compiler and library support for the ISO C++ 2011 standard.")
            || c.output.contains("-Wc++11-extensions"))
}
fn cpp11_f(c: &Cmd) -> Vec<String> {
    one(format!("{} -std=c++11", c.script))
}

// ---------- dirty_untar ----------
const TAR_EXT: &[&str] = &[
    ".tar", ".tar.Z", ".tar.bz2", ".tar.gz", ".tar.lz", ".tar.lzma", ".tar.xz", ".taz", ".tb2", ".tbz", ".tbz2",
    ".tgz", ".tlz", ".txz", ".tz",
];
fn tar_is_extract(s: &str) -> bool {
    if s.contains("--extract") {
        return true;
    }
    let w: Vec<&str> = s.split_whitespace().collect();
    w.len() > 1 && w[1].contains('x')
}
fn tar_file(parts: &[String]) -> Option<(String, String)> {
    for c in parts {
        for e in TAR_EXT {
            if c.ends_with(e) {
                return Some((c.clone(), c[..c.len() - e.len()].to_string()));
            }
        }
    }
    None
}
fn untar_m(c: &Cmd) -> bool {
    c.app() == "tar" && !c.script.contains("-C") && tar_is_extract(&c.script) && tar_file(&c.parts).is_some()
}
fn untar_f(c: &Cmd) -> Vec<String> {
    match tar_file(&c.parts) {
        Some((_, d)) => {
            let d = quote(&d);
            one(format!("mkdir -p {} && {} -C {}", d, c.script, d))
        }
        None => vec![],
    }
}

// ---------- dirty_unzip ----------
fn zip_file(c: &Cmd) -> Option<String> {
    for p in c.parts.iter().skip(1) {
        if !p.starts_with('-') {
            return Some(if p.ends_with(".zip") { p.clone() } else { format!("{}.zip", p) });
        }
    }
    None
}
fn is_bad_zip(f: &str) -> bool {
    if !std::path::Path::new(f).is_file() {
        return false;
    }
    match run_capture(&format!("unzip -Z1 {}", quote(f)), 5) {
        Some(o) => o.lines().filter(|l| !l.trim().is_empty()).count() > 1,
        None => false,
    }
}
fn unzip_m(c: &Cmd) -> bool {
    if c.app() != "unzip" || c.script.contains("-d") {
        return false;
    }
    zip_file(c).map(|f| is_bad_zip(&f)).unwrap_or(false)
}
fn unzip_f(c: &Cmd) -> Vec<String> {
    match zip_file(c) {
        Some(f) => one(format!("{} -d {}", c.script, quote(&f[..f.len() - 4]))),
        None => vec![],
    }
}

// ---------- docker_image_being_used_by_container ----------
fn dimg_m(c: &Cmd) -> bool {
    c.app() == "docker" && c.output.contains("image is being used by running container")
}
fn dimg_f(c: &Cmd) -> Vec<String> {
    let id = c.output.trim().split(' ').last().unwrap_or("");
    one(format!("docker container rm -f {} && {}", id, c.script))
}

// ---------- docker_login ----------
fn dlogin_m(c: &Cmd) -> bool {
    c.app() == "docker" && c.output.contains("access denied") && c.output.contains("may require 'docker login'")
}
fn dlogin_f(c: &Cmd) -> Vec<String> {
    one(format!("docker login && {}", c.script))
}

// ---------- docker_not_command ----------
fn dnc_m(c: &Cmd) -> bool {
    let (i, _) = unsudo(c);
    i.app() == "docker" && (i.output.contains("is not a docker command") || i.output.contains("Usage:\tdocker"))
}
fn docker_parse(lines: &[&str], starts: &str) -> Vec<String> {
    lines
        .iter()
        .skip_while(|l| !l.starts_with(starts))
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .map(|l| l.trim().split(' ').next().unwrap_or("").to_string())
        .collect()
}
fn docker_commands() -> Vec<String> {
    let o = run_capture("docker", 5).unwrap_or_default();
    let lines: Vec<&str> = o.lines().collect();
    let mut v = if lines.contains(&"Management Commands:") {
        docker_parse(&lines, "Management Commands:")
    } else {
        vec![]
    };
    v.extend(docker_parse(&lines, "Commands:"));
    v
}
fn dnc_f(c: &Cmd) -> Vec<String> {
    let (i, s) = unsudo(c);
    if i.output.contains("Usage:") && i.parts.len() > 1 {
        let lines: Vec<&str> = i.output.split('\n').collect();
        let sub = docker_parse(&lines, "Commands:");
        return match i.parts.get(2) {
            Some(b) => resudo(replace_command(&i, b, &sub), s),
            None => vec![],
        };
    }
    let key = "docker: '";
    let wrong = i.output.find(key).and_then(|p| {
        let r = &i.output[p + key.len()..];
        let e = r.find('\'')?;
        if r[e..].starts_with("' is not a docker command") {
            Some(r[..e].to_string())
        } else {
            None
        }
    });
    match wrong {
        Some(w) => resudo(replace_command(&i, &w, &docker_commands()), s),
        None => vec![],
    }
}

// ---------- dry ----------
fn dry_m(c: &Cmd) -> bool {
    c.parts.len() >= 2 && c.parts[0] == c.parts[1]
}
fn dry_f(c: &Cmd) -> Vec<String> {
    one(c.parts[1..].join(" "))
}

// ---------- fix_alt_space ----------
fn alt_m(c: &Cmd) -> bool {
    let (i, _) = unsudo(c);
    i.out_lower().contains("command not found") && i.script.contains('\u{a0}')
}
fn alt_f(c: &Cmd) -> Vec<String> {
    let (i, s) = unsudo(c);
    resudo(one(i.script.replace('\u{a0}', " ")), s)
}

// ---------- fix_file ----------
#[derive(Clone, Copy)]
enum T {
    L(&'static str),
    F,
    N,
    C,
}
use T::*;
type Pat = (bool, &'static [T]);
const PATS: &[Pat] = &[
    (true, &[L("    at "), F, L(":"), N, L(":"), C]),
    (true, &[L("   "), F, L(":"), N, L(":"), C]),
    (true, &[L("  File \""), F, L("\", line "), N]),
    (true, &[L("awk: "), F, L(":"), N, L(":")]),
    (true, &[L("fatal: bad config file line "), N, L(" in "), F]),
    (true, &[L("llc: "), F, L(":"), N, L(":"), C, L(":")]),
    (true, &[L("lua: "), F, L(":"), N, L(":")]),
    (true, &[F, L(" (line "), N, L("):")]),
    (true, &[F, L(": line "), N, L(": ")]),
    (true, &[F, L(":"), N, L(":"), C]),
    (true, &[F, L(":"), N, L(":")]),
    (false, &[L("at "), F, L(" line "), N]),
];
fn digits(s: &[char]) -> usize {
    s.iter().take_while(|c| c.is_ascii_digit()).count()
}
fn pm(p: &[T], s: &[char], f: &mut Vec<String>) -> bool {
    match p.first() {
        None => true,
        Some(L(l)) => {
            let lc: Vec<char> = l.chars().collect();
            s.starts_with(&lc) && pm(&p[1..], &s[lc.len()..], f)
        }
        Some(N) | Some(C) => {
            let d = digits(s);
            if d == 0 {
                return false;
            }
            f.push(s[..d].iter().collect());
            if pm(&p[1..], &s[d..], f) {
                true
            } else {
                f.pop();
                false
            }
        }
        Some(F) => {
            let max = s.iter().take_while(|c| **c != ':').count();
            for n in (1..=max).rev() {
                f.push(s[..n].iter().collect());
                if pm(&p[1..], &s[n..], f) {
                    return true;
                }
                f.pop();
            }
            false
        }
    }
}
fn fix_search(output: &str) -> Option<(String, String)> {
    for (anch, p) in PATS {
        for line in output.lines() {
            let chars: Vec<char> = line.chars().collect();
            let starts: Vec<usize> = if *anch { vec![0] } else { (0..chars.len()).collect() };
            for st in starts {
                let mut f = vec![];
                if pm(p, &chars[st..], &mut f) && f.len() >= 2 && std::path::Path::new(&f[0]).is_file() {
                    return Some((f[0].clone(), f[1].clone()));
                }
            }
        }
    }
    None
}
fn fixfile_m(c: &Cmd) -> bool {
    std::env::var("EDITOR").is_ok() && fix_search(&c.output).is_some()
}
fn fixfile_f(c: &Cmd) -> Vec<String> {
    let ed = std::env::var("EDITOR").unwrap_or_default();
    match fix_search(&c.output) {
        Some((f, l)) => one(format!("{} {} +{} && {}", ed, f, l, c.script)),
        None => vec![],
    }
}

// ---------- gem_unknown_command ----------
fn gem_m(c: &Cmd) -> bool {
    c.app() == "gem"
        && c.output.contains("ERROR:  While executing gem ... (Gem::CommandLineError)")
        && c.output.contains("Unknown command")
}
fn gem_f(c: &Cmd) -> Vec<String> {
    let key = "Unknown command ";
    let unk = match c.output.lines().find_map(|l| l.find(key).map(|i| l[i + key.len()..].to_string())) {
        Some(u) => u,
        None => return vec![],
    };
    let o = run_capture("gem help commands", 10).unwrap_or_default();
    let all: Vec<String> = o
        .lines()
        .filter(|l| l.starts_with("    "))
        .map(|l| l.trim().split(' ').next().unwrap_or("").to_string())
        .collect();
    replace_command(c, &unk, &all)
}

pub fn all() -> Vec<Rule> {
    vec![
        r!("adb_unknown_command", 1000, adb_m, adb_f),
        r!("ag_literal", 1000, ag_m, ag_f),
        r!("apt_get_search", 1000, aptsearch_m, aptsearch_f),
        r!("aws_cli", 1000, aws_m, aws_f),
        r!("az_cli", 1000, az_m, az_f),
        r!("cd_cs", 900, cdcs_m, cdcs_f),
        r!("conda_mistype", 1000, conda_m, conda_f),
        r!("cp_create_destination", 1000, cpdest_m, cpdest_f),
        r!("cpp11", 1000, cpp11_m, cpp11_f),
        r!("dirty_untar", 1000, untar_m, untar_f),
        r!("dirty_unzip", 1000, unzip_m, unzip_f),
        r!("docker_image_being_used_by_container", 1000, dimg_m, dimg_f),
        r!("docker_login", 1000, dlogin_m, dlogin_f),
        r!("docker_not_command", 1000, dnc_m, dnc_f),
        r!("dry", 900, dry_m, dry_f),
        r!("fix_alt_space", 1000, alt_m, alt_f),
        r!("fix_file", 1000, fixfile_m, fixfile_f),
        r!("gem_unknown_command", 1000, gem_m, gem_f),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn t_dry() {
        let c = Cmd::new("cd cd foo", "");
        assert!((dry_m(&c)));
        assert_eq!(dry_f(&c), vec!["cd foo"]);
    }
    #[test]
    fn t_cs() {
        let c = Cmd::new("cs /etc/", "cs: command not found");
        assert!(cdcs_m(&c));
        assert_eq!(cdcs_f(&c), vec!["cd /etc/"]);
    }
    #[test]
    fn t_untar() {
        let c = Cmd::new("tar xvf foo.tar", "");
        assert!(untar_m(&c));
        assert_eq!(untar_f(&c), vec!["mkdir -p foo && tar xvf foo.tar -C foo"]);
        assert!(!untar_m(&Cmd::new("tar xvf foo.tar -C bar", "")));
    }
    #[test]
    fn t_aws() {
        let o = "usage: aws [options]\naws: error: argument command: Invalid choice, valid choices are:\n\nInvalid choice: 'dynamdb', maybe you meant:\n\n  * dynamodb\n  * dynamodbstreams\n";
        let c = Cmd::new("aws dynamdb scan", o);
        assert!(aws_m(&c));
        assert_eq!(aws_f(&c), vec!["aws dynamodb scan", "aws dynamodbstreams scan"]);
    }
    #[test]
    fn t_misc() {
        assert_eq!(dimg_f(&Cmd::new("docker image rm foo", "Error: image is being used by running container 3a4b")), vec!["docker container rm -f 3a4b && docker image rm foo"]);
        let c = Cmd::new("sudo cs x", "");
        assert!(cdcs_m(&unsudo(&c).0));
        let (f, l) = ("/etc/passwd", "3");
        let o = format!("  File \"{}\", line {}", f, l);
        assert_eq!(fix_search(&o), Some((f.into(), l.into())));
    }
}
