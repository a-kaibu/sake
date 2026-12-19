//! 最適化の段の SSE: Wasm の浮動小数点で計算するのは MXCSR が既定のときだけ、命令の中の作用の順、
//! 状態の記憶の XMM の写し、ブロックの `run` の引き方。
//!
//! - Wasm の f64・f32 は最も近い値への丸めで例外のフラグを持たない。MXCSR の隠し・丸め・FTZ・DAZ・PE が
//!   既定 (`FAST_MXCSR` = 電源投入の値 0x1F80 に PE) でなければ、命令の前の状態で参照実行器へ抜ける
//!   (`Code::Interpret`)。他の値で計算すると、丸めか例外のフラグが MXCSR どおりにならない (fast-mxcsr)。
//! - 命令の中では、止まりうる作用 (読み・浮動小数点・トラップ) を全て済ませてから書く。書いた後に置けるのは
//!   XMM の欄の書き込みだけ (#XM や読みの失敗で抜けるとき、命令の前の状態に戻せる)。メモリへの書き込みは
//!   命令の最後 (書き込みが実行中のブロックの命令を変えると、その場で命令の後の状態で抜ける) (commit-order)。
//! - XMM と MXCSR は呼び出しの度に写すと SSE を使わないプログラムも 0.6〜3.6% 遅くなった。XMM を触るブロックを
//!   読み込んだ後だけ写す。読み込んだのに写さないと、ブロックが古い XMM を読み、書いた XMM が失われる (sync-simd)。
//! - wasmi の `run` を呼び出しの度に名前で引くと、呼び出しごとに命令が増えた (浮動小数点の多い場面で 0.5%)。
//!   読み込むときに一度だけ引いた `TypedFunc` を持つ (typed-run)。

use crate::{Repo, Report, Rule};

const FLOAT: &str = "crates/sake-wasm/src/tier/effect/float.rs";
const IR: &str = "crates/sake-ssa/src/ir.rs";
const DISPATCH: &str = "crates/sake-wasm/src/dispatch.rs";
const STAGES: &str = "crates/sake-wasm/src/dispatch/stages.rs";
const WASMI: &str = "crates/sake-wasmi/src/lib.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 8] = [
    (FLOAT, "pub(crate) const FAST_MXCSR: u32 = 0x1FA0;", "既定でない MXCSR でも Wasm で計算し、丸めか例外のフラグが MXCSR と違う (fast-mxcsr)"),
    (FLOAT, "const _: () = assert!(FAST_MXCSR & !0x20 == sake_cpu::sse::MXCSR_INIT, \"電源投入の値に PE を足したもの\");", "自ら計算する MXCSR が既定の隠し・丸めからずれても気づかない (fast-mxcsr)"),
    (FLOAT, "        self.op(Instruction::I32Eqz);\n        self.exit_if(before, step, Code::Interpret);", "MXCSR が既定でないときに参照実行器へ抜けない (fast-mxcsr)"),
    (IR, "            if committed.iter().any(|effect| !matches!(effect, Effect::XmmStore { .. })) {\n                return false;", "書いた後に止まりうる作用を置き、抜けたときに命令の途中の状態が残る (commit-order)"),
    (IR, "            if effects.iter().rev().skip(1).any(|effect| effect.writes_memory()) {\n                return false;", "メモリへの書き込みの後に作用を置き、命令を書き換えたときに命令の後の状態で抜けられない (commit-order)"),
    (STAGES, "    let simd = lifted.effects.iter().any(|effect| effect.touches_xmm());", "XMM を触るブロックに印を付けず、状態の記憶へ XMM を写さない (sync-simd)"),
    (DISPATCH, "        if block.simd {\n            self.sync = crate::abi::Sync::Simd;\n        }", "XMM を触るブロックを読み込んでも XMM を写さず、ブロックが古い XMM を読む (sync-simd)"),
    (WASMI, "pub struct Block(TypedFunc<i64, i32>);", "ブロックの run を呼び出しの度に名前で引く (typed-run)"),
];

