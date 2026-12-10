use crate::command::Cmd;
use crate::rules::Rule;
use crate::utils::*;

fn r(name: &'static str, priority: i32, matches: fn(&Cmd) -> bool, fix: fn(&Cmd) -> Vec<String>) -> Rule {
    Rule { name, priority, matches, fix }
}

fn one(s: String) -> Vec<String> {
    vec![s]
}

fn is_app(c: &Cmd, names: &[&str]) -> bool {
    match c.parts.first() {
        Some(p) => names.contains(&p.rsplit('/').next().unwrap_or("")),
        None => false,
    }
}

fn replace_command(c: &Cmd, broken: &str, matched: &[String]) -> Vec<String> {
    close_matches(broken, matched, 3, 0.1)
        .iter()
        .map(|m| replace_argument(&c.script, broken, m.trim()))
        .collect()
}

// ---- remove_shell_prompt_literal ----
fn prompt_m(c: &Cmd) -> bool {
    if !c.output.contains("$: command not found") {
        return false;
    }
    let s = c.script.trim_start();
    match s.strip_prefix("$ ") {
        Some(rest) => rest.chars().next().map_or(false, |ch| !ch.is_whitespace()),
        None => false,
    }
}
fn prompt_f(c: &Cmd) -> Vec<String> {
    one(c.script.trim_start_matches(|ch| ch == '$' || ch == ' ').to_string())
}

// ---- remove_trailing_cedilla ----
fn ced_m(c: &Cmd) -> bool {
    c.script.ends_with('ç')
}
fn ced_f(c: &Cmd) -> Vec<String> {
    let mut s = c.script.clone();
    s.pop();
    one(s)
}

// ---- scm_correction ----
fn actual_scm() -> Option<&'static str> {
    if std::path::Path::new(".git").is_dir() {
        Some("git")
    } else if std::path::Path::new(".hg").is_dir() {
        Some("hg")
    } else {
        None
    }
}
fn scm_m(c: &Cmd) -> bool {
    let pat = match c.parts.first().map(|s| s.as_str()) {
        Some("git") => "fatal: Not a git repository",
        Some("hg") => "abort: no repository found",
        _ => return false,
    };
    c.output.contains(pat) && actual_scm().is_some()
}
fn scm_f(c: &Cmd) -> Vec<String> {
    let mut v = vec![actual_scm().unwrap_or("git").to_string()];
    v.extend(c.parts[1..].iter().cloned());
    one(v.join(" "))
}

// ---- sed_unterminated_s ----
fn sed_m(c: &Cmd) -> bool {
    is_app(c, &["sed"]) && c.output.contains("unterminated `s' command")
}
fn sed_f(c: &Cmd) -> Vec<String> {
    let mut p = c.parts.clone();
    for e in p.iter_mut() {
        if (e.starts_with("s/") || e.starts_with("-es/")) && !e.ends_with('/') {
            e.push('/');
        }
    }
    one(join_quoted(&p))
}

// ---- ssh_known_hosts ----
fn ssh_m(c: &Cmd) -> bool {
    if c.script.is_empty() || !is_app(c, &["ssh", "scp"]) {
        return false;
    }
    if !(c.script.starts_with("ssh") || c.script.starts_with("scp")) {
        return false;
    }
    let o = &c.output;
    if o.contains("WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!") || o.contains("WARNING: POSSIBLE DNS SPOOFING DETECTED!") {
        return true;
    }
    o.lines().any(|l| {
        l.contains("Warning: the ") && l.contains(" host key for '") && l.contains("' differs from the key for the IP address '")
    })
}
fn ssh_f(c: &Cmd) -> Vec<String> {
    // upstream side effect (removing offending known_hosts lines) is not representable in Rule.
    one(c.script.clone())
}

// ---- sudo_command_from_user_path ----
fn sudo_name(c: &Cmd) -> Option<String> {
    for l in c.output.lines() {
        if let Some(i) = l.find("sudo: ") {
            let rest = &l[i + 6..];
            if let Some(j) = rest.rfind(": command not found") {
                return Some(rest[..j].to_string());
            }
        }
    }
    None
}
fn sudo_user_m(c: &Cmd) -> bool {
    if !is_app(c, &["sudo"]) || !c.output.contains("command not found") {
        return false;
    }
    sudo_name(c).map_or(false, |n| which(&n).is_some())
}
fn sudo_user_f(c: &Cmd) -> Vec<String> {
    let n = sudo_name(c).unwrap_or_default();
    one(replace_argument(&c.script, &n, &format!("env \"PATH=$PATH\" {}", n)))
}

