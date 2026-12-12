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

fn collapse_repeats(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if prev != Some(c) {
            out.push(c);
            prev = Some(c);
        }
    }
    out
}

fn qwerty_adjacent(a: char, b: char) -> bool {
    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
    let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    let pos = |ch: char| -> Option<(isize, isize)> {
        for (r, row) in ROWS.iter().enumerate() {
            if let Some(c) = row.find(ch) {
                return Some((r as isize, c as isize));
            }
        }
        None
    };
    if let (Some((r1, c1)), Some((r2, c2))) = (pos(a), pos(b)) {
        (r1 - r2).abs() <= 1 && (c1 - c2).abs() <= 1
    } else {
        false
    }
}

fn weighted_distance(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<f64> = (0..=b.len()).map(|j| j as f64).collect();
    let mut prev2: Vec<f64> = vec![0.0; b.len() + 1];
    for i in 1..=a.len() {
        let mut cur = vec![i as f64; b.len() + 1];
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] {
                0.0
            } else if qwerty_adjacent(a[i - 1], b[j - 1]) {
                0.6
            } else {
                1.0
            };
            cur[j] = (prev[j] + 1.0).min(cur[j - 1] + 1.0).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cur[j] = cur[j].min(prev2[j - 2] + 0.7);
            }
        }
        prev2 = std::mem::replace(&mut prev, cur);
    }
    prev[b.len()]
}

fn is_subseq(short: &str, long: &str) -> bool {
    let mut it = long.chars();
    for c in short.chars() {
        if !it.any(|x| x == c) {
            return false;
        }
    }
    true
}

/// Keyboard-, transposition-, repetition-, and abbreviation-aware similarity in [0.0, 1.0].
pub fn smart_score(a: &str, b: &str) -> f64 {
    let a_l = a.to_lowercase();
    let b_l = b.to_lowercase();
    if a_l == b_l {
        return 1.0;
    }
    let t = (a_l.chars().count() + b_l.chars().count()) as f64;
    if t == 0.0 {
        return 1.0;
    }
    let wd = weighted_distance(&a_l, &b_l);
    let base = (t - wd.min(t)) / t;

    let ca = collapse_repeats(&a_l);
    let cb = collapse_repeats(&b_l);
    let ct = (ca.chars().count() + cb.chars().count()) as f64;
    let collapsed = if ct > 0.0 {
        let cwd = weighted_distance(&ca, &cb);
        ((ct - cwd.min(ct)) / ct) * 0.96
    } else {
        0.0
    };

    let subseq_bonus = if a_l.len() >= 3 && b_l.len() > a_l.len() && is_subseq(&a_l, &b_l) {
        (0.55 + 0.35 * (a_l.len() as f64 / b_l.len() as f64)).min(0.9)
    } else {
        0.0
    };

    base.max(collapsed).max(subseq_bonus)
}

/// Like Python's difflib.get_close_matches, enhanced with smart_score for heavy typos.
pub fn close_matches(word: &str, possibilities: &[String], n: usize, cutoff: f64) -> Vec<String> {
    let mut v: Vec<(f64, &String)> = possibilities
        .iter()
        .map(|p| (smart_score(word, p), p))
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