/// 最適化の段の SSE の約束。
fn sse_tier(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験の壊し方。
const BREAKS: [fn(&mut Repo); 8] = [other_mxcsr, drifted_mxcsr, no_exit, store_then_trap, write_not_last, unmarked, unsynced, looked_up];

/// 規則。
pub(crate) const RULE: Rule = Rule { id: "sse-tier", about: "最適化の段の SSE: 既定の MXCSR でだけ Wasm で計算し、命令の中は止まりうる作用の後に書き、XMM を触るブロックを読み込んだら XMM を写し、run を一度だけ引く", check: sse_tier, breaks: &BREAKS };

/// 自己試験: 丸めを 0 への切り捨てにした MXCSR でも自ら計算する。
fn other_mxcsr(repo: &mut Repo) {
    repo.edit(FLOAT, |text| {
        text.replace(&["pub(crate) const FAST_MXCSR: u32 = ", "0x1FA0;"].concat(), "pub(crate) const FAST_MXCSR: u32 = 0x7FA0;")
            .replace(&["const _: () = assert!(FAST_MXCSR & !0x20 == ", "sake_cpu::sse::MXCSR_INIT, \"電源投入の値に PE を足したもの\");\n"].concat(), "")
    });
}

/// 自己試験: 電源投入の値との確かめを外す。
fn drifted_mxcsr(repo: &mut Repo) {
    repo.edit(FLOAT, |text| text.replace(&["const _: () = assert!(FAST_MXCSR & !0x20 == ", "sake_cpu::sse::MXCSR_INIT, \"電源投入の値に PE を足したもの\");\n"].concat(), ""));
}

/// 自己試験: MXCSR が既定でなくても抜けない。
fn no_exit(repo: &mut Repo) {
    repo.edit(FLOAT, |text| text.replace(&["        self.op(Instruction::I32Eqz);\n        self.exit_if(before, step, ", "Code::Interpret);"].concat(), "        self.op(Instruction::Drop);"));
}

/// 自己試験: 書いた後にどの作用も置ける。
fn store_then_trap(repo: &mut Repo) {
    repo.edit(IR, |text| text.replace(&["            if committed.iter().any(|effect| !matches!(effect, ", "Effect::XmmStore { .. })) {"].concat(), "            if committed.iter().any(|effect| matches!(effect, Effect::Trap { .. })) {"));
}

/// 自己試験: メモリへの書き込みが命令の最後でなくてもよい。
fn write_not_last(repo: &mut Repo) {
    repo.edit(IR, |text| text.replace(&["            if effects.iter().rev().skip(1).any(|effect| ", "effect.writes_memory()) {"].concat(), "            if effects.iter().rev().skip(2).any(|effect| effect.writes_memory()) {"));
}

/// 自己試験: XMM を触るブロックに印を付けない。
fn unmarked(repo: &mut Repo) {
    repo.edit(STAGES, |text| text.replace(&["    let simd = lifted.effects.iter().any(|effect| ", "effect.touches_xmm());"].concat(), "    let simd = false;"));
}

/// 自己試験: XMM を触るブロックを読み込んでも XMM を写さない。
fn unsynced(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["        if block.simd {\n            self.sync = ", "crate::abi::Sync::Simd;\n        }"].concat(), "        let _ = block.simd;"));
}

/// 自己試験: ブロックに wasmi の Instance を持たせ、呼び出しの度に run を引く。
fn looked_up(repo: &mut Repo) {
    repo.edit(WASMI, |text| {
        text.replace(&["pub struct Block(", "TypedFunc<i64, i32>);"].concat(), "pub struct Block(wasmi::Instance);")
            .replace("        let run = instance.get_typed_func::<i64, i32>(&shared.store, \"run\")?;\n", "")
            .replace("        Ok(Block(run))", "        Ok(Block(instance))")
            .replace(
                "        self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Val(*module.0.func()))).map_err(|error| Failure::Wasmi(Error::from(error)))?;",
                "        let typed = module.0.get_typed_func::<i64, i32>(&shared.store, \"run\")?;\n        self.links.set(&mut shared.store, u64::from(slot), Ref::Func(Nullable::Val(*typed.func()))).map_err(|error| Failure::Wasmi(Error::from(error)))?;",
            )
            .replace(
                "            module.0.call_resumable(&mut shared.store, i64::try_from(run.budget).unwrap_or(i64::MAX))?",
                "            module.0.get_typed_func::<i64, i32>(&shared.store, \"run\")?.call_resumable(&mut shared.store, i64::try_from(run.budget).unwrap_or(i64::MAX))?",
            )
    });
}