// ---- switch_lang ----
const TARGET: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,./QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>?";
const GREEK: &str = ";ςερτυθιοπ[]ασδφγηξκλ΄ζχψωβνμ,./:΅ΕΡΤΥΘΙΟΠ{}ΑΣΔΦΓΗΞΚΛ¨\"ΖΧΨΩΒΝΜ<>?";
const KOREAN: &str = "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔ[]ㅁㄴㅇㄹㅎㅗㅓㅏㅣ;'ㅋㅌㅊㅍㅠㅜㅡ,./ㅃㅉㄸㄲㅆㅛㅕㅑㅒㅖ{}ㅁㄴㅇㄹㅎㅗㅓㅏㅣ:\"ㅋㅌㅊㅍㅠㅜㅡ<>?";
const LAYOUTS: [&str; 6] = [
    "йцукенгшщзхъфывапролджэячсмитьбю.ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,",
    "йцукенгшщзхїфівапролджєячсмитьбю.ЙЦУКЕНГШЩЗХЇФІВАПРОЛДЖЄЯЧСМИТЬБЮ,",
    "ضصثقفغعهخحجچشسیبلاتنمکگظطزرذدپو./ًٌٍَُِّْ][}{ؤئيإأآة»«:؛كٓژٰ‌ٔء><؟",
    "/'קראטוןםפ][שדגכעיחלךף,זסבהנמצתץ.QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>?",
    GREEK,
    KOREAN,
];
const GREEK_EXTRA: [(char, char); 12] = [
    ('ά', 'a'), ('έ', 'e'), ('ύ', 'y'), ('ί', 'i'), ('ό', 'o'), ('ή', 'h'),
    ('ώ', 'v'), ('Ά', 'A'), ('Έ', 'E'), ('Ύ', 'Y'), ('Ί', 'I'), ('Ό', 'O'),
];

