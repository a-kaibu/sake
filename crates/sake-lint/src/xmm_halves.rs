//! 最適化の段の XMM の局所変数: ブロックが読み書きする XMM の 64 ビットの半分を i64 の局所変数に置き、入口で一度だけ
//! 読み、抜けるときだけ書き戻す。
//!
//! - 抜け道 (失敗・参照実行器へ・周の入口・終わり・つなぎ) は全て、書いた半分を記憶へ書き戻してから返る。書き戻さないと
//!   ホストと次のブロックが古い XMM を読む (flush)。
//! - 周を繰り返すブロックでは、前の周で書いた半分も局所変数にしかない。周の初めから、書く半分を全て書き戻す (loop-flush)。
//! - 計算と広い書き込みが XMM の欄の読み出しの代わりに半分を直に読むのは、読み出しとの間に半分を書きうる作用が
//!   無いときだけ (持ち上げが一つの命令の中で作る形)。間に書けば古い値と新しい値が入れ替わる (adjacent)。
//! - 入力の番人を省くのは、周の中のここまでの計算が同じ大きさの正規化数か 0 として作った半分だけ。単精度で作った
//!   半分を倍精度で読めば、非正規化数でも番人を通る (known-size)。

use crate::{Repo, Report, Rule};

const TIER: &str = "crates/sake-wasm/src/tier.rs";
const XMM: &str = "crates/sake-wasm/src/tier/xmm.rs";
const FLOAT: &str = "crates/sake-wasm/src/tier/effect/float.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 7] = [
    (TIER, "    fn exit(&mut self, step: Option<Step>, steps: u32, code: Code) {\n        self.flush_halves();", "抜け道が書いた XMM の半分を記憶へ書き戻さず、ホストと次のブロックが古い XMM を読む (flush)"),
    (TIER, "    if loops {\n        tier.xmm_dirty = tier.xmm.written;\n    }", "周を繰り返した後に抜けると、前の周で書いた XMM の半分が失われる (loop-flush)"),
    (XMM, "        Size::Single => low_at.checked_add(1) == Some(k),", "計算が離れた XMM の読み出しの代わりに半分を直に読み、間の書き込みの後の値を使う (adjacent)"),
    (XMM, "high_lane == lane.saturating_add(1) && low_at.checked_add(1) == Some(high_at) && high_at.checked_add(1) == Some(k)", "倍精度の計算が離れた XMM の読み出しの代わりに半分を直に読む (adjacent)"),
    (XMM, "between.iter().all(|effect| matches!(effect, Effect::XmmLoad { .. })).then_some(halves)", "広い書き込みが、間に XMM を書いた読み出しの代わりに半分を直に書く (adjacent)"),
    (XMM, ".all(|effect| matches!(effect, Effect::LoadLane { .. } | Effect::XmmStore { .. }));", "XMM の書き込みが、受け渡しの領域を書き換えた後で領域から直に読む (adjacent)"),
    (FLOAT, "let known = |tier: &Self, at: usize| tier.xmm_known.get(at).copied().flatten() == Some(size);", "別の大きさで作った半分の入力の番人を省き、非正規化数で計算して DE を立てない (known-size)"),
];

/// 最適化の段の XMM の局所変数の約束。
fn xmm_halves(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験の壊し方。
const BREAKS: [fn(&mut Repo); 4] = [never_flushed, loop_unflushed, far_store, any_size];

/// 規則。
pub(crate) const RULE: Rule = Rule { id: "xmm-halves", kind: crate::Kind::Pin, about: "最適化の段の XMM の半分の局所変数: 抜け道は書いた半分を書き戻し、周を繰り返すなら初めから全て書き戻し、直に読むのはすぐ前の読み出しの代わりだけ、番人を省くのは同じ大きさで作った値だけ", check: xmm_halves, breaks: &BREAKS };

/// 自己試験: 抜け道が書き戻さない。
fn never_flushed(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replace(&["        self.flush_", "halves();\n"].concat(), ""));
}

/// 自己試験: 周を繰り返しても初めは何も書き戻さない。
fn loop_unflushed(repo: &mut Repo) {
    repo.edit(TIER, |text| text.replace(&["        tier.xmm_dirty = ", "tier.xmm.written;"].concat(), "        tier.xmm_dirty = 0;"));
}

/// 自己試験: 広い書き込みが離れた読み出しの代わりに半分を直に書く。
fn far_store(repo: &mut Repo) {
    repo.edit(XMM, |text| text.replace(&["between.iter().all(|effect| matches!(effect, Effect::XmmLoad { .. }))", ".then_some(halves)"].concat(), "{ let _ = between; Some(halves) }"));
}

/// 自己試験: どの大きさで作った半分も番人を省く。
fn any_size(repo: &mut Repo) {
    repo.edit(FLOAT, |text| text.replace(&["tier.xmm_known.get(at).copied().flatten() == ", "Some(size);"].concat(), "tier.xmm_known.get(at).copied().flatten().is_some();"));
}
