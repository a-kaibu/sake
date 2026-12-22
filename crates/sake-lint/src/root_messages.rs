//! 規則 `root-messages`: 根の署名の検査が知らせる文は、全て Windows 実機の出力に出ている。
//!
//! 文は crates/sake/src/win/d3d12/root/text.rs に書く。どの文も guest/d3d12root.c がその誤りを起こし、実機の文を
//! guest/d3d12root.golden に残している。ここは、text.rs の文字列の字句を差し込みの所 (`{..}`) と改行で切り、どの切れ端も
//! golden に出ることを確かめる。測っていない誤りの文を足すと止まる。
//!
//! 数を書く所 (`{value}` など) は、その前の切れ端の後に 2 の 31 乗以上の数か負の数が出ることも確かめる。符号の付け方は
//! 小さい数では違いが見えない (MaxAnisotropy だけが符号付き)。

use crate::{Repo, Report, Rule};

/// 文の置き場所。
const TEXT: &str = "crates/sake/src/win/d3d12/root/text.rs";
/// 実機の出力。
const GOLDEN: &str = "guest/d3d12root.golden";
/// 数の書き方の切れ端のように短く、どこにでも出る切れ端は照らさない (これより短いもの)。
const LEAST: usize = 5;

/// 数でないか、いつも小さい番号の差し込みの名前 (known は検査を通った 1 から 7 の見える段、old は組み立てた文)。
const SMALL: [&str; 9] = ["known", "old", "parameter", "slot", "sampler", "seen", "class", "tail", "sign"];
/// 符号の付け方で書き方が変わる初めの数。
const LARGE: u32 = 0x8000_0000;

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

/// 文 `text` の、数を十進で書く所のすぐ前の切れ端。
fn before_numbers(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut parts = text.split('{');
    let mut before = parts.next().unwrap_or("");
    for part in parts {
        let Some((name, after)) = part.split_once('}') else { break };
        if !name.is_empty() && !name.contains(':') && !SMALL.contains(&name) {
            found.push(before);
        }
        before = after;
    }
    found
}

/// `golden` の中の `before` のすぐ後に、負の数か [`LARGE`] 以上の数があるか。
fn followed_by_large(golden: &str, before: &str) -> bool {
    golden.split(before).skip(1).any(|after| {
        let digits = after.split(|c: char| !c.is_ascii_digit()).next().unwrap_or("");
        after.starts_with('-') || digits.parse::<u32>().is_ok_and(|number| number >= LARGE)
    })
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
        for before in literals(line).into_iter().flat_map(before_numbers) {
            if !followed_by_large(golden, before) {
                report.add(TEXT, at.saturating_add(1), format!("`{before}` の後の数の、2 の 31 乗以上の書き方を {GOLDEN} で測っていない (guest/d3d12root.c の large に足す)"));
            }
        }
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

/// 自己試験: 大きな数を書いた行を消す (符号の付け方が分からなくなる)。
fn only_small_numbers(repo: &mut Repo) {
    repo.edit(GOLDEN, |text| text.lines().filter(|line| !line.starts_with("large.anisotropy")).collect::<Vec<_>>().join("\n"));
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
    breaks: &[reworded, reworded_after, only_small_numbers, unmeasured],
};
