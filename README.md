# rFuck 🤬🦀

A Rust port of [thefuck](https://github.com/nvbn/thefuck) for Debian/Ubuntu. Corrects your previous console command.

    cargo install --path .
    echo 'eval "$(rfuck --alias)"' >> ~/.bashrc   # or zsh; fish: rfuck --alias | source

Then type `fuck` after a failed command. Options: `-y` no confirmation, `-l` list rules, `-d` debug.
Set `RFUCK_REQUIRE_CONFIRMATION=false` to skip confirmation.
Rules live in `src/rules.rs` (each is a `matches` + `fix` function pair).
