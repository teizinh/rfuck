use std::collections::HashMap;
use std::env;

pub fn shell_name() -> String {
    env::var("RF_SHELL").unwrap_or_else(|_| {
        env::var("SHELL").unwrap_or_default().rsplit('/').next().unwrap_or("bash").to_string()
    })
}

pub fn app_alias(alias: &str, shell: &str) -> String {
    match shell {
        "zsh" => format!(
            r#"{a}() {{
    export RF_SHELL=zsh
    export RF_ALIAS={a}
    export RF_SHELL_ALIASES=$(alias)
    export RF_HISTORY="$(fc -ln -10)"
    RF_CMD=$(command rfuck RFUCK_ARGUMENT_PLACEHOLDER "$@") && eval "$RF_CMD"
    unset RF_HISTORY
    test -n "$RF_CMD" && print -s "$RF_CMD"
}}"#,
            a = alias
        ),
        "fish" => format!(
            r#"function {a} -d "Correct your previous console command"
    set -l fucked_up_command $history[1]
    env RF_SHELL=fish RF_ALIAS={a} RF_HISTORY=$fucked_up_command rfuck $fucked_up_command RFUCK_ARGUMENT_PLACEHOLDER $argv | read -l unfucked_command
    if [ "$unfucked_command" != "" ]
        eval $unfucked_command
        builtin history delete --exact --case-sensitive -- $fucked_up_command
        builtin history merge
    end
end"#,
            a = alias
        ),
        _ => format!(
            r#"{a} () {{
    export RF_SHELL=bash
    export RF_ALIAS={a}
    export RF_SHELL_ALIASES=$(alias)
    export RF_HISTORY=$(fc -ln -10)
    RF_CMD=$(command rfuck RFUCK_ARGUMENT_PLACEHOLDER "$@") && eval "$RF_CMD"
    unset RF_HISTORY
    test -n "$RF_CMD" && history -s "$RF_CMD"
}}"#,
            a = alias
        ),
    }
}

pub fn aliases() -> HashMap<String, String> {
    let mut m = HashMap::new();
    if let Ok(s) = env::var("RF_SHELL_ALIASES") {
        for line in s.lines() {
            let l = line.strip_prefix("alias ").unwrap_or(line);
            if let Some((k, v)) = l.split_once('=') {
                let v = v.trim();
                let v = v.trim_matches(|c| c == '\'' || c == '"');
                m.insert(k.trim().to_string(), v.to_string());
            }
        }
    }
    m
}

pub fn expand_aliases(script: &str) -> String {
    let al = aliases();
    let first = script.split_whitespace().next().unwrap_or("");
    match al.get(first) {
        Some(v) if !v.is_empty() => script.replacen(first, v, 1),
        _ => script.to_string(),
    }
}

pub fn previous_command() -> Option<String> {
    let alias = env::var("RF_ALIAS").unwrap_or_else(|_| "fuck".into());
    let hist = env::var("RF_HISTORY").ok()?;
    hist.lines()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !matches!(l.split_whitespace().next(), Some(w) if w == alias || w == "rfuck"))
        .map(|s| s.to_string())
}
