# rFuck 🤬🦀

[![CI](https://github.com/teizinh/rfuck/actions/workflows/ci.yml/badge.svg)](https://github.com/teizinh/rfuck/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/teizinh/rfuck)](https://github.com/teizinh/rfuck/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Made%20with-Rust-orange?logo=rust)

A fast, zero-dependency Rust port of [thefuck](https://github.com/nvbn/thefuck) tailored for **Debian / Ubuntu / Linux**. Corrects your previous console command in milliseconds.

## Features

- **Fast startup:** single native Rust binary (~5 ms startup vs ~400 ms in Python).
- **Zero runtime dependencies:** no Python or external crates required.
- **Debian / `sudo` ready:** handles `sudo` wrapping (`sudo aptgret updaye` -> `sudo apt-get update`), `apt`, `systemctl`, `git`, `docker`, `cargo`, `pip`, typos in `$PATH`, and more.
- **Multi-shell:** supports `bash`, `zsh`, and `fish`.

## Installation

### From GitHub Releases (x86_64 Linux)

```bash
curl -fsSL https://github.com/teizinh/rfuck/releases/latest/download/rfuck-v0.1.0-x86_64-unknown-linux-gnu.tar.gz -o rfuck.tar.gz
tar -xzf rfuck.tar.gz
sudo install -m 755 rfuck-v0.1.0-x86_64-unknown-linux-gnu/rfuck /usr/local/bin/rfuck
```

### From Source (Cargo)

```bash
cargo install --git https://github.com/teizinh/rfuck
```

## Shell Setup

Add to `~/.bashrc` (or `~/.zshrc`):

```bash
eval "$(rfuck --alias)"        # provides `fuck`
eval "$(rfuck --alias rfuck)"  # optional: also provides `rfuck`
```

For `fish`:

```fish
rfuck --alias | source
```

## Usage

Type `fuck` (or `rfuck`) right after a failed command:

```text
$ sudo aptgret updaye
sudo: aptgret: command not found
$ rfuck
sudo apt-get update [enter/↑/↓/ctrl+c]
```

Options:
- `-y`, `--yes` — run the first suggestion without confirmation (or set `RFUCK_REQUIRE_CONFIRMATION=false`)
- `-l`, `--list` — list all built-in rules
- `-d`, `--debug` — show debug info and matched rules

## License

MIT — Copyright (c) 2026 Salvador Teixeira Pontes ([@teizinh](https://github.com/teizinh)). Inspired by [nvbn/thefuck](https://github.com/nvbn/thefuck).
