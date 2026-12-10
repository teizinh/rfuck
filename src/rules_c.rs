use crate::command::{run_capture, Cmd};
use crate::rules::Rule;
use crate::utils::*;

fn one(s: String) -> Vec<String> {
    vec![s]
}

fn and_(a: &str, b: &str) -> String {
    format!("{} && {}", a, b)
}

/// Emulates thefuck's `sudo_support`: strips leading `sudo` and re-adds it.
fn strip_sudo(c: &Cmd) -> Cmd {
    if c.app() == "sudo" && c.parts.len() > 1 {
        let s = c.script.trim_start();
        let rest = s.strip_prefix("sudo").unwrap_or(s).trim_start();
        Cmd::new(rest, &c.output)
    } else {
        c.clone()
    }
}
fn with_sudo(c: &Cmd, v: Vec<String>) -> Vec<String> {
    if c.app() == "sudo" && c.parts.len() > 1 {
        v.into_iter().map(|s| format!("sudo {}", s)).collect()
    } else {
        v
    }
}

/// thefuck's replace_command: close matches of `broken` among `items`, substituted into script.
fn replace_command(c: &Cmd, broken: &str, items: &[String]) -> Vec<String> {
    close_matches(broken, items, 3, 0.6).iter().map(|m| replace_argument(&c.script, broken, m)).collect()
}

fn history_lines(c: &Cmd) -> Vec<String> {
    let alias = std::env::var("RF_ALIAS").unwrap_or_else(|_| "fuck".into());
    let hist = std::env::var("RF_HISTORY").unwrap_or_default();
    let builtins = ["cd", "export", "alias", "source", "echo", "exit", "set", "unset", "pushd", "popd", "history"];
    let mut out: Vec<String> = Vec::new();
    for l in hist.lines() {
        let l = l.trim();
        if l.is_empty() || l == c.script {
            continue;
        }
        let first = match l.split_whitespace().next() {
            Some(f) => f,
            None => continue,
        };
        if first == alias || !(builtins.contains(&first) || which(first).is_some()) {
            continue;
        }
        if !out.iter().any(|x| x == l) {
            out.push(l.to_string());
        }
    }
    out
}

// ---------- go_run ----------
fn go_run_m(c: &Cmd) -> bool {
    c.app() == "go" && c.script.starts_with("go run ") && !c.script.ends_with(".go")
}
fn go_run_f(c: &Cmd) -> Vec<String> {
    one(format!("{}.go", c.script))
}

// ---------- go_unknown_command ----------
fn go_unknown_m(c: &Cmd) -> bool {
    c.app() == "go" && c.output.contains("unknown command")
}
fn parse_go_commands(out: &str) -> Vec<String> {
    out.lines()
        .map(|l| l.trim())
        .skip_while(|l| *l != "The commands are:")
        .skip(2)
        .take_while(|l| !l.is_empty())
        .map(|l| l.split(' ').next().unwrap_or("").to_string())
        .collect()
}
fn go_unknown_f(c: &Cmd) -> Vec<String> {
    let cmds = parse_go_commands(&run_capture("go", 5).unwrap_or_default());
    let sub = match c.parts.get(1) {
        Some(s) => s,
        None => return vec![],
    };
    match get_closest(sub, &cmds) {
        Some(m) => one(replace_argument(&c.script, sub, &m)),
        None => vec![],
    }
}

// ---------- grep_arguments_order ----------
fn actual_file(parts: &[String]) -> Option<String> {
    parts.iter().skip(1).find(|p| std::path::Path::new(p.as_str()).exists()).cloned()
}
fn grep_order_m(c: &Cmd) -> bool {
    c.is_app(&["grep", "egrep"]) && c.output.contains(": No such file or directory") && actual_file(&c.parts).is_some()
}
fn grep_order_f(c: &Cmd) -> Vec<String> {
    let f = match actual_file(&c.parts) {
        Some(f) => f,
        None => return vec![],
    };
    let mut parts = c.parts.clone();
    if let Some(i) = parts.iter().position(|p| *p == f) {
        parts.remove(i);
    }
    parts.push(f);
    one(parts.join(" "))
}