fn matched_layout(script: &str) -> Option<&'static str> {
    for l in LAYOUTS.iter() {
        if script.split(' ').all(|part| part.chars().all(|ch| l.contains(ch) || ch == '-' || ch == '_')) {
            return Some(l);
        }
    }
    None
}
fn switch_ch(ch: char, layout: &str) -> char {
    if layout == GREEK {
        if let Some(i) = GREEK.chars().position(|x| x == ch) {
            return TARGET.chars().nth(i).unwrap_or(ch);
        }
        for (a, b) in GREEK_EXTRA.iter().chain([('Ή', 'H'), ('Ώ', 'V')].iter()) {
            if *a == ch {
                return *b;
            }
        }
        return ch;
    }
    match layout.chars().position(|x| x == ch) {
        Some(i) => TARGET.chars().nth(i).unwrap_or(ch),
        None => ch,
    }
}
fn switch_command(script: &str, layout: &str) -> String {
    script.chars().map(|ch| switch_ch(ch, layout)).collect()
}
fn is_korean(ch: char) -> bool {
    ('ㄱ'..='ㅎ').contains(&ch) || ('ㅏ'..='ㅣ').contains(&ch) || ('가'..='힣').contains(&ch)
}
fn decompose_korean(script: &str) -> String {
    const HEAD: [char; 19] = ['ㄱ','ㄲ','ㄴ','ㄷ','ㄸ','ㄹ','ㅁ','ㅂ','ㅃ','ㅅ','ㅆ','ㅇ','ㅈ','ㅉ','ㅊ','ㅋ','ㅌ','ㅍ','ㅎ'];
    const BODY: [char; 21] = ['ㅏ','ㅐ','ㅑ','ㅒ','ㅓ','ㅔ','ㅕ','ㅖ','ㅗ','ㅘ','ㅙ','ㅚ','ㅛ','ㅜ','ㅝ','ㅞ','ㅟ','ㅠ','ㅡ','ㅢ','ㅣ'];
    const TAIL: [char; 28] = [' ','ㄱ','ㄲ','ㄳ','ㄴ','ㄵ','ㄶ','ㄷ','ㄹ','ㄺ','ㄻ','ㄼ','ㄽ','ㄾ','ㄿ','ㅀ','ㅁ','ㅂ','ㅄ','ㅅ','ㅆ','ㅇ','ㅈ','ㅊ','ㅋ','ㅌ','ㅍ','ㅎ'];
    const DOUBLE: [char; 17] = ['ㅘ','ㅙ','ㅚ','ㅝ','ㅞ','ㅟ','ㅢ','ㄳ','ㄵ','ㄶ','ㄺ','ㄻ','ㄼ','ㄽ','ㄾ','ㅀ','ㅄ'];
    const DOUBLE_MOD: [&str; 17] = ["ㅗㅏ","ㅗㅐ","ㅗㅣ","ㅜㅓ","ㅜㅔ","ㅜㅣ","ㅡㅣ","ㄱㅅ","ㄴㅈ","ㄴㅎ","ㄹㄱ","ㄹㅁ","ㄹㅂ","ㄹㅅ","ㄹㅌ","ㄹㅎ","ㅂㅅ"];
    let change = |ch: char, out: &mut String| match DOUBLE.iter().position(|&d| d == ch) {
        Some(i) => out.push_str(DOUBLE_MOD[i]),
        None => out.push(ch),
    };
    let mut out = String::new();
    for ch in script.chars() {
        if ('가'..='힣').contains(&ch) {
            let o = ch as u32 - '가' as u32;
            let hd = (o / 588) as usize;
            let bd = ((o - 588 * hd as u32) / 28) as usize;
            let tl = (o - 588 * hd as u32 - 28 * bd as u32) as usize;
            for x in [HEAD[hd], BODY[bd], TAIL[tl]] {
                if x != ' ' {
                    change(x, &mut out);
                }
            }
        } else {
            change(ch, &mut out);
        }
    }
    out
}
fn switch_m(c: &Cmd) -> bool {
    if !c.output.contains("not found") {
        return false;
    }
    if c.script.chars().any(is_korean) {
        return true;
    }
    let alias = std::env::var("TF_ALIAS").unwrap_or_else(|_| "fuck".into());
    matched_layout(&c.script).map_or(false, |l| switch_command(&c.script, l) != alias)
}
fn switch_f(c: &Cmd) -> Vec<String> {
    let mut s = c.script.clone();
    if s.chars().any(is_korean) {
        s = decompose_korean(&s);
    }
    match matched_layout(&s) {
        Some(l) => one(switch_command(&s, l)),
        None => vec![],
    }
}

// ---- terraform_init ----
fn tf_init_m(c: &Cmd) -> bool {
    let o = c.out_lower();
    is_app(c, &["terraform"]) && (o.contains("this module is not yet installed") || o.contains("initialization required"))
}
fn tf_init_f(c: &Cmd) -> Vec<String> {
    one(format!("terraform init && {}", c.script))
}

// ---- terraform_no_command ----
fn between(o: &str, pre: &str, post: &str) -> Option<String> {
    let mut from = 0;
    while let Some(i) = o[from..].find(pre) {
        let s = from + i + pre.len();
        let rest = &o[s..];
        if let Some(e) = rest.find(post) {
            let g = &rest[..e];
            if !g.is_empty() && !g.contains('"') {
                return Some(g.to_string());
            }
        }
        from = s;
    }
    None
}
fn tf_pair(c: &Cmd) -> Option<(String, String)> {
    Some((
        between(&c.output, "Terraform has no command named \"", "\".")?,
        between(&c.output, "Did you mean \"", "\"?")?,
    ))
}
fn tf_nc_m(c: &Cmd) -> bool {
    is_app(c, &["terraform"]) && tf_pair(c).is_some()
}
fn tf_nc_f(c: &Cmd) -> Vec<String> {
    match tf_pair(c) {
        Some((m, f)) => one(c.script.replace(&m, &f)),
        None => vec![],
    }
}

