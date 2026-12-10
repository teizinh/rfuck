use crate::command::Cmd;
use crate::rules::Rule;
use crate::utils::*;

fn g(c: &Cmd) -> bool {
    let a = c.app().rsplit('/').next().unwrap_or("");
    a == "git" || a == "hub"
}
fn has(c: &Cmd, w: &str) -> bool {
    c.parts.iter().any(|p| p == w)
}
fn one(s: String) -> Vec<String> {
    vec![s]
}
fn and(a: &str, b: &str) -> String {
    format!("{} && {}", a, b)
}
fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    let j = s[i..].find(b)? + i;
    Some(&s[i..j])
}
fn replace_command(c: &Cmd, broken: &str, matched: &[String]) -> Vec<String> {
    close_matches(broken, matched, 3, 0.1)
        .iter()
        .map(|m| replace_argument(&c.script, broken, m.trim()))
        .collect()
}

fn add_force_m(c: &Cmd) -> bool {
    g(c) && has(c, "add") && c.output.contains("Use -f if you really want to add them.")
}
fn add_force_f(c: &Cmd) -> Vec<String> {
    one(replace_argument(&c.script, "add", "add --force"))
}

fn bisect_m(c: &Cmd) -> bool {
    g(c) && has(c, "bisect") && c.output.contains("usage: git bisect")
}
fn bisect_f(c: &Cmd) -> Vec<String> {
    let broken = match c.script.split("git bisect ").nth(1).and_then(|r| r.split(' ').next()) {
        Some(b) => b.to_string(),
        None => return vec![],
    };
    let usage = match between(&c.output, "usage: git bisect [", "]") {
        Some(u) => u,
        None => return vec![],
    };
    let opts: Vec<String> = usage.split('|').map(|s| s.to_string()).collect();
    replace_command(c, &broken, &opts)
}

fn first_0flag(c: &Cmd) -> Option<String> {
    c.parts.iter().find(|p| p.chars().count() == 2 && p.starts_with('0')).cloned()
}
fn b0_m(c: &Cmd) -> bool {
    g(c) && c.parts.get(1).map(|s| s == "branch").unwrap_or(false) && first_0flag(c).is_some()
}
fn b0_f(c: &Cmd) -> Vec<String> {
    let name = match first_0flag(c) {
        Some(n) => n,
        None => return vec![],
    };
    let fixed = c.script.replace(&name, &name.replace('0', "-"));
    if c.output.contains("A branch named '") && c.output.contains("' already exists.") {
        return one(and(&format!("git branch -D {}", name), &fixed));
    }
    one(fixed)
}

fn bdco_m(c: &Cmd) -> bool {
    g(c)
        && (c.script.contains("branch -d") || c.script.contains("branch -D"))
        && c.output.contains("error: Cannot delete branch '")
        && c.output.contains("' checked out at '")
}
fn bdco_f(c: &Cmd) -> Vec<String> {
    one(and("git checkout master", &replace_argument(&c.script, "-d", "-D")))
}

fn bex_m(c: &Cmd) -> bool {
    g(c) && c.output.contains("fatal: A branch named '") && c.output.contains("' already exists.")
}
fn bex_f(c: &Cmd) -> Vec<String> {
    let name = match c.output.find("fatal: A branch named '") {
        Some(i) => {
            let rest = &c.output[i + "fatal: A branch named '".len()..];
            let line = rest.lines().next().unwrap_or("");
            match line.rfind("' already exists.") {
                Some(j) if j > 0 => line[..j].to_string(),
                _ => return vec![],
            }
        }
        None => return vec![],
    };
    let n = name.replace('\'', "\\'");
    let t: [&[&str]; 5] = [
        &["git branch -d {0}", "git branch {0}"],
        &["git branch -d {0}", "git checkout -b {0}"],
        &["git branch -D {0}", "git branch {0}"],
        &["git branch -D {0}", "git checkout -b {0}"],
        &["git checkout {0}"],
    ];
    t.iter().map(|x| x.join(" && ").replace("{0}", &n)).collect()
}

fn blist_m(c: &Cmd) -> bool {
    g(c) && c.parts.len() == 3 && c.parts[1] == "branch" && c.parts[2] == "list"
}
fn blist_f(_: &Cmd) -> Vec<String> {
    one(and("git branch --delete list", "git branch"))
}

