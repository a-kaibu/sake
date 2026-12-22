//! 規則 `guest-option-size`: ゲストは getsockopt を guest/sock.h の `ask_option` だけから呼ぶ。
//!
//! getsockopt は渡した長さの分だけ書き込みうる。guest/sockend.c が 4 バイトの置き場に長さ 8 を渡し、隣の長さの変数が 0 に
//! 書き換えられて、Windows の答えが翻訳の置き方で変わった。`ask_option` は置き場より長い長さの呼び出しを翻訳できなくする
//! (sake-guestbuild の試験 `an_option_longer_than_its_buffer_does_not_compile` が確かめる)。この規則は、その口を通らない
//! 呼び出しと、口の検査を外すことを止める。

use crate::{Repo, Report, Rule};

/// 口のあるヘッダ。
const SOCK_H: &str = "guest/sock.h";
/// 口の検査。
const CHECKED: &str = "diagnose_if((unsigned int)size > __builtin_object_size(value, 0)";

/// getsockopt を直に使うゲストが無く、口が長さを確かめる。
fn option_size(repo: &Repo, report: &mut Report) {
    if !repo.text(SOCK_H).contains(CHECKED) {
        report.add(SOCK_H, 1, "ask_option が置き場の大きさと長さを比べていない");
    }
    for extension in [".c", ".h"] {
        for (path, text) in repo.under("guest/", extension) {
            if path == SOCK_H {
                continue;
            }
            for (at, line) in text.lines().enumerate() {
                if line.contains("getsockopt(") {
                    report.add(path, at.saturating_add(1), "getsockopt を直に呼んでいる: guest/sock.h の ask_option (置き場より長い長さは翻訳できない) を使う");
                }
            }
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-option-size",
    kind: crate::Kind::Structure,
    about: "ゲストは getsockopt を guest/sock.h の ask_option だけから呼び、ask_option は置き場より長い長さを翻訳できなくする",
    check: option_size,
    breaks: &[
        |repo| repo.append("guest/sockend.c", "static int broken(SOCKET made, DWORD *got, int *length) { return getsockopt(made, 0xFFFF, 0x1008, got, length); }\n"),
        |repo| repo.edit(SOCK_H, |text| text.replacen("(unsigned int)size > __builtin_object_size(value, 0)", "size < 0", 1)),
    ],
};
