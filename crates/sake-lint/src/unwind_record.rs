//! RtlUnwind と例外の配送は、渡された例外の記録のうちフラグだけを書く (Windows 実機: guest/sehunwindro.golden)。
//!
//! 前は配送の状態を書き戻すたびに記録の全体を書き直していたので、読めて書けない記録 (実行ファイルの見出しなど) を
//! RtlUnwind に渡すとランタイムが「配送の状態へ書けない」で壊れた。実機は巻き戻しの印をフラグへ書き足すところで
//! 書き込みの access violation (引数 1 と記録 + 4) を上げる。
//!
//! - unwind.rs は渡された記録のフラグへ印を書き、書けなければゲストの access violation を上げる。
//! - dispatch.rs の save_block は記録のフラグ (記録 + 4) だけを書き、記録の全体を書き直さない。

use crate::{Repo, Report, Rule};

const UNWIND_RS: &str = "crates/sake/src/win/seh/unwind.rs";
const DISPATCH_RS: &str = "crates/sake/src/win/seh/dispatch.rs";

/// 渡された記録のフラグを書く行と、書けないときに上げる行。
const FLAGS_WRITE: &str = "mem.write(flags, &found.flags.to_le_bytes())";
const RAISE: &str = "return self.raise(env, thread, access_violation(frame.ret, fault));";
/// save_block が書くもの。
const FLAGS_ONLY: &str = "(block.record.wrapping_add(4), &record.flags.to_le_bytes())";
const WHOLE: &str = "(block.record, &record.bytes())";

/// 渡された記録はフラグだけを書く。
pub fn unwind_record(repo: &Repo, report: &mut Report) {
    let unwind = repo.text(UNWIND_RS);
    match (unwind.find(FLAGS_WRITE), unwind.find("self.save_block(env, at, &block, &found)?;")) {
        (Some(write), Some(save)) if write < save && unwind.get(write..save).is_some_and(|between| between.contains(RAISE)) => {}
        _ => report.add(UNWIND_RS, 1, "RtlUnwind が渡された記録のフラグへ印を書き、書けなければゲストの access violation を上げる、を save_block の前にしない"),
    }
    let dispatch = repo.text(DISPATCH_RS);
    if !dispatch.contains(FLAGS_ONLY) {
        report.add(DISPATCH_RS, 1, "save_block が記録のフラグだけを書かない");
    }
    for (at, line) in dispatch.lines().enumerate() {
        if line.contains(WHOLE) {
            report.add(DISPATCH_RS, at.saturating_add(1), "save_block が渡された記録の全体を書き直す (読めて書けない記録でランタイムが壊れる)");
        }
    }
}

/// 自己試験: フラグを書いて確かめない。
fn no_flags_write(repo: &mut Repo) {
    repo.edit(UNWIND_RS, |text| text.replace(FLAGS_WRITE, "mem.read_u32(flags)"));
}

/// 自己試験: 記録の全体を書き直す。
fn whole_record(repo: &mut Repo) {
    repo.edit(DISPATCH_RS, |text| text.replace(FLAGS_ONLY, WHOLE));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 2] = [no_flags_write, whole_record];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "unwind-record",
    kind: crate::Kind::Pin,
    about: "RtlUnwind と配送は渡された例外の記録のフラグだけを書き、書けなければゲストの access violation にする",
    check: unwind_record,
    breaks: &BREAKS,
};