fn cgc_m(c: &Cmd) -> bool {
    g(c) && c.script.contains(" git clone ") && c.output.contains("fatal: Too many arguments.")
}
fn cgc_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen(" git clone ", " ", 1))
}

fn clone_missing_m(c: &Cmd) -> bool {
    if c.parts.len() != 1 {
        return false;
    }
    if which(&c.parts[0]).is_some()
        || !(c.output.contains("No such file or directory")
            || c.output.contains("not found")
            || c.output.contains("is not recognised as"))
    {
        return false;
    }
    let s = &c.script;
    let (scheme, netloc) = match s.find("://") {
        Some(i) if s[..i].chars().all(|ch| ch.is_ascii_alphanumeric() || "+-.".contains(ch)) && i > 0 => {
            let rest = &s[i + 3..];
            let end = rest.find(|ch| ch == '/' || ch == '?' || ch == '#').unwrap_or(rest.len());
            (s[..i].to_lowercase(), rest[..end].to_string())
        }
        _ => ("ssh".to_string(), String::new()),
    };
    if netloc.is_empty() && scheme != "ssh" {
        return false;
    }
    if scheme == "ssh" && !(s.contains('@') && s.contains(':')) {
        return false;
    }
    ["http", "https", "ssh"].contains(&scheme.as_str())
}
fn clone_missing_f(c: &Cmd) -> Vec<String> {
    one(format!("git clone {}", c.script))
}

fn cadd_m(c: &Cmd) -> bool {
    g(c) && has(c, "commit") && c.output.contains("no changes added to commit")
}
fn cadd_f(c: &Cmd) -> Vec<String> {
    ["-a", "-p"].iter().map(|o| replace_argument(&c.script, "commit", &format!("commit {}", o))).collect()
}

fn creset_m(c: &Cmd) -> bool {
    g(c) && has(c, "commit")
}
fn creset_f(_: &Cmd) -> Vec<String> {
    one("git reset HEAD~".into())
}

fn dni_m(c: &Cmd) -> bool {
    let files = c.parts.iter().skip(2).filter(|a| !a.starts_with('-')).count();
    g(c) && c.script.contains("diff") && !c.script.contains("--no-index") && files == 2
}
fn dni_f(c: &Cmd) -> Vec<String> {
    one(replace_argument(&c.script, "diff", "diff --no-index"))
}

fn fstash_m(c: &Cmd) -> bool {
    g(c) && c.parts.len() > 1 && c.parts[1] == "stash" && c.output.contains("usage:")
}
fn fstash_f(c: &Cmd) -> Vec<String> {
    let cmds: Vec<String> = ["apply", "branch", "clear", "drop", "list", "pop", "save", "show"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let sc = match c.parts.get(2) {
        Some(s) => s.clone(),
        None => return vec![],
    };
    match get_closest(&sc, &cmds) {
        Some(f) => one(replace_argument(&c.script, &sc, &f)),
        None => {
            let mut p = c.parts.clone();
            p.insert(2, "save".into());
            one(p.join(" "))
        }
    }
}

fn flag_bad(c: &Cmd) -> Option<String> {
    between(&c.output, "fatal: bad flag '", "' used after filename")
        .or_else(|| between(&c.output, "fatal: option '", "' must come before non-option arguments"))
        .map(|s| s.to_string())
}
fn flag_m(c: &Cmd) -> bool {
    g(c) && flag_bad(c).is_some()
}
fn flag_f(c: &Cmd) -> Vec<String> {
    let bad = match flag_bad(c) {
        Some(b) => b,
        None => return vec![],
    };
    let mut p = c.parts.clone();
    let bi = match p.iter().position(|x| *x == bad) {
        Some(i) => i,
        None => return vec![],
    };
    let fi = match (0..bi).rev().find(|&i| !p[i].starts_with('-')) {
        Some(i) => i,
        None => return vec![],
    };
    p.swap(bi, fi);
    one(p.join(" "))
}

fn help_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("help") && c.output.contains(" is aliased to ")
}
fn help_f(c: &Cmd) -> Vec<String> {
    let mut it = c.output.splitn(3, '`');
    it.next();
    it.next();
    match it.next() {
        Some(r) => {
            let a = r.split('\'').next().unwrap_or("").split(' ').next().unwrap_or("");
            one(format!("git help {}", a))
        }
        None => vec![],
    }
}