// ---------- grunt_task_not_found ----------
fn grunt_task(out: &str) -> Option<String> {
    let i = out.find("Warning: Task \"")? + "Warning: Task \"".len();
    let rest = &out[i..];
    let line = rest.lines().next().unwrap_or("");
    let j = line.rfind("\" not found")?;
    Some(line[..j].to_string())
}
fn grunt_m(c: &Cmd) -> bool {
    c.app() == "grunt" && grunt_task(&c.output).is_some()
}
fn grunt_f(c: &Cmd) -> Vec<String> {
    let task = match grunt_task(&c.output) {
        Some(t) => t.split(':').next().unwrap_or("").to_string(),
        None => return vec![],
    };
    let help = run_capture("grunt --help", 10).unwrap_or_default();
    let mut tasks = Vec::new();
    let mut on = false;
    for l in help.lines() {
        let l = l.trim();
        if l.contains("Available tasks") {
            on = true;
            continue;
        }
        if on && l.is_empty() {
            break;
        }
        if l.contains("  ") {
            tasks.push(l.split(' ').next().unwrap_or("").to_string());
        }
    }
    match get_closest(&task, &tasks) {
        Some(f) => one(c.script.replace(&format!(" {}", task), &format!(" {}", f))),
        None => vec![],
    }
}

// ---------- gulp_not_task ----------
fn gulp_wrong(out: &str) -> Option<String> {
    let i = out.find("Task '")? + 6;
    let rest = &out[i..];
    let j = rest.find('\'')?;
    let name = &rest[..j];
    if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && rest[j..].starts_with("' is not in your gulpfile") {
        Some(name.to_string())
    } else {
        None
    }
}
fn gulp_m(c: &Cmd) -> bool {
    c.app() == "gulp" && c.output.contains("is not in your gulpfile")
}
fn gulp_f(c: &Cmd) -> Vec<String> {
    let wrong = match gulp_wrong(&c.output) {
        Some(w) => w,
        None => return vec![],
    };
    let tasks: Vec<String> = run_capture("gulp --tasks-simple 2>/dev/null", 10)
        .unwrap_or_default()
        .lines()
        .map(|s| s.to_string())
        .collect();
    replace_command(c, &wrong, &tasks)
}

// ---------- history ----------
fn history_m(c: &Cmd) -> bool {
    if c.out_lower().contains("password is required") {
        return false;
    }
    !close_matches(&c.script, &history_lines(c), 3, 0.75).is_empty()
}
fn history_f(c: &Cmd) -> Vec<String> {
    close_matches(&c.script, &history_lines(c), 1, 0.75)
}

// ---------- hostscli ----------
const HC_NO_CMD: &str = "Error: No such command";
const HC_NO_SITE: &str = "hostscli.errors.WebsiteImportError";
fn hostscli_m(c: &Cmd) -> bool {
    let c = strip_sudo(c);
    c.app() == "hostscli" && (c.output.contains(HC_NO_CMD) || c.output.contains(HC_NO_SITE))
}
fn hostscli_f(c: &Cmd) -> Vec<String> {
    let c0 = c;
    let c = strip_sudo(c);
    if c.output.contains(HC_NO_SITE) {
        return with_sudo(c0, vec!["hostscli websites".into()]);
    }
    // upstream: misspelled = whole `Error: No such command ".*"` match
    let mut mis = None;
    if let Some(i) = c.output.find("Error: No such command \"") {
        let line = c.output[i..].lines().next().unwrap_or("");
        if let Some(j) = line.rfind('"') {
            if j > HC_NO_CMD.len() + 1 {
                mis = Some(line[..=j].to_string());
            }
        }
    }
    let mis = match mis {
        Some(m) => m,
        None => return vec![],
    };
    let cmds: Vec<String> = ["block", "unblock", "websites", "block_all", "unblock_all"].iter().map(|s| s.to_string()).collect();
    with_sudo(c0, replace_command(&c, &mis, &cmds))
}

// ---------- ln_no_hard_link ----------
fn ln_hard_m(c: &Cmd) -> bool {
    let c = strip_sudo(c);
    c.output.ends_with("hard link not allowed for directory") && c.app() == "ln"
}
fn ln_hard_f(c: &Cmd) -> Vec<String> {
    let c0 = c;
    let c = strip_sudo(c);
    let s = match c.script.strip_prefix("ln ") {
        Some(rest) => format!("ln -s {}", rest),
        None => c.script.clone(),
    };
    with_sudo(c0, one(s))
}

