# rFuck 🤬🦀

A Rust port of [thefuck](https://github.com/nvbn/thefuck) for Debian/Ubuntu. Corrects your previous console command.

    cargo install --path .
    echo 'eval "$(rfuck --alias)"' >> ~/.bashrc        # provides `fuck`
    echo 'eval "$(rfuck --alias rfuck)"' >> ~/.bashrc  # optional: also provides `rfuck`

Then type `fuck` (or `rfuck`) after a failed command. Options: `-y` no confirmation, `-l` list rules, `-d` debug.
Set `RFUCK_REQUIRE_CONFIRMATION=false` to skip confirmation.
Rules live in `src/rules.rs` (each is a `matches` + `fix` function pair).

## License

MIT — Copyright (c) 2026 Salvador Teixeira Pontes ([@teizinh](https://github.com/teizinh)). Inspired by [nvbn/thefuck](https://github.com/nvbn/thefuck).