const HOOKED: [&str; 3] = ["am", "commit", "push"];
fn hook_m(c: &Cmd) -> bool {
    g(c) && HOOKED.iter().any(|h| has(c, h))
}
fn hook_f(c: &Cmd) -> Vec<String> {
    match HOOKED.iter().find(|h| has(c, h)) {
        Some(h) => one(replace_argument(&c.script, h, &format!("{} --no-verify", h))),
        None => vec![],
    }
}

fn lfs_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("lfs") && c.output.contains("Did you mean this?")
}
fn lfs_f(c: &Cmd) -> Vec<String> {
    let broken = match between(&c.output, "Error: unknown command \"", "\" for \"git-lfs\"") {
        Some(b) => b.to_string(),
        None => return vec![],
    };
    let seps = ["Did you mean", " for usage."];
    let mut on = false;
    let mut matched = Vec::new();
    for l in c.output.split('\n') {
        if seps.iter().any(|s| l.contains(s)) {
            on = true;
        } else if on && !l.is_empty() {
            matched.push(l.trim().to_string());
        }
    }
    replace_command(c, &broken, &matched)
}

fn mm_m(c: &Cmd) -> bool {
    g(c) && (c.output.contains("'master'") || c.output.contains("'main'"))
}
fn mm_f(c: &Cmd) -> Vec<String> {
    if c.output.contains("'master'") {
        one(c.script.replace("master", "main"))
    } else {
        one(c.script.replace("main", "master"))
    }
}

fn merge_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("merge") && c.output.contains(" - not something we can merge") && c.output.contains("Did you mean this?")
}
fn merge_f(c: &Cmd) -> Vec<String> {
    let unknown = match between(&c.output, "merge: ", " - not something we can merge") {
        Some(u) => u,
        None => return vec![],
    };
    let remote = match c.output.split("Did you mean this?\n\t").nth(1).and_then(|r| r.split('\n').next()) {
        Some(r) => r,
        None => return vec![],
    };
    one(replace_argument(&c.script, unknown, remote))
}

fn mu_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("merge") && c.output.contains("fatal: refusing to merge unrelated histories")
}
fn mu_f(c: &Cmd) -> Vec<String> {
    one(format!("{} --allow-unrelated-histories", c.script))
}

fn pclone_m(c: &Cmd) -> bool {
    g(c)
        && c.output.contains("fatal: Not a git repository")
        && c.output.contains("Stopping at filesystem boundary (GIT_DISCOVERY_ACROSS_FILESYSTEM not set).")
}
fn pclone_f(c: &Cmd) -> Vec<String> {
    one(replace_argument(&c.script, "pull", "clone"))
}

fn punc_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("pull") && (c.output.contains("You have unstaged changes") || c.output.contains("contains uncommitted changes"))
}
fn punc_f(_: &Cmd) -> Vec<String> {
    one("git stash && git pull && git stash pop".into())
}

fn pdb_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("push") && c.output.contains("The upstream branch of your current branch does not match")
}
fn pdb_f(c: &Cmd) -> Vec<String> {
    for l in c.output.lines() {
        if l.starts_with(' ') {
            let t = l.trim_start_matches(' ');
            if let Some(r) = t.strip_prefix("git push ") {
                let w: Vec<&str> = r.split_whitespace().collect();
                if w.len() >= 2 {
                    return one(format!("git push {} {}", w[0], w[1]));
                }
            }
        }
    }
    vec![]
}

fn pforce_m(c: &Cmd) -> bool {
    g(c)
        && c.script.contains("push")
        && c.output.contains("! [rejected]")
        && c.output.contains("failed to push some refs to")
        && c.output.contains("Updates were rejected because the tip of your current branch is behind")
}
fn pforce_f(c: &Cmd) -> Vec<String> {
    one(replace_argument(&c.script, "push", "push --force-with-lease"))
}

fn ppull_m(c: &Cmd) -> bool {
    g(c)
        && c.script.contains("push")
        && c.output.contains("! [rejected]")
        && c.output.contains("failed to push some refs to")
        && (c.output.contains("Updates were rejected because the tip of your current branch is behind")
            || c.output.contains("Updates were rejected because the remote contains work that you do"))
}
fn ppull_f(c: &Cmd) -> Vec<String> {
    one(and(&replace_argument(&c.script, "push", "pull"), &c.script))
}

