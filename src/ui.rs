use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

pub enum Choice {
    Run(usize),
    Abort,
}

fn stty(args: &[&str]) {
    let tty = OpenOptions::new().read(true).open("/dev/tty");
    if let Ok(t) = tty {
        let _ = Command::new("stty").args(args).stdin(Stdio::from(t)).status();
    }
}

const BOLD: &str = "\x1b[1m";
const GREEN: &str = "\x1b[92m";
const BLUE: &str = "\x1b[34m";
const RESET: &str = "\x1b[0m";

pub fn select(cmds: &[String], confirm: bool) -> Choice {
    let mut tty = match OpenOptions::new().read(true).write(true).open("/dev/tty") {
        Ok(t) => t,
        Err(_) => return if confirm { Choice::Abort } else { Choice::Run(0) },
    };
    let mut idx = 0;
    let draw = |tty: &mut std::fs::File, i: usize| {
        let _ = write!(
            tty,
            "\r\x1b[K{}{}{}{} [{}enter{}/{}↑{}/{}↓{}/{}ctrl+c{}]",
            BOLD, GREEN, cmds[i], RESET, GREEN, RESET, BLUE, RESET, BLUE, RESET, "\x1b[31m", RESET
        );
        let _ = tty.flush();
    };
    if !confirm {
        let _ = writeln!(tty, "{}", cmds[0]);
        return Choice::Run(0);
    }
    stty(&["raw", "-echo"]);
    draw(&mut tty, idx);
    let mut res = Choice::Abort;
    let mut buf = [0u8; 8];
    loop {
        let n = match tty.read(&mut buf) {
            Ok(n) if n > 0 => n,
            _ => break,
        };
        match &buf[..n] {
            [b'\r'] | [b'\n'] => {
                res = Choice::Run(idx);
                break;
            }
            [3] | [4] | [27] => break,
            [27, b'[', b'A'] | [b'k'] => {
                idx = (idx + cmds.len() - 1) % cmds.len();
                draw(&mut tty, idx);
            }
            [27, b'[', b'B'] | [b'j'] => {
                idx = (idx + 1) % cmds.len();
                draw(&mut tty, idx);
            }
            _ => {}
        }
    }
    stty(&["sane"]);
    match res {
        Choice::Run(_) => {
            let _ = writeln!(tty, "\r");
        }
        Choice::Abort => {
            let _ = writeln!(tty, "\r\n\x1b[31mAborted\x1b[0m\r");
        }
    }
    res
}
