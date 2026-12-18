//! Windows はイメージの書き込める節を書くまでの写し (PAGE_WRITECOPY) として置き、最初の書き込みで私有の
//! PAGE_READWRITE にする (guest/imgwrite.golden)。sake は書き込める節をそのまま書ける権限で置いていたので、
//! どのページが書かれたかを答えられず、krkr2 の `VirtualQuery` で止まった。
//!
//! 写しを保つ口が全て揃っていること:
//! - crates/sake/src/load.rs: 書き込める節のページを `defer_copies(` で覚える。
//! - crates/sake/src/mem.rs: 基準の経路が書いたページを `.wrote(` で消す。最初の書き込みは必ずここを通る。
//! - kome の権限を書き込みを除いたものにしない (`settle_copies`・`shared(` を作らない): 書くまで全ての
//!   書き込みが遅い経路を通り、性能のゲート (compute_v8.memory_calls) に落ちた。
//! - crates/sake/src/win/kernel32/vm.rs は書き込めるイメージのページを扱わない使い方にしない。

use crate::{Repo, Report, Rule};

/// (ファイル、関数の始まり (空ならファイル全体)、要る印、理由)。
const NEEDED: [(&str, &str, &str, &str); 2] = [
    ("crates/sake/src/load.rs", "pub fn place(", "defer_copies(", "書き込める節のページを写しとして覚える"),
    ("crates/sake/src/mem.rs", "fn walk(", ".wrote(", "基準の経路が書いた写しのページを消す"),
];

/// 作ってはならない口 (写しのページを kome で書けない権限にして、書くたびに遅い経路を通す)。
const SLOW: [&str; 2] = ["fn settle_copies(", "fn shared("];

/// 扱わない使い方にしてはならない場合。
const REFUSED: (&str, &str) = ("crates/sake/src/win/kernel32/vm.rs", "\"イメージの書き込めるページ\"");

/// 関数 `start` の本体 (次の同じ字下げの `}` まで)。
fn body<'a>(text: &'a str, start: &str) -> Option<Vec<&'a str>> {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|line| line.contains(start))?;
    let head = lines.get(at)?;
    let indent = head.len().saturating_sub(head.trim_start().len());
    let close = format!("{}}}", " ".repeat(indent));
    let mut out = Vec::new();
    for line in lines.iter().skip(at.saturating_add(1)) {
        if *line == close {
            return Some(out);
        }
        out.push(*line);
    }
    None
}

/// 写しを保つ口が揃っている。
pub fn write_copy(repo: &Repo, report: &mut Report) {
    for (file, start, mark, why) in NEEDED {
        let found = body(repo.text(file), start).is_some_and(|lines| lines.iter().any(|line| !line.trim_start().starts_with("//") && line.contains(mark)));
        if !found {
            report.add(file, 1, format!("{start} の中に {mark} が無い: {why} (guest/imgwrite.golden の書くまでの写し)"));
        }
    }
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        for (at, line) in text.lines().enumerate() {
            if SLOW.iter().any(|mark| line.contains(mark)) {
                report.add(path, at.saturating_add(1), "写しのページを kome で書けない権限にしない (書くまで全ての書き込みが遅い経路を通る)。最初の書き込みは基準の経路で覚える");
            }
        }
    }
    let (file, case) = REFUSED;
    for (at, line) in repo.text(file).lines().enumerate() {
        if line.contains(case) {
            report.add(file, at.saturating_add(1), "イメージの書き込めるページは書くまでの写しで答える (guest/imgwrite.golden)。扱わない使い方にしない");
        }
    }
}

/// 自己試験: 書き込める節のページを覚えない。
fn never_deferred(repo: &mut Repo) {
    repo.edit("crates/sake/src/load.rs", |text| text.replacen("    env.defer_copies(process, backing, base, copies);\n", "    drop(copies);\n", 1));
}

/// 自己試験: 権限を戻す口を作る。
fn slow_copies(repo: &mut Repo) {
    repo.append("crates/sake/src/copies.rs", &format!("\npub {}) {{}}\n", SLOW[0]));
}

/// 自己試験: 書いた写しを移さない。
fn never_moved(repo: &mut Repo) {
    repo.edit("crates/sake/src/mem.rs", |text| text.replacen("self.backings.copies.wrote(backing, offset, piece);", "", 1));
}

/// 自己試験: 書き込めるイメージのページを扱わない使い方に戻す。
fn refuse_again(repo: &mut Repo) {
    repo.append(REFUSED.0, &format!("\nconst _CASE: &str = {};\n", REFUSED.1));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 4] = [never_deferred, slow_copies, never_moved, refuse_again];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "write-copy",
    kind: crate::Kind::Pin,
    about: "イメージの書き込める節のページを書くまでの写しとして覚え、基準の経路の最初の書き込みで消す (kome の権限は変えない)",
    check: write_copy,
    breaks: &BREAKS,
};
