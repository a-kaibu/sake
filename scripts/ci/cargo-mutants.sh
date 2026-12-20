#!/bin/sh
# cargo-mutants 27.1.0 を入れる (無いか版が違うときだけ)。CI は ~/.cargo/bin/cargo-mutants を actions/cache で
# 版ごとに残すので、ソースから作る (1〜2 分) のは鍵が変わったときだけ。
set -eu
cargo mutants --version 2>/dev/null | grep -q '27\.1\.0' || cargo install --locked cargo-mutants --version 27.1.0