// ---------- long_form_help ----------
/// Returns group 1 of `(?:Run|Try) '([^']+)'(?: or '[^']+')? for (?:details|more information).` (case-insens.)
fn help_regex(out: &str) -> Option<String> {
    let low = out.to_ascii_lowercase();
    for kw in ["run '", "try '"] {
        let mut from = 0;
        while let Some(p) = low[from..].find(kw) {
            let start = from + p + kw.len();
            from = from + p + 1;
            let rest = &out[start..];
            let q = match rest.find('\'') {
                Some(q) if q > 0 => q,
                _ => continue,
            };
            let cap = &rest[..q];
            let mut after = rest[q + 1..].to_string();
            let mut tail = after.to_ascii_lowercase();
            if let Some(r) = tail.strip_prefix(" or '") {
                if let Some(e) = r.find('\'') {
                    if e > 0 {
                        let skip = tail.len() - r.len() + e + 1;
                        after = after[skip..].to_string();
                        tail = tail[skip..].to_string();
                    }
                }
            }
            let _ = after;
            for end in [" for details", " for more information"] {
                if let Some(r) = tail.strip_prefix(end) {
                    if !r.is_empty() && !r.starts_with('\n') {
                        return Some(cap.to_string());
                    }
                }
            }
        }
    }
    None
}
fn long_help_m(c: &Cmd) -> bool {
    help_regex(&c.output).is_some() || c.output.contains("--help")
}
fn long_help_f(c: &Cmd) -> Vec<String> {
    if let Some(g) = help_regex(&c.output) {
        return one(g);
    }
    one(replace_argument(&c.script, "-h", "--help"))
}

// ---------- man_no_space ----------
fn man_m(c: &Cmd) -> bool {
    c.script.starts_with("man") && c.out_lower().contains("command not found")
}
fn man_f(c: &Cmd) -> Vec<String> {
    one(format!("man {}", &c.script[3..]))
}

// ---------- mercurial ----------
fn hg_possibilities(out: &str) -> Vec<String> {
    if let Some(i) = out.find("\n(did you mean one of ") {
        let rest = &out[i + "\n(did you mean one of ".len()..];
        if let Some(j) = rest.find('?') {
            if j > 0 {
                return rest[..j].split(", ").map(|s| s.to_string()).collect();
            }
        }
    }
    if let Some(i) = out.find("\n    ") {
        let rest = &out[i + 5..];
        if !rest.is_empty() {
            return rest.split(' ').map(|s| s.to_string()).collect();
        }
    }
    vec![]
}
fn hg_m(c: &Cmd) -> bool {
    c.app() == "hg"
        && ((c.output.contains("hg: unknown command") && c.output.contains("(did you mean one of "))
            || (c.output.contains("hg: command '") && c.output.contains("' is ambiguous:")))
}
fn hg_f(c: &Cmd) -> Vec<String> {
    if c.parts.len() < 2 {
        return vec![];
    }
    let mut parts = c.parts.clone();
    match get_closest(&parts[1], &hg_possibilities(&c.output)) {
        Some(m) => {
            parts[1] = m;
            one(parts.join(" "))
        }
        None => vec![],
    }
}

// ---------- missing_space_before_subcommand ----------
fn find_executable(part: &str, exes: &[String]) -> Option<String> {
    exes.iter().find(|e| e.chars().count() > 1 && part.starts_with(e.as_str())).cloned()
}
fn missing_space_m(c: &Cmd) -> bool {
    if c.parts.is_empty() {
        return false;
    }
    let exes = all_executables();
    !exes.iter().any(|e| *e == c.parts[0]) && find_executable(&c.parts[0], &exes).is_some()
}
fn missing_space_f(c: &Cmd) -> Vec<String> {
    let exes = all_executables();
    match find_executable(&c.parts[0], &exes) {
        Some(e) => one(c.script.replacen(&e, &format!("{} ", e), 1)),
        None => vec![],
    }
}