// ---- tmux ----
fn tmux_m(c: &Cmd) -> bool {
    is_app(c, &["tmux"]) && c.output.contains("ambiguous command:") && c.output.contains("could be:")
}
fn tmux_f(c: &Cmd) -> Vec<String> {
    let line = c.output.lines().next().unwrap_or("");
    let rest = match line.strip_prefix("ambiguous command: ") {
        Some(r) => r,
        None => return vec![],
    };
    let i = match rest.find(", could be: ") {
        Some(i) => i,
        None => return vec![],
    };
    let old = &rest[..i];
    let sugg: Vec<String> = rest[i + 12..].split(',').map(|s| s.trim().to_string()).collect();
    replace_command(c, old, &sugg)
}

// ---- unknown_command ----
fn unk_broken(o: &str) -> Option<String> {
    let i = o.find(": Unknown command")?;
    let s = o[..i].rfind(':').map_or(0, |k| k + 1);
    Some(o[s..i].to_string())
}
fn unk_matched(o: &str) -> Option<String> {
    let i = o.find("Did you mean ")? + 13;
    let rest = &o[i..];
    Some(rest[..rest.find('?').unwrap_or(rest.len())].to_string())
}
fn unk_m(c: &Cmd) -> bool {
    unk_broken(&c.output).is_some() && unk_matched(&c.output).is_some()
}
fn unk_f(c: &Cmd) -> Vec<String> {
    match (unk_broken(&c.output), unk_matched(&c.output)) {
        (Some(b), Some(m)) => replace_command(c, &b, &[m]),
        _ => vec![],
    }
}

// ---- unsudo ----
fn unsudo_m(c: &Cmd) -> bool {
    if !c.parts.is_empty() && c.parts[0] != "sudo" {
        return false;
    }
    c.out_lower().contains("you cannot perform this operation as root")
}
fn unsudo_f(c: &Cmd) -> Vec<String> {
    one(c.parts.iter().skip(1).cloned().collect::<Vec<_>>().join(" "))
}

// ---- whois ----
fn whois_m(c: &Cmd) -> bool {
    is_app(c, &["whois"]) && c.parts.len() > 1
}
fn whois_f(c: &Cmd) -> Vec<String> {
    let url = &c.parts[1];
    if c.script.contains('/') {
        let rest = if let Some(i) = url.find("://") {
            Some(&url[i + 3..])
        } else {
            url.strip_prefix("//")
        };
        let netloc = rest.map_or("", |r| &r[..r.find(|ch| ch == '/' || ch == '?' || ch == '#').unwrap_or(r.len())]);
        one(format!("whois {}", netloc))
    } else if c.script.contains('.') {
        let path = if url.contains("://") || url.starts_with("//") {
            let r = url.splitn(2, "//").nth(1).unwrap_or("");
            match r.find('/') {
                Some(i) => &r[i..],
                None => "",
            }
        } else {
            &url[..url.find(|ch| ch == '?' || ch == '#').unwrap_or(url.len())]
        };
        let p: Vec<&str> = path.split('.').collect();
        (1..p.len()).map(|n| format!("whois {}", p[n..].join("."))).collect()
    } else {
        vec![]
    }
}

// ---- workon_doesnt_exists ----
fn envs() -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    std::fs::read_dir(format!("{}/.virtualenvs", home))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}
fn workon_m(c: &Cmd) -> bool {
    is_app(c, &["workon"]) && c.parts.len() >= 2 && !envs().contains(&c.parts[1])
}
fn workon_f(c: &Cmd) -> Vec<String> {
    let bad = &c.parts[1];
    let mut v = replace_command(c, bad, &envs());
    v.push(format!("mkvirtualenv {}", bad));
    v
}

// ---- wrong_hyphen_before_subcommand ----
fn strip_sudo(c: &Cmd) -> (bool, String, Vec<String>) {
    if c.parts.first().map(|s| s.as_str()) == Some("sudo") {
        let s = c.script.trim_start();
        let s = s.strip_prefix("sudo").unwrap_or(s).trim_start().to_string();
        (true, s, c.parts[1..].to_vec())
    } else {
        (false, c.script.clone(), c.parts.clone())
    }
}
fn hyphen_m(c: &Cmd) -> bool {
    let (_, _, parts) = strip_sudo(c);
    let first = match parts.first() {
        Some(f) => f.clone(),
        None => return false,
    };
    if !first.contains('-') {
        return false;
    }
    let exes = all_executables();
    if exes.contains(&first) {
        return false;
    }
    let cmd = first.split('-').next().unwrap_or("");
    exes.iter().any(|e| e == cmd)
}
fn hyphen_f(c: &Cmd) -> Vec<String> {
    let (sudo, s, _) = strip_sudo(c);
    let n = s.replacen('-', " ", 1);
    one(if sudo { format!("sudo {}", n) } else { n })
}

