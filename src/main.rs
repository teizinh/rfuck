mod brain;
mod command;
mod rules;
mod rules_a;
mod rules_b;
mod rules_c;
mod rules_d;
mod rules_distros;
mod shell;
mod ui;
mod utils;

use command::{run_capture, Cmd};
use std::env;
use std::process::exit;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    eprintln!(
        "usage: rfuck [-h] [-v] [-a [custom-alias-name]] [-y] [-r] [-d] [command ...]\n\n\
Corrects your previous console command.\n\n\
  -v, --version   show version\n  -a, --alias     print shell alias (default name: fuck)\n  -y, --yes       execute fixed command without confirmation\n  -r, --repeat    (accepted for compatibility)\n  -d, --debug     debug output\n  -l, --list      list rules"
    );
}

fn main() {
    if env::var("RF_RUNNING").is_ok() {
        eprintln!("rfuck: refusing to run recursively");
        exit(2);
    }
    let mut args: Vec<String> = env::args().skip(1).collect();
    if let Some(p) = args.iter().position(|a| a == "RFUCK_ARGUMENT_PLACEHOLDER") {
        let tail = args.split_off(p + 1);
        args.truncate(p);
        let mut all = args;
        all.extend(tail);
        args = all;
    }
    let mut yes = env::var("RFUCK_REQUIRE_CONFIRMATION").map(|v| v == "false").unwrap_or(false);
    let mut debug = false;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                usage();
                return;
            }
            "-v" | "--version" => {
                eprintln!("rFuck {} using Rust", VERSION);
                return;
            }
            "-l" | "--list" => {
                for r in rules::all() {
                    println!("{}", r.name);
                }
                return;
            }
            "-a" | "--alias" => {
                let name = args.get(i + 1).filter(|n| !n.starts_with('-')).cloned().unwrap_or_else(|| env::var("RF_ALIAS").unwrap_or("fuck".into()));
                println!("{}", shell::app_alias(&name, &shell::shell_name()));
                return;
            }
            "-y" | "--yes" | "--yeah" | "--hard" => yes = true,
            "-r" | "--repeat" => {}
            "-d" | "--debug" => debug = true,
            _ => {
                rest = args[i..].to_vec();
                break;
            }
        }
        i += 1;
    }

    let script = if rest.is_empty() {
        match shell::previous_command() {
            Some(s) => s,
            None => {
                eprintln!("Seems like rfuck alias isn't configured!\nPlease put {} in your shell config and restart your shell.", "eval \"$(rfuck --alias)\"");
                exit(1);
            }
        }
    } else {
        rest.join(" ")
    };
    let script = shell::expand_aliases(&script);

    let output = match run_capture(&script, 3) {
        Some(o) => o,
        None => {
            eprintln!("Timed out re-running command.");
            String::new()
        }
    };
    let cmd = Cmd::new(&script, &output);
    if debug {
        eprintln!("Command: {:?}", cmd);
    }

    let mut brain = brain::Brain::load();
    let mut cands: Vec<(i32, String)> = Vec::new();
    for (p, s) in brain.suggest(&cmd) {
        if s != cmd.script && !cands.iter().any(|(_, x)| *x == s) {
            cands.push((p, s));
        }
    }
    for r in rules::all() {
        if debug { eprintln!("trying {}", r.name); }
        if (r.matches)(&cmd) {
            if debug {
                eprintln!("Rule matched: {}", r.name);
            }
            for (k, c) in (r.fix)(&cmd).into_iter().enumerate() {
                if c != cmd.script && !cands.iter().any(|(_, x)| *x == c) {
                    cands.push((r.priority * (k as i32 + 1), c));
                }
            }
        }
    }
    brain.rerank(&script, &mut cands);
    cands.sort_by_key(|(p, _)| *p);
    let list: Vec<String> = cands.into_iter().map(|(_, c)| c).collect();
    if list.is_empty() {
        eprintln!("No fucks given");
        exit(1);
    }
    match ui::select(&list, !yes) {
        ui::Choice::Run(i) => {
            brain.learn(&script, &list[i]);
            println!("{}", list[i]);
        }
        ui::Choice::Abort => exit(1),
    }
}
