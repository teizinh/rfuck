use crate::command::Cmd;
use crate::utils::{all_executables_with_sbin, join_quoted, smart_score, split_script, which, which_sudo};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;

const KNOWN_SUBCOMMANDS: &[(&str, &[&str])] = &[
    ("apt", &["list", "search", "show", "install", "reinstall", "remove", "autoremove", "update", "upgrade", "full-upgrade", "purge", "clean", "policy"]),
    ("apt-get", &["update", "upgrade", "install", "remove", "purge", "dist-upgrade", "autoremove", "clean"]),
    ("flatpak", &["install", "update", "upgrade", "uninstall", "search", "list", "info", "run", "repair", "history", "kill", "ps"]),
    ("git", &["status", "add", "commit", "push", "pull", "checkout", "switch", "branch", "merge", "rebase", "log", "diff", "stash", "clone", "fetch", "reset"]),
    ("cargo", &["build", "run", "test", "check", "clean", "doc", "new", "init", "add", "remove", "update", "install", "clippy", "fmt"]),
    ("systemctl", &["start", "stop", "restart", "reload", "enable", "disable", "status", "is-active", "is-enabled", "daemon-reload", "list-units"]),
    ("docker", &["ps", "run", "exec", "build", "pull", "push", "images", "logs", "stop", "start", "rm", "rmi", "compose"]),
    ("dnf", &["install", "upgrade", "update", "remove", "autoremove", "search", "info", "list", "clean", "check-update", "reinstall"]),
    ("zypper", &["install", "remove", "update", "upgrade", "dup", "dist-upgrade", "search", "info", "refresh", "clean"]),
    ("apk", &["add", "del", "update", "upgrade", "fix", "search", "info", "list", "cache"]),
    ("eselect", &["profile", "kernel", "python", "ruby", "java-vm", "locale", "editor", "pager", "opengl", "wine", "rust"]),
];

pub struct Brain {
    path: Option<PathBuf>,
    scripts: HashMap<(String, String), u32>,
    tokens: HashMap<(String, String), u32>,
    freq: HashMap<String, u32>,
}

fn brain_file_path() -> Option<PathBuf> {
    let base = env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var("HOME").ok().map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("rfuck").join("brain.tsv"))
}