// ---- nixos_cmd_not_found ----
fn nix_name(o: &str) -> Option<String> {
    let i = o.find("nix-env -iA ")? + 12;
    let rest = &o[i..];
    Some(rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())].to_string())
}
fn nix_m(c: &Cmd) -> bool {
    nix_name(&c.output).is_some()
}
fn nix_f(c: &Cmd) -> Vec<String> {
    match nix_name(&c.output) {
        Some(n) => one(format!("nix-env -iA {} && {}", n, c.script)),
        None => vec![],
    }
}

pub fn all() -> Vec<Rule> {
    vec![
        r("remove_shell_prompt_literal", 1000, prompt_m, prompt_f),
        r("remove_trailing_cedilla", 1000, ced_m, ced_f),
        r("scm_correction", 1000, scm_m, scm_f),
        r("sed_unterminated_s", 1000, sed_m, sed_f),
        r("ssh_known_hosts", 1000, ssh_m, ssh_f),
        r("sudo_command_from_user_path", 1000, sudo_user_m, sudo_user_f),
        r("switch_lang", 1000, switch_m, switch_f),
        r("terraform_init", 1000, tf_init_m, tf_init_f),
        r("terraform_no_command", 1000, tf_nc_m, tf_nc_f),
        r("tmux", 1000, tmux_m, tmux_f),
        r("unknown_command", 1000, unk_m, unk_f),
        r("unsudo", 1000, unsudo_m, unsudo_f),
        r("whois", 1000, whois_m, whois_f),
        r("workon_doesnt_exists", 1000, workon_m, workon_f),
        r("wrong_hyphen_before_subcommand", 4500, hyphen_m, hyphen_f),
        r("nixos_cmd_not_found", 1000, nix_m, nix_f),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompt() {
        let c = Cmd::new("$ git clone x", "bash: $: command not found");
        assert!(prompt_m(&c));
        assert_eq!(prompt_f(&c), vec!["git clone x"]);
    }
    #[test]
    fn cedilla() {
        assert_eq!(ced_f(&Cmd::new("wwwç", "")), vec!["www"]);
    }
    #[test]
    fn sed() {
        let c = Cmd::new("sed -e s/foo/bar file", "sed: -e expression #1, char 9: unterminated `s' command");
        assert!(sed_m(&c));
        assert_eq!(sed_f(&c), vec!["sed -e s/foo/bar/ file"]);
    }
    #[test]
    fn whois() {
        assert_eq!(whois_f(&Cmd::new("whois https://en.wikipedia.org/", "")), vec!["whois en.wikipedia.org"]);
        assert_eq!(whois_f(&Cmd::new("whois en.wikipedia.org", "")), vec!["whois wikipedia.org", "whois org"]);
    }
    #[test]
    fn tmux() {
        let c = Cmd::new("tmux list", "ambiguous command: list, could be: list-buffers, list-clients, list-commands");
        assert!(tmux_m(&c));
        assert_eq!(tmux_f(&c).len(), 3);
    }
    #[test]
    fn unsudo() {
        let c = Cmd::new("sudo ls", "you cannot perform this operation as root");
        assert!(unsudo_m(&c));
        assert_eq!(unsudo_f(&c), vec!["ls"]);
    }
    #[test]
    fn tf() {
        let c = Cmd::new("terraform appyl", "Terraform has no command named \"appyl\".\n\nDid you mean \"apply\"?");
        assert!(tf_nc_m(&c));
        assert_eq!(tf_nc_f(&c), vec!["terraform apply"]);
    }
    #[test]
    fn lang() {
        let c = Cmd::new("ддщ", "not found");
        let _ = switch_m(&c);
        let c = Cmd::new("ды", "not found");
        assert_eq!(switch_f(&c), vec!["ls"]);
    }
}