// ---------- no_such_file ----------
fn no_such_file_dest(out: &str) -> Option<String> {
    // (prefix, tail) => prefix '[^']*' to '([^']*)': tail  /  cp: prefix '([^']*)': tail
    let specs: [(&str, bool, &str); 4] = [
        ("mv: cannot move '", true, "No such file or directory"),
        ("mv: cannot move '", true, "Not a directory"),
        ("cp: cannot create regular file '", false, "No such file or directory"),
        ("cp: cannot create regular file '", false, "Not a directory"),
    ];
    for (prefix, two, tail) in specs {
        let mut from = 0;
        while let Some(p) = out[from..].find(prefix) {
            let mut i = from + p + prefix.len();
            from = from + p + 1;
            if two {
                let q = match out[i..].find('\'') {
                    Some(q) => q,
                    None => continue,
                };
                i += q;
                if !out[i..].starts_with("' to '") {
                    continue;
                }
                i += 6;
            }
            if let Some(q) = out[i..].find('\'') {
                if out[i + q..].starts_with(&format!("': {}", tail)) {
                    return Some(out[i..i + q].to_string());
                }
            }
        }
    }
    None
}
fn no_such_file_m(c: &Cmd) -> bool {
    no_such_file_dest(&c.output).is_some()
}
fn no_such_file_f(c: &Cmd) -> Vec<String> {
    match no_such_file_dest(&c.output) {
        Some(f) => {
            let dir = match f.rfind('/') {
                Some(i) => &f[..i],
                None => &f[..f.len().saturating_sub(1)],
            };
            one(and_(&format!("mkdir -p {}", dir), &c.script))
        }
        None => vec![],
    }
}

// ---------- open ----------
fn is_arg_url(c: &Cmd) -> bool {
    [".com", ".edu", ".info", ".io", ".ly", ".me", ".net", ".org", ".se", "www."].iter().any(|p| c.script.contains(p))
}
fn open_m(c: &Cmd) -> bool {
    if !c.is_app(&["open", "xdg-open", "gnome-open", "kde-open"]) {
        return false;
    }
    let o = c.output.trim();
    is_arg_url(c) || (o.starts_with("The file ") && o.ends_with(" does not exist."))
}
fn open_f(c: &Cmd) -> Vec<String> {
    let o = c.output.trim();
    if is_arg_url(c) {
        one(c.script.replace("open ", "open http://"))
    } else if o.starts_with("The file ") && o.ends_with(" does not exist.") {
        let arg = c.script.splitn(2, ' ').nth(1).unwrap_or("");
        ["touch", "mkdir"].iter().map(|op| and_(&format!("{} {}", op, arg), &c.script)).collect()
    } else {
        vec![]
    }
}

// ---------- path_from_history ----------
fn rest_of_last_line<'a>(out: &'a str, key: &str) -> Option<&'a str> {
    let last = out.strip_suffix('\n').unwrap_or(out);
    let last = last.rsplit('\n').next().unwrap_or("");
    last.find(key).map(|i| &last[i + key.len()..])
}
fn history_dest(c: &Cmd) -> Option<String> {
    let out = &c.output;
    let mut found: Option<String> = None;
    if let Some(r) = rest_of_last_line(out, "no such file or directory: ") {
        found = Some(r.to_string());
    }
    if found.is_none() {
        let (a, b) = ("cannot access '", "': No such file or directory");
        for l in out.lines() {
            if let Some(i) = l.find(a) {
                if let Some(j) = l[i + a.len()..].rfind(b) {
                    found = Some(l[i + a.len()..i + a.len() + j].to_string());
                    break;
                }
            }
        }
    }
    if found.is_none() {
        let b = ": No such file or directory";
        for l in out.lines() {
            let mut from = 0;
            while let Some(i) = l[from..].find(": ") {
                let st = from + i + 2;
                if let Some(j) = l[st..].rfind(b) {
                    found = Some(l[st..st + j].to_string());
                    break;
                }
                from = from + i + 1;
            }
            if found.is_some() {
                break;
            }
        }
    }
    if found.is_none() {
        if let Some(r) = rest_of_last_line(out, "can't cd to ") {
            found = Some(r.to_string());
        }
    }
    let f = found?;
    if c.parts.contains(&f) {
        Some(f)
    } else {
        None
    }
}
fn path_hist_m(c: &Cmd) -> bool {
    history_dest(c).map_or(false, |d| !d.is_empty())
}
fn path_hist_f(c: &Cmd) -> Vec<String> {
    let dest = match history_dest(c) {
        Some(d) => d,
        None => return vec![],
    };
    let mut counts: Vec<(String, usize)> = Vec::new();
    for l in history_lines(c) {
        for p in split_script(&l).iter().skip(1) {
            if p.starts_with('/') || p.starts_with('~') {
                let p = p.strip_suffix('/').unwrap_or(p).to_string();
                match counts.iter_mut().find(|(k, _)| *k == p) {
                    Some(e) => e.1 += 1,
                    None => counts.push((p, 1)),
                }
            }
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1)); // stable: ties keep first-seen order
    let home = std::env::var("HOME").unwrap_or_default();
    counts
        .into_iter()
        .map(|(p, _)| p)
        .filter(|p| p.ends_with(&dest))
        .filter(|p| {
            let e = if let Some(r) = p.strip_prefix('~') { format!("{}{}", home, r) } else { p.clone() };
            std::path::Path::new(&e).exists()
        })
        .map(|p| replace_argument(&c.script, &dest, &p))
        .collect()
}

