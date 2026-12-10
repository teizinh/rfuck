use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::OnceLock;

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut prev2: Vec<usize> = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cur[j] = cur[j].min(prev2[j - 2] + 1);
            }
        }
        prev2 = std::mem::replace(&mut prev, cur);
    }
    prev[b.len()]
}

pub fn ratio(a: &str, b: &str) -> f64 {
    let t = a.chars().count() + b.chars().count();
    if t == 0 {
        return 1.0;
    }
    let d = levenshtein(a, b);
    (t - d.min(t)) as f64 / t as f64
}

/// Like Python's difflib.get_close_matches (n=3, cutoff=0.6 by default).
pub fn close_matches(word: &str, possibilities: &[String], n: usize, cutoff: f64) -> Vec<String> {
    let mut v: Vec<(f64, &String)> = possibilities
        .iter()
        .map(|p| (ratio(word, p), p))
        .filter(|(r, _)| *r >= cutoff)
        .collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(a.1.cmp(b.1)));
    v.dedup_by(|a, b| a.1 == b.1);
    v.into_iter().take(n).map(|(_, s)| s.clone()).collect()
}

pub fn get_closest(word: &str, possibilities: &[String]) -> Option<String> {
    close_matches(word, possibilities, 1, 0.6).into_iter().next()
}

pub fn which(name: &str) -> Option<String> {
    if name.contains('/') {
        return if is_exec(Path::new(name)) { Some(name.to_string()) } else { None };
    }
    let path = env::var("PATH").unwrap_or_default();
    for d in path.split(':') {
        let p = Path::new(d).join(name);
        if is_exec(&p) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

pub fn which_sudo(name: &str) -> Option<String> {
    if let Some(p) = which(name) {
        return Some(p);
    }
    for d in ["/usr/local/sbin", "/usr/sbin", "/sbin"] {
        let p = Path::new(d).join(name);
        if is_exec(&p) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

pub fn all_executables_with_sbin(include_sbin: bool) -> &'static Vec<String> {
    if !include_sbin {
        return all_executables();
    }
    static SBIN_CACHE: OnceLock<Vec<String>> = OnceLock::new();
    SBIN_CACHE.get_or_init(|| {
        let mut out = all_executables().clone();
        for d in ["/usr/local/sbin", "/usr/sbin", "/sbin"] {
            if let Ok(rd) = fs::read_dir(d) {
                for e in rd.flatten() {
                    if is_exec(&e.path()) {
                        out.push(e.file_name().to_string_lossy().into_owned());
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    })
}

fn is_exec(p: &Path) -> bool {
    fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

pub fn all_executables() -> &'static Vec<String> {
    static CACHE: OnceLock<Vec<String>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut out = Vec::new();
        let path = env::var("PATH").unwrap_or_default();
        for d in path.split(':') {
            if let Ok(rd) = fs::read_dir(d) {
                for e in rd.flatten() {
                    if is_exec(&e.path()) {
                        out.push(e.file_name().to_string_lossy().into_owned());
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    })
}

/// Minimal POSIX-ish word splitter honoring quotes and backslashes.
pub fn split_script(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut has = false;
    let mut q: Option<char> = None;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match q {
            Some(qc) => {
                if c == qc {
                    q = None;
                } else if c == '\\' && qc == '"' {
                    if let Some(n) = it.next() {
                        cur.push(n);
                    }
                } else {
                    cur.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    q = Some(c);
                    has = true;
                }
                '\\' => {
                    if let Some(n) = it.next() {
                        cur.push(n);
                        has = true;
                    }
                }
                c if c.is_whitespace() => {
                    if has || !cur.is_empty() {
                        parts.push(std::mem::take(&mut cur));
                        has = false;
                    }
                }
                c => {
                    cur.push(c);
                    has = true;
                }
            },
        }
    }
    if has || !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

pub fn quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "@%+=:,./-_".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}

pub fn join_quoted(parts: &[String]) -> String {
    parts.iter().map(|p| quote(p)).collect::<Vec<_>>().join(" ")
}

pub fn replace_argument(script: &str, from: &str, to: &str) -> String {
    let suffix = format!(" {}", from);
    if script.ends_with(&suffix) {
        format!("{}{}", &script[..script.len() - suffix.len()], format!(" {}", to))
    } else {
        script.replacen(&format!(" {} ", from), &format!(" {} ", to), 1)
    }
}