fn pwc_m(c: &Cmd) -> bool {
    if !g(c) {
        return false;
    }
    let k = "src refspec ";
    let mut s = c.output.as_str();
    while let Some(i) = s.find(k) {
        let r = &s[i + k.len()..];
        let w = r.chars().take_while(|ch| ch.is_alphanumeric() || *ch == '_').count();
        if w > 0 && r[w..].starts_with(" does not match any") {
            return true;
        }
        s = r;
    }
    false
}
fn pwc_f(c: &Cmd) -> Vec<String> {
    one(and("git commit -m \"Initial commit\"", &c.script))
}

fn rmd_m(c: &Cmd) -> bool {
    g(c)
        && c.script.contains(" rebase")
        && c.output.contains("It seems that there is already a rebase-merge directory")
        && c.output.contains("I wonder if you are in the middle of another rebase")
}
fn rmd_f(c: &Cmd) -> Vec<String> {
    let lines: Vec<&str> = c.output.split('\n').collect();
    let mut list: Vec<String> = vec!["git rebase --continue".into(), "git rebase --abort".into(), "git rebase --skip".into()];
    if lines.len() >= 4 {
        list.push(lines[lines.len() - 4].trim().to_string());
    }
    close_matches(&c.script, &list, 4, 0.0)
}

fn rnc_m(c: &Cmd) -> bool {
    g(c) && has(c, "rebase") && has(c, "--continue") && c.output.contains("No changes - did you forget to use 'git add'?")
}
fn rnc_f(_: &Cmd) -> Vec<String> {
    one("git rebase --skip".into())
}

fn rdel_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("remote delete")
}
fn rdel_f(c: &Cmd) -> Vec<String> {
    one(c.script.replacen("delete", "remove", 1))
}

fn rsu_m(c: &Cmd) -> bool {
    g(c) && c.script.contains("set-url") && c.output.contains("fatal: No such remote")
}
fn rsu_f(c: &Cmd) -> Vec<String> {
    one(replace_argument(&c.script, "set-url", "add"))
}

fn rm_variants(c: &Cmd, flags: &[&str]) -> Vec<String> {
    let idx = match c.parts.iter().position(|p| p == "rm") {
        Some(i) => i + 1,
        None => return vec![],
    };
    flags
        .iter()
        .map(|f| {
            let mut p = c.parts.clone();
            p.insert(idx, f.to_string());
            p.join(" ")
        })
        .collect()
}
fn rmlm_m(c: &Cmd) -> bool {
    g(c)
        && c.script.contains(" rm ")
        && c.output.contains("error: the following file has local modifications")
        && c.output.contains("use --cached to keep the file, or -f to force removal")
}
fn rmlm_f(c: &Cmd) -> Vec<String> {
    rm_variants(c, &["--cached", "-f"])
}
fn rmst_m(c: &Cmd) -> bool {
    g(c)
        && c.script.contains(" rm ")
        && c.output.contains("error: the following file has changes staged in the index")
        && c.output.contains("use --cached to keep the file, or -f to force removal")
}
fn rmrec_m(c: &Cmd) -> bool {
    g(c) && c.script.contains(" rm ") && c.output.contains("fatal: not removing '") && c.output.contains("' recursively without -r")
}
fn rmrec_f(c: &Cmd) -> Vec<String> {
    rm_variants(c, &["-r"])
}

fn spop_m(c: &Cmd) -> bool {
    g(c)
        && c.script.contains("stash")
        && c.script.contains("pop")
        && c.output.contains("Your local changes to the following files would be overwritten by merge")
}
fn spop_f(_: &Cmd) -> Vec<String> {
    one("git add --update && git stash pop && git reset .".into())
}

fn tag_m(c: &Cmd) -> bool {
    g(c) && has(c, "tag") && c.output.contains("already exists")
}
fn tag_f(c: &Cmd) -> Vec<String> {
    one(replace_argument(&c.script, "tag", "tag --force"))
}

fn dash_m(c: &Cmd) -> bool {
    g(c) && c.output.contains("error: did you mean `") && c.output.contains("` (with two dashes ?)")
}
fn dash_f(c: &Cmd) -> Vec<String> {
    match c.output.split('`').nth(1) {
        Some(to) if !to.is_empty() => one(replace_argument(&c.script, &to[1..], to)),
        _ => vec![],
    }
}

macro_rules! r {
    ($n:expr, $p:expr, $m:expr, $f:expr) => {
        Rule { name: $n, priority: $p, matches: $m, fix: $f }
    };
}