// ---------- php_s ----------
fn php_s_m(c: &Cmd) -> bool {
    c.app() == "php" && c.parts.len() >= 2 && c.parts.iter().any(|p| p == "-s") && c.parts.last().map(|s| s.as_str()) != Some("-s")
}
fn php_s_f(c: &Cmd) -> Vec<String> {
    one(replace_argument(&c.script, "-s", "-S"))
}

// ---------- pip_install ----------
fn pip_inst_m(c: &Cmd) -> bool {
    let c = strip_sudo(c);
    c.app() == "pip" && c.script.contains("pip install") && c.output.contains("Permission denied")
}
fn pip_inst_f(c: &Cmd) -> Vec<String> {
    let c0 = c;
    let c = strip_sudo(c);
    let s = if !c.script.contains("--user") {
        c.script.replace(" install ", " install --user ")
    } else {
        format!("sudo {}", c.script.replace(" --user", ""))
    };
    with_sudo(c0, one(s))
}

// ---------- python_module_error ----------
const MM: &str = "ModuleNotFoundError: No module named '";
fn py_mod_m(c: &Cmd) -> bool {
    c.output.contains(MM)
}
fn py_mod_f(c: &Cmd) -> Vec<String> {
    let i = match c.output.find(MM) {
        Some(i) => i + MM.len(),
        None => return vec![],
    };
    match c.output[i..].find('\'') {
        Some(j) if j > 0 => one(and_(&format!("pip install {}", &c.output[i..i + j]), &c.script)),
        _ => vec![],
    }
}

// ---------- quotation_marks ----------
fn quote_m(c: &Cmd) -> bool {
    c.script.contains('\'') && c.script.contains('"')
}
fn quote_f(c: &Cmd) -> Vec<String> {
    one(c.script.replace('\'', "\""))
}

// ---------- rails_migrations_pending ----------
const RAILS_KEY: &str = "To resolve this issue, run:";
fn rails_cmd(out: &str) -> Option<String> {
    let i = out.find(RAILS_KEY)? + RAILS_KEY.len();
    let rest = &out[i..];
    let t = rest.trim_start();
    if t.len() == rest.len() {
        return None;
    }
    let j = t.find('\n')?;
    Some(t[..j].to_string())
}
fn rails_m(c: &Cmd) -> bool {
    c.output.contains("Migrations are pending. To resolve this issue, run:")
}
fn rails_f(c: &Cmd) -> Vec<String> {
    match rails_cmd(&c.output) {
        Some(m) => one(and_(&m, &c.script)),
        None => vec![],
    }
}

macro_rules! r {
    ($n:expr, $p:expr, $m:expr, $f:expr) => {
        Rule { name: $n, priority: $p, matches: $m, fix: $f }
    };
}

