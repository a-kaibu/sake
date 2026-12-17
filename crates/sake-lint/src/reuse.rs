//! ホストの再利用と手放し (こたさんのレビュー §7 の再現)。
//!
//! - 再利用したホストは、前の実行の要求の (取消の後に遅れた) 終端を返し、それが記録に入る。実行
//!   統括は実行の識別で捨てるので、再生も記録の開始の識別と違う実行の終端を照合せずに読み飛ばす
//!   (照合すると「受けていない要求の終端」で食い違い、記録どおりの実行が再生できない)。
//! - `Session` はホストを借りずに持つ (`'static`)。借りたホストで止めずに手放すと、互換層が開いた
//!   ファイルを閉じないまま、ホストだけが残る。

use crate::{Repo, Report, Rule};

const REPLAYER: &str = "crates/sake/src/trace/replayer.rs";
const SESSION: &str = "crates/sake/src/session.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 4] = [
    (REPLAYER, "            if Some(polled.ticket.io.issuer) == self.instance {", "前の実行の終端を、この実行の要求として照合し、再利用したホストの記録が再生で食い違う"),
    (REPLAYER, "        self.instance = Some(instance);", "記録の開始の識別を覚えず、どの終端がこの実行のものか分からない"),
    (SESSION, "pub struct Session<H: Host + 'static, X: Executor> {", "借りたホストで始めた Session を手放すと、開いたファイルがホストに残る"),
    (SESSION, "```compile_fail,E0597", "借りたホストで始められないことを確かめる試験が無い"),
];

/// 再生が前の実行の終端を読み飛ばし、Session がホストを持つ。
pub fn reused_hosts(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [matched, forgotten, borrowed];

/// 自己試験: 前の実行の終端も照合する。
fn matched(repo: &mut Repo) {
    repo.edit(REPLAYER, |text| text.replace(&["if Some(polled.ticket.io.issuer) ", "== self.instance {"].concat(), "if true {"));
}

/// 自己試験: 開始の識別を覚えない。
fn forgotten(repo: &mut Repo) {
    repo.edit(REPLAYER, |text| text.replace(&["self.instance = ", "Some(instance);"].concat(), "let _ = instance;"));
}

/// 自己試験: 借りたホストを許す。
fn borrowed(repo: &mut Repo) {
    repo.edit(SESSION, |text| text.replace(&["pub struct Session<H: Host + ", "'static, X: Executor> {"].concat(), "pub struct Session<H: Host, X: Executor> {"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "reused-hosts",
    kind: crate::Kind::Pin,
    about: "再生は記録の開始の識別と違う実行 (再利用したホストの前の実行) の終端を読み飛ばす。Session は借りたホストを持てない (手放すとファイルがホストに残る)",
    check: reused_hosts,
    breaks: &BREAKS,
};
