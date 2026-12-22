//! 規則 `root-messages`: 根の署名の検査が知らせる文は、全て Windows 実機の出力に出ている。
//!
//! 文は crates/sake/src/win/d3d12/root/text.rs に書く。どの文も guest/d3d12root.c がその誤りを起こし、実機の文を
//! guest/d3d12root.golden に残している。ここは、text.rs の文字列の字句を差し込みの所 (`{..}`) と改行で切り、どの切れ端も
//! golden に出ることを確かめる。測っていない誤りの文を足すと止まる。

use crate::{Repo, Report, Rule};

/// 文の置き場所。
const TEXT: &str = "crates/sake/src/win/d3d12/root/text.rs";
/// 実機の出力。
const GOLDEN: &str = "guest/d3d12root.golden";
/// 数の書き方の切れ端のように短く、どこにでも出る切れ端は照らさない (これより短いもの)。
const LEAST: usize = 5;

/// 行 `line` の文字列の字句の中身 (注釈の行は空)。文に引用符と逆斜線の組は無い。
fn literals(line: &str) -> Vec<&str> {
    if line.trim_start().starts_with("//") {
        return Vec::new();
    }
    line.split('"').skip(1).step_by(2).collect()
}

/// 文 `text` を差し込みの所と改行で切った切れ端。
fn pieces(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for part in text.split("\\n") {
        for piece in part.split('{') {
            found.push(piece.split_once('}').map_or(piece, |(_, after)| after));
        }
    }
    found
}

/// text.rs の文の切れ端は、全て golden にある。
fn root_messages(repo: &Repo, report: &mut Report) {
    for path in [TEXT, GOLDEN] {
        if !repo.has(path) {
            report.add(path, 1, "根の署名の知らせの文か、それを測った出力が無い");
            return;
        }
    }
    let golden = repo.text(GOLDEN);
    let mut compared = 0_usize;
    for (at, line) in repo.text(TEXT).lines().enumerate() {
        for piece in literals(line).into_iter().flat_map(pieces).filter(|piece| piece.len() >= LEAST) {
            compared = compared.saturating_add(1);
            if !golden.contains(piece) {
                report.add(TEXT, at.saturating_add(1), format!("`{piece}` が {GOLDEN} に無い (この文を出す誤りを guest/d3d12root.c で測る)"));
            }
        }
    }
    if compared == 0 {
        report.add(TEXT, 1, "知らせの文が一つも見つからない");
    }
}

/// 自己試験: 文の一語を変える。
fn reworded(repo: &mut Repo) {
    repo.edit(TEXT, |text| text.replace("NumDescriptors cannot be 0", "NumDescriptors must not be 0"));
}

/// 自己試験: 差し込みの後の文を変える。
fn reworded_after(repo: &mut Repo) {
    repo.edit(TEXT, |text| text.replace(" combined with other flag(s)", " mixed with other flag(s)"));
}

/// 自己試験: 実機の出力を消す。
fn unmeasured(repo: &mut Repo) {
    repo.remove(GOLDEN);
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "root-messages",
    kind: crate::Kind::Ledger,
    about: "根の署名の検査の知らせの文 (win/d3d12/root/text.rs) は、どれも Windows 実機の出力 guest/d3d12root.golden に出ている",
    check: root_messages,
    breaks: &[reworded, reworded_after, unmeasured],
};