fn clean_field(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

impl Brain {
    pub fn load() -> Self {
        Self::load_from(brain_file_path())
    }

    pub fn load_from(path: Option<PathBuf>) -> Self {
        let mut b = Self {
            path,
            scripts: HashMap::new(),
            tokens: HashMap::new(),
            freq: HashMap::new(),
        };
        if let Some(ref p) = b.path {
            if let Ok(content) = fs::read_to_string(p) {
                for line in content.lines() {
                    let cols: Vec<&str> = line.split('\t').collect();
                    match cols.as_slice() {
                        ["S", bad, good, cnt] => {
                            if let Ok(n) = cnt.parse::<u32>() {
                                b.scripts.insert((bad.to_string(), good.to_string()), n);
                            }
                        }
                        ["T", bad, good, cnt] => {
                            if let Ok(n) = cnt.parse::<u32>() {
                                b.tokens.insert((bad.to_string(), good.to_string()), n);
                            }
                        }
                        ["F", tok, cnt] => {
                            if let Ok(n) = cnt.parse::<u32>() {
                                b.freq.insert(tok.to_string(), n);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        b.seed_from_history();
        b
    }

    fn seed_from_history(&mut self) {
        let home = match env::var("HOME") {
            Ok(h) => h,
            Err(_) => return,
        };
        for hist in [".bash_history", ".zsh_history"] {
            let p = PathBuf::from(&home).join(hist);
            if let Ok(raw) = fs::read_to_string(p) {
                for line in raw.lines().rev().take(400) {
                    let cmd = line.split(';').next_back().unwrap_or(line).trim();
                    let parts = split_script(cmd);
                    let app = match parts.first() {
                        Some(a) if a == "sudo" => parts.get(1),
                        Some(a) => Some(a),
                        None => None,
                    };
                    if let Some(a) = app {
                        if !a.is_empty() && !a.contains('/') {
                            *self.freq.entry(a.clone()).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
    }

    pub fn save(&self) {
        let Some(ref p) = self.path else { return };
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut out = String::new();
        for ((bad, good), cnt) in &self.scripts {
            out.push_str(&format!("S\t{}\t{}\t{}\n", clean_field(bad), clean_field(good), cnt));
        }
        for ((bad, good), cnt) in &self.tokens {
            out.push_str(&format!("T\t{}\t{}\t{}\n", clean_field(bad), clean_field(good), cnt));
        }
        for (tok, cnt) in &self.freq {
            out.push_str(&format!("F\t{}\t{}\n", clean_field(tok), cnt));
        }
        let _ = fs::write(p, out);
    }

    /// Reinforces full-script and token-level mappings whenever the user runs a suggestion.
    pub fn learn(&mut self, bad_script: &str, good_script: &str) {
        if bad_script.trim().is_empty() || good_script.trim().is_empty() || bad_script == good_script {
            return;
        }
        *self.scripts.entry((bad_script.to_string(), good_script.to_string())).or_insert(0) += 1;

        let bad_parts = split_script(bad_script);
        let good_parts = split_script(good_script);
        if bad_parts.len() == good_parts.len() {
            for (b, g) in bad_parts.iter().zip(good_parts.iter()) {
                if b != g && !b.starts_with('-') && !g.starts_with('-') {
                    *self.tokens.entry((b.clone(), g.clone())).or_insert(0) += 1;
                }
            }
        }
        if let Some(app) = good_parts.first().map(|s| if s == "sudo" { good_parts.get(1).unwrap_or(s) } else { s }) {
            *self.freq.entry(app.clone()).or_insert(0) += 2;
        }
        self.save();
    }

    fn best_token_match(&self, bad: &str, pool: &[&str], min_score: f64) -> Option<(String, f64)> {
        // Check direct learned token first
        let mut best_learned: Option<(String, u32)> = None;
        for ((b, g), cnt) in &self.tokens {
            if b == bad && pool.contains(&g.as_str()) {
                if best_learned.as_ref().map(|(_, c)| *cnt > *c).unwrap_or(true) {
                    best_learned = Some((g.clone(), *cnt));
                }
            }
        }
        if let Some((g, _)) = best_learned {
            return Some((g, 1.0));
        }

        let mut best: Option<(String, f64)> = None;
        for &cand in pool {
            let mut sc = smart_score(bad, cand);
            if let Some(&f) = self.freq.get(cand) {
                sc += (f as f64).ln_1p() * 0.015;
            }
            if sc >= min_score && best.as_ref().map(|(_, bs)| sc > *bs).unwrap_or(true) {
                best = Some((cand.to_string(), sc));
            }
        }
        best
    }

    fn best_app_match(&self, bad: &str, had_sudo: bool) -> Option<String> {
        let exec_exists = |s: &str| if had_sudo { which_sudo(s).is_some() } else { which(s).is_some() };
        if exec_exists(bad) {
            return Some(bad.to_string());
        }
        let mut best_learned: Option<(String, u32)> = None;
        for ((b, g), cnt) in &self.tokens {
            if b == bad && exec_exists(g) {
                if best_learned.as_ref().map(|(_, c)| *cnt > *c).unwrap_or(true) {
                    best_learned = Some((g.clone(), *cnt));
                }
            }
        }
        if let Some((g, _)) = best_learned {
            return Some(g);
        }

        let execs = all_executables_with_sbin(had_sudo);
        let mut best: Option<(String, f64)> = None;
        for cand in execs {
            if cand.len() < 2 {
                continue;
            }
            let mut sc = smart_score(bad, cand);
            if let Some(&f) = self.freq.get(cand) {
                sc += (f as f64).ln_1p() * 0.025;
            }
            if sc >= 0.52 && best.as_ref().map(|(_, bs)| sc > *bs).unwrap_or(true) {
                best = Some((cand.clone(), sc));
            }
        }
        best.map(|(s, _)| s)
    }

    /// Generates adaptive candidates for heavy typos or previously learned commands.
    pub fn suggest(&self, cmd: &Cmd) -> Vec<(i32, String)> {
        let mut out: Vec<(i32, String)> = Vec::new();

        // 1. Exact script recall from memory
        let mut exact: Vec<(&String, u32)> = self
            .scripts
            .iter()
            .filter(|((b, _), _)| b == &cmd.script)
            .map(|((_, g), c)| (g, *c))
            .collect();
        exact.sort_by(|a, b| b.1.cmp(&a.1));
        for (g, cnt) in exact.into_iter().take(2) {
            out.push((100 - (cnt.min(50) as i32), g.clone()));
        }

        // 2. Multi-token heavy-typo repair (e.g. `sudo aptt upppgrrradee`, `gtii stts`)
        if cmd.parts.is_empty() {
            return out;
        }
        let had_sudo = cmd.parts.first().map(|s| s == "sudo").unwrap_or(false);
        let offset = if had_sudo { 1 } else { 0 };
        let Some(bad_app) = cmd.parts.get(offset) else {
            return out;
        };
        if bad_app.contains('/') {
            return out;
        }

        if let Some(good_app) = self.best_app_match(bad_app, had_sudo) {
            let mut fixed_parts = cmd.parts.clone();
            fixed_parts[offset] = good_app.clone();

            if let Some(bad_sub) = cmd.parts.get(offset + 1) {
                if !bad_sub.starts_with('-') {
                    if let Some((_, sub_pool)) = KNOWN_SUBCOMMANDS.iter().find(|(a, _)| *a == good_app) {
                        if !sub_pool.contains(&bad_sub.as_str()) {
                            if let Some((good_sub, _)) = self.best_token_match(bad_sub, sub_pool, 0.45) {
                                fixed_parts[offset + 1] = good_sub;
                            }
                        }
                    }
                }
            }

            let candidate = join_quoted(&fixed_parts);
            if candidate != cmd.script && !out.iter().any(|(_, s)| s == &candidate) {
                out.push((950, candidate));
            }
        }

        out
    }

    /// Boosts priorities of candidates that match learned history/choices.
    pub fn rerank(&self, bad_script: &str, cands: &mut [(i32, String)]) {
        for (prio, cand) in cands.iter_mut() {
            if let Some(&cnt) = self.scripts.get(&(bad_script.to_string(), cand.clone())) {
                *prio -= (cnt.min(20) as i32) * 150;
            }
            let parts = split_script(cand);
            if let Some(app) = parts.first().map(|s| if s == "sudo" { parts.get(1).unwrap_or(s) } else { s }) {
                if let Some(&f) = self.freq.get(app) {
                    *prio -= (f.min(30) as i32) * 5;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_heavy_typos() {
        assert!(smart_score("upppgrrradee", "upgrade") > 0.7);
        assert!(smart_score("instlaaa", "install") > 0.7);
        assert!(smart_score("upgrd", "upgrade") > 0.7);
        assert!(smart_score("statsu", "status") > 0.8);
    }

    #[test]
    fn t_brain_learn_and_suggest() {
        let tmp = std::env::temp_dir().join(format!("rfuck_brain_test_{}.tsv", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let mut b = Brain::load_from(Some(tmp.clone()));
        b.learn("sudo aptt upppgrrradee", "sudo apt upgrade");

        let b2 = Brain::load_from(Some(tmp.clone()));
        let cmd = Cmd::new("sudo aptt upppgrrradee", "command not found");
        let sug = b2.suggest(&cmd);
        assert!(sug.iter().any(|(_, s)| s == "sudo apt upgrade"));
        let _ = fs::remove_file(&tmp);
    }
}
