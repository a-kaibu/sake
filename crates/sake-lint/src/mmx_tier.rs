//! 最適化の段の MMX の命令は、参照実行器へ抜けずに Wasm の中で計算する。
//!
//! 画素の周は MMX の命令を一つでも参照実行器に任せると、周ごとにブロックを抜けて数十倍遅くなる (体験版 b502 は 6 億命令のうち
//! 2 億 1 千万命令が、ブロックの途中の MMX の命令で参照実行器に戻っていた)。抜けるのは周の入口の確かめ
//! (`tier/mmx.rs` の `mmx_enter`) だけで、命令ごとの翻訳 (`tier/effect/mmx.rs`) で参照実行器へ抜ける所は、持ち上げない命令
//! (`LiftedMmx` が包まない形) の一つの腕だけにする。値の正しさは差分試験が守る。

use crate::{Repo, Report, Rule};

/// MMX の命令ごとの翻訳。
const EFFECT: &str = "crates/sake-wasm/src/tier/effect/mmx.rs";
/// 参照実行器へ抜ける番号。
const LEAVE: &str = "Code::Interpret";
/// 持ち上げない命令の腕の終わりの形。
const KEPT: &str = "Mmx::ToInts { .. } => {";

/// MMX の命令ごとの翻訳で参照実行器へ抜けるのは、持ち上げない命令の腕だけ。
fn mmx_in_tier(repo: &Repo, report: &mut Report) {
    let mut before = "";
    let mut arms = 0usize;
    for (line, content) in (1usize..).zip(repo.text(EFFECT).lines()) {
        if content.contains(LEAVE) {
            if before.contains(KEPT) {
                arms = arms.saturating_add(1);
            } else {
                report.add(EFFECT, line, format!("持ち上げた MMX の命令が `{LEAVE}` で参照実行器へ抜ける: 画素の周が周ごとにブロックを抜けて遅くなる。Wasm の SIMD で計算する"));
            }
        }
        before = content;
    }
    if arms != 1 {
        report.add(EFFECT, 1, format!("持ち上げない命令の腕 (`{KEPT}` の次の行が `{LEAVE}`) が {arms} 個 (一つのはず)"));
    }
}

/// 自己試験: PMADDWD の計算を、参照実行器へ抜ける道に戻す。
fn multiply_leaves(repo: &mut Repo) {
    repo.edit(EFFECT, |text| text.replace("Mix::MulAdd => self.op(Instruction::I32x4DotI16x8S),", "Mix::MulAdd => {\n                self.exit(place.before, place.step, Code::Interpret);\n            }"));
}

/// 自己試験: 持ち上げる命令 (EMMS) を、持ち上げない命令の腕の前で抜けさせる。
fn empty_leaves(repo: &mut Repo) {
    repo.edit(EFFECT, |text| text.replace("Mmx::Empty => {}", "Mmx::Empty => self.exit(place.before, place.step, Code::Interpret),"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "mmx-in-tier",
    kind: crate::Kind::Structure,
    about: "最適化の段の MMX の命令ごとの翻訳 (crates/sake-wasm の tier/effect/mmx.rs) は、持ち上げた命令を参照実行器へ抜けずに計算する",
    check: mmx_in_tier,
    breaks: &[multiply_leaves, empty_leaves],
};