pub fn all() -> Vec<Rule> {
    vec![
        r!("go_run", 1000, go_run_m, go_run_f),
        r!("go_unknown_command", 1000, go_unknown_m, go_unknown_f),
        r!("grep_arguments_order", 1000, grep_order_m, grep_order_f),
        r!("grunt_task_not_found", 1000, grunt_m, grunt_f),
        r!("gulp_not_task", 1000, gulp_m, gulp_f),
        r!("history", 9999, history_m, history_f),
        r!("hostscli", 1000, hostscli_m, hostscli_f),
        r!("ln_no_hard_link", 1000, ln_hard_m, ln_hard_f),
        r!("long_form_help", 5000, long_help_m, long_help_f),
        r!("man_no_space", 2000, man_m, man_f),
        r!("mercurial", 1000, hg_m, hg_f),
        r!("missing_space_before_subcommand", 4000, missing_space_m, missing_space_f),
        r!("no_such_file", 1000, no_such_file_m, no_such_file_f),
        r!("open", 1000, open_m, open_f),
        r!("path_from_history", 800, path_hist_m, path_hist_f),
        r!("php_s", 1000, php_s_m, php_s_f),
        r!("pip_install", 1000, pip_inst_m, pip_inst_f),
        r!("python_module_error", 1000, py_mod_m, py_mod_f),
        r!("quotation_marks", 1000, quote_m, quote_f),
        r!("rails_migrations_pending", 1000, rails_m, rails_f),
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
    fn t_go_run() {
        assert_eq!(fx(go_run_m, go_run_f, "go run foo", "").unwrap(), "go run foo.go");
        assert!(fx(go_run_m, go_run_f, "go run foo.go", "").is_none());
    }
    #[test]
    fn t_php() {
        assert_eq!(fx(php_s_m, php_s_f, "php -s localhost:8000", "").unwrap(), "php -S localhost:8000");
        assert!(fx(php_s_m, php_s_f, "php -t pub -s", "").is_none());
    }
    #[test]
    fn t_pip() {
        let o = "Permission denied";
        assert_eq!(fx(pip_inst_m, pip_inst_f, "pip install x", o).unwrap(), "pip install --user x");
        assert_eq!(fx(pip_inst_m, pip_inst_f, "pip install --user x", o).unwrap(), "sudo pip install x");
        assert_eq!(fx(pip_inst_m, pip_inst_f, "sudo pip install x", o).unwrap(), "sudo pip install --user x");
    }
    #[test]
    fn t_misc() {
        assert_eq!(fx(quote_m, quote_f, "git commit -m 'My Message\"", "").unwrap(), "git commit -m \"My Message\"");
        assert_eq!(fx(man_m, man_f, "manscrew", "sh: 1: manscrew: command not found").unwrap(), "man screw");
        assert_eq!(fx(ln_hard_m, ln_hard_f, "ln barDir barLink", "ln: 'barDir': hard link not allowed for directory").unwrap(), "ln -s barDir barLink");
        assert_eq!(
            fx(py_mod_m, py_mod_f, "python x.py", "ModuleNotFoundError: No module named 'six'").unwrap(),
            "pip install six && python x.py"
        );
        assert_eq!(
            fx(rails_m, rails_f, "bin/rails s", "Migrations are pending. To resolve this issue, run:\n\n        bin/rails db:migrate RAILS_ENV=development\n").unwrap(),
            "bin/rails db:migrate RAILS_ENV=development && bin/rails s"
        );
        assert_eq!(
            fx(no_such_file_m, no_such_file_f, "mv foo bar/foo", "mv: cannot move 'foo' to 'bar/foo': No such file or directory").unwrap(),
            "mkdir -p bar && mv foo bar/foo"
        );
        assert_eq!(fx(open_m, open_f, "open foo.com", "").unwrap(), "open http://foo.com");
        assert_eq!(
            fx(long_help_m, long_help_f, "apt-get", "Try 'apt-get --help' for more information.").unwrap(),
            "apt-get --help"
        );
        assert_eq!(fx(long_help_m, long_help_f, "git -h", "use --help").unwrap(), "git --help");
        assert_eq!(
            fx(hg_m, hg_f, "hg rerun", "hg: unknown command 'rerun'\n(did you mean one of rebase, rename?)").unwrap().split(' ').count(),
            2
        );
    }
    #[test]
    fn t_go_cmds() {
        let o = "Go is a tool\n\nThe commands are:\n\n\tbug         start a bug report\n";
        let _ = o;
        let o2 = "x\nThe commands are:\n\nbuild compile\nrun run\n\nUse";
        assert_eq!(parse_go_commands(o2), vec!["build", "run"]);
    }
}