pub fn all() -> Vec<Rule> {
    vec![
        r!("git_add_force", 1000, add_force_m, add_force_f),
        r!("git_bisect_usage", 1000, bisect_m, bisect_f),
        r!("git_branch_0flag", 1000, b0_m, b0_f),
        r!("git_branch_delete_checked_out", 1000, bdco_m, bdco_f),
        r!("git_branch_exists", 1000, bex_m, bex_f),
        r!("git_branch_list", 1000, blist_m, blist_f),
        r!("git_clone_git_clone", 1000, cgc_m, cgc_f),
        r!("git_clone_missing", 1000, clone_missing_m, clone_missing_f),
        r!("git_commit_add", 1000, cadd_m, cadd_f),
        r!("git_commit_reset", 1000, creset_m, creset_f),
        r!("git_diff_no_index", 1000, dni_m, dni_f),
        r!("git_fix_stash", 1000, fstash_m, fstash_f),
        r!("git_flag_after_filename", 1000, flag_m, flag_f),
        r!("git_help_aliased", 1000, help_m, help_f),
        r!("git_hook_bypass", 1100, hook_m, hook_f),
        r!("git_lfs_mistype", 1000, lfs_m, lfs_f),
        r!("git_main_master", 1200, mm_m, mm_f),
        r!("git_merge", 1000, merge_m, merge_f),
        r!("git_merge_unrelated", 1000, mu_m, mu_f),
        r!("git_pull_clone", 1000, pclone_m, pclone_f),
        r!("git_pull_uncommitted_changes", 1000, punc_m, punc_f),
        r!("git_push_different_branch_names", 1000, pdb_m, pdb_f),
        r!("git_push_force", 1000, pforce_m, pforce_f),
        r!("git_push_pull", 1000, ppull_m, ppull_f),
        r!("git_push_without_commits", 1000, pwc_m, pwc_f),
        r!("git_rebase_merge_dir", 1000, rmd_m, rmd_f),
        r!("git_rebase_no_changes", 1000, rnc_m, rnc_f),
        r!("git_remote_delete", 1000, rdel_m, rdel_f),
        r!("git_remote_seturl_add", 1000, rsu_m, rsu_f),
        r!("git_rm_local_modifications", 1000, rmlm_m, rmlm_f),
        r!("git_rm_recursive", 1000, rmrec_m, rmrec_f),
        r!("git_rm_staged", 1000, rmst_m, rmlm_f),
        r!("git_stash_pop", 900, spop_m, spop_f),
        r!("git_tag_force", 1000, tag_m, tag_f),
        r!("git_two_dashes", 1000, dash_m, dash_f),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fx(r: fn(&Cmd) -> Vec<String>, s: &str, o: &str) -> Vec<String> {
        r(&Cmd::new(s, o))
    }
    #[test]
    fn t_basic() {
        assert_eq!(fx(add_force_f, "git add dist/*.js", ""), vec!["git add --force dist/*.js"]);
        assert!(commit_ok());
        assert_eq!(fx(tag_f, "git tag alert", "already exists"), vec!["git tag --force alert"]);
        assert_eq!(fx(rmlm_f, "git rm foo", ""), vec!["git rm --cached foo", "git rm -f foo"]);
        assert_eq!(fx(rmrec_f, "git rm -f foo", ""), vec!["git rm -r -f foo"]);
        assert_eq!(fx(dash_f, "git add -patch", "error: did you mean `--patch` (with two dashes ?)"), vec!["git add --patch"]);
        assert_eq!(fx(fstash_f, "git stash opp", "usage:"), vec!["git stash pop"]);
        assert_eq!(fx(fstash_f, "git stash", "usage:"), Vec::<String>::new());
        assert_eq!(fx(flag_f, "git log readme.txt -p", "fatal: bad flag '-p' used after filename"), vec!["git log -p readme.txt"]);
        assert_eq!(fx(bex_f, "git branch foo", "fatal: A branch named 'foo' already exists.")[4], "git checkout foo");
        assert!(clone_missing_m(&Cmd::new("https://github.com/nvbn/thefuck.git", "No such file or directory")));
        assert!(!clone_missing_m(&Cmd::new("foo", "No such file or directory")));
    }
    fn commit_ok() -> bool {
        cadd_m(&Cmd::new("git commit -m x", "no changes added to commit"))
    }
}
