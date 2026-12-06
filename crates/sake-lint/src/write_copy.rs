//! Windows はイメージの書き込める節を書くまでの写し (PAGE_WRITECOPY) として置き、最初の書き込みで私有の
//! PAGE_READWRITE にする (guest/imgwrite.golden)。sake は書き込める節をそのまま書ける権限で置いていたので、
//! どのページが書かれたかを答えられず、krkr2 の `VirtualQuery` で止まった。
//!
//! 写しを保つ口が全て揃っていること:
//! - crates/sake/src/load.rs: 書き込める節を `shared(` の権限で置き、`defer_copy(` で覚える。
//! - crates/sake/src/mem.rs: 基準の経路が写しへの書き込みを許し (`copy_span(`)、書いたら `.wrote(` で移す。
//! - 実行の一区切り (run.rs の `fn slice`) とメモリへのアクセス (win/env.rs の `fn mem`) の後で
//!   `settle_copies(` を呼び、速い経路が直に書ける権限へ戻す。
//! - crates/sake/src/win/vm.rs は書き込めるイメージのページを扱わない使い方にしない。

use crate::{Repo, Report, Rule};

/// (ファイル、関数の始まり (空ならファイル全体)、要る印、理由)。
const NEEDED: [(&str, &str, &str, &str); 6] = [
    ("crates/sake/src/load.rs", "pub fn place(", "shared(prot)", "書き込める節は書き込みを除いた権限で置く"),
    ("crates/sake/src/load.rs", "pub fn place(", "defer_copy(", "書き込める節のページを写しとして覚える"),
    ("crates/sake/src/mem.rs", "fn walk(", "copy_span(", "基準の経路が写しへの書き込みを許す"),
    ("crates/sake/src/mem.rs", "fn walk(", ".wrote(", "書いた写しを「書いた」へ移す"),
    ("crates/sake/src/run.rs", "fn slice(", "settle_copies(", "実行の一区切りの後で書いた写しの権限を戻す"),
    ("crates/sake/src/win/env.rs", "pub fn mem<", "settle_copies(", "メモリへのアクセスの後で書いた写しの権限を戻す"),
];

/// 扱わない使い方にしてはならない場合。
const REFUSED: (&str, &str) = ("crates/sake/src/win/vm.rs", "\"イメージの書き込めるページ\"");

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
    let (file, case) = REFUSED;
    for (at, line) in repo.text(file).lines().enumerate() {
        if line.contains(case) {
            report.add(file, at.saturating_add(1), "イメージの書き込めるページは書くまでの写しで答える (guest/imgwrite.golden)。扱わない使い方にしない");
        }
    }
}

/// 自己試験: 書き込める節を書いた後の権限で置く。
fn map_writable(repo: &mut Repo) {
    repo.edit("crates/sake/src/load.rs", |text| text.replacen("env.map(process, range, shown, shared(prot))?", "env.map(process, range, shown, prot)?", 1));
}

/// 自己試験: 実行の一区切りの後で権限を戻さない。
fn no_settle_after_slice(repo: &mut Repo) {
    repo.edit("crates/sake/src/run.rs", |text| text.replacen("        self.backings.settle_copies(&mut self.kernel)?;\n", "", 1));
}

/// 自己試験: 書いた写しを移さない。
fn never_moved(repo: &mut Repo) {
    repo.edit("crates/sake/src/mem.rs", |text| text.replacen("self.backings.copies.wrote(self.process, fault_addr);", "", 1));
}

/// 自己試験: 書き込めるイメージのページを扱わない使い方に戻す。
fn refuse_again(repo: &mut Repo) {
    repo.append(REFUSED.0, &format!("\nconst _CASE: &str = {};\n", REFUSED.1));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 4] = [map_writable, no_settle_after_slice, never_moved, refuse_again];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "write-copy",
    about: "イメージの書き込める節は書くまでの写しで置き、書いたら私有にして権限を戻す口が揃っている",
    check: write_copy,
    breaks: &BREAKS,
};
