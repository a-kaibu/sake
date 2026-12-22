#!/usr/bin/env bash
# cargo が rustc の代わりに呼ぶ (RUSTC_WRAPPER)。crate sake の型の検査と借用の検査を 4 本のスレッドで進める。
#
# sake は一つの crate で試験の分と合わせて二度作り、どちらもその前半は一つのスレッドだけで動いていた (User に欄を一つ足す PR の
# 作り直しが、手元で 102 秒から 76 秒になる)。結果は変わらないので、-Z の旗を cargo の鍵には入れない。旗を許すのは crate sake にだけ:
# RUSTC_BOOTSTRAP=1 を環境に置くと、依存の build.rs が nightly と見なして別のコードを選ぶ。
set -euo pipefail

case " $* " in
    *" --crate-name sake "*) RUSTC_BOOTSTRAP=sake exec "$@" -Zthreads=4 ;;
    *) exec "$@" ;;
esac
