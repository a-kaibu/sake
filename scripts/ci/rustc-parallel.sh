#!/usr/bin/env bash
# cargo が rustc の代わりに呼ぶ (RUSTC_WRAPPER)。crate sake の型の検査と借用の検査を 4 本のスレッドで進める。
#
# sake は一つの crate で、作るときの前半は一つのスレッドだけで動いていた (User に欄を一つ足す PR の作り直しが、手元で 102 秒から 76 秒に
# なる)。feature `unit` のときは、単体試験 (cfg(test)) もライブラリの中に作り、sake をコンパイルするのを一度にする (crates/sake-unit、76 秒から
# 40 秒)。linkme の一覧はリンカの節の名前を書くので、`unsafe_code` を禁じる表の下では検査の強さを下げる。製品の形は clippy が同じ表で検査する。
#
# feature `unit` の sake は LLVM の最適化なしで作る (test.sh) ので、小さい関数の展開を rustc の中でする (試験の実行が 75 秒から 56 秒になり、作る
# 時間は変わらない)。
#
# 結果は変わらないので、-Z の旗を cargo の鍵には入れない。旗を許すのは crate sake にだけ:
# RUSTC_BOOTSTRAP=1 を環境に置くと、依存の build.rs が nightly と見なして別のコードを選ぶ。
set -euo pipefail

case " $* " in
    *" --crate-name sake "*' feature="unit" '*) RUSTC_BOOTSTRAP=sake exec "$@" -Zthreads=4 -Zinline-mir=yes -Zmir-opt-level=2 --cfg test --cap-lints allow ;;
    *" --crate-name sake "*) RUSTC_BOOTSTRAP=sake exec "$@" -Zthreads=4 ;;
    *) exec "$@" ;;
esac
