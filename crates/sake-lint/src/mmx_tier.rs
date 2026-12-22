//! 最適化の段の MMX の命令は、参照実行器へ抜けずに Wasm の中で計算する。
//!
//! 画素の周は MMX の命令を一つでも参照実行器に任せると、周ごとにブロックを抜けて数倍遅くなる (体験版 b502 は 6 億命令のうち
//! 2 億 1 千万命令が、ブロックの途中の MMX の命令で参照実行器に戻っていた)。抜けるのは周の入口の確かめ
//! (`tier/mmx.rs` の `mmx_enter`) だけで、命令ごとの翻訳 (`tier/effect/mmx.rs`) で参照実行器へ抜ける所は、x86 に無い欄の幅を表
//! (`int`・`mix`) が拒むところだけにする。値の正しさと、表が解読できる全ての形に命令を持つことは差分試験が守る。

use crate::{Repo, Report, Rule};

/// MMX の命令ごとの翻訳。
const EFFECT: &str = "crates/sake-wasm/src/tier/effect/mmx.rs";
/// 参照実行器へ抜ける番号。
const LEAVE: &str = "Code::Interpret";
/// 表が命令を持たないところで抜ける形。
const REFUSED: &str = "let Some(sequence) = ";

/// MMX の命令ごとの翻訳で参照実行器へ抜けるのは、表が命令を持たないところだけ。
fn mmx_in_tier(repo: &Repo, report: &mut Report) {
    for (line, content) in (1usize..).zip(repo.text(EFFECT).lines()) {
        if content.contains(LEAVE) && !content.contains(REFUSED) {
            report.add(EFFECT, line, format!("持ち上げた MMX の命令が `{LEAVE}` で参照実行器へ抜ける: 画素の周が周ごとにブロックを抜けて遅くなる。Wasm の SIMD で計算する"));
        }
    }
}

/// 自己試験: PSADBW の計算を、参照実行器へ抜ける道に戻す。
fn differences_leave(repo: &mut Repo) {
    repo.edit(EFFECT, |text| text.replace("=> self.mmx_differences(k, x, dst, src),", "=> return self.exit(before, step, Code::Interpret),"));
}

/// 自己試験: シフトを、参照実行器へ抜ける道に戻す。
fn shifts_leave(repo: &mut Repo) {
    repo.edit(EFFECT, |text| text.replace("=> self.mmx_shift(k, x, (op, lane), dst, count),", "=> return self.exit(before, step, Code::Interpret),"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "mmx-in-tier",
    kind: crate::Kind::Structure,
    about: "最適化の段の MMX の命令ごとの翻訳 (crates/sake-wasm の tier/effect/mmx.rs) は、持ち上げた命令を参照実行器へ抜けずに計算する",
    check: mmx_in_tier,
    breaks: &[differences_leave, shifts_leave],
};
