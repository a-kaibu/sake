//! SSE・SSE2: Windows と同じ初めの MXCSR、隠していない例外 (#XM) と #GP の Windows の例外、CONTEXT の拡張の
//! 部分、翻訳の外での実行、実機との差分試験。
//!
//! - スレッドは MXCSR 0x1F80 で始まる (guest/sse.golden の initial・thread)。
//! - #XM は命令の前の状態のまま止まり、MXCSR の例外のフラグだけが立つ。Windows は計算の前に見つかる例外
//!   (IE・DE・ZE) を STATUS_FLOAT_MULTIPLE_TRAPS、後で見つかる例外 (OE・UE・PE) を
//!   STATUS_FLOAT_MULTIPLE_FAULTS にし、記録の引数は 0 と MXCSR (guest/sse.golden の xm.*)。処理されなければ
//!   その番号で終わる (guest/xmunhandled.golden)。
//! - 揃っていない 16 バイトの読み書きと MXCSR の予約のビット (#GP) は、アドレス 0xFFFFFFFF の読みの
//!   アクセス違反。ハンドラが予約のビットの立った MXCSR で続けると、同じ CONTEXT でアクセス違反になる。
//! - 32 ビットの FXSAVE は XMM7 の終わり (288 バイト) までしか書かない (guest/sse.golden の fxsave)。
//! - XMM と MXCSR はブロックの外 (参照実行器) にあるので、命令 (`Op`) は 28 バイトまでにし、一命令の文脈は x87 と SSE の写しを指すだけにし、最初の段 (baseline) の翻訳は SSE の命令の前で抜ける (最適化の段は状態の記憶の XMM を読み書きする: sse-tier)。
//! - 解読と実行は命令ごとに `Op` を写す。SSE の移す命令に二つの `Xmm` を持たせて `Op` が 28 から 32 バイトに
//!   なり、参照実行器が 7%・最適化した翻訳が最大 2% 遅くなった。`Op` の大きさは inst.rs の静的な確かめで
//!   `OP_BYTES` (28) までに抑え、移す命令は reg の XMM と r/m の `Xmm` と向き (`Way`) で表す (op-size)。
//! - 一命令の文脈 (`Ctx`) は x87 と SSE の写しを指すだけにする。値 (`Option<Sse>`) で持つと、どの命令でも
//!   文脈を作って分ける度に 145 バイトを動かし、参照実行器が 1.7% 遅くなった (scratch-by-ref)。
//! - RCP・RSQRT の近似は Intel の CPU の値。CI の CPU (Intel でない) では値が違うので、差分試験は Intel の
//!   CPU でだけ同じ値を求め、他では Intel の SDM の誤差の範囲で比べる (exact-on-intel)。
//! - 実機との差分試験は SIGFPE で命令を飛ばす。SIGFPE は起こしたスレッドに届くので、飛ぶ先と起きた印は
//!   スレッドごとに持つ (プロセスで一つにすると、並んで走る試験が互いの行き先を書き換えて偽の差が出た)。

use crate::{Repo, Report, Rule};

const SSE: &str = "crates/sake-cpu/src/sse.rs";
const STEP: &str = "crates/sake-cpu/src/exec.rs";
const CONTEXT: &str = "crates/sake-cpu/src/context.rs";
const RUN: &str = "crates/sake/src/run.rs";
const RECORD: &str = "crates/sake/src/win/seh/mod.rs";
const DISPATCH: &str = "crates/sake/src/win/seh/dispatch.rs";
const OPS: &str = "crates/sake-wasm/src/emit/ops.rs";
const WINDOWS: &str = "scripts/ci/windows.sh";
const HARNESS: &str = "checks/x86-oracle/src/lib.rs";
const ORACLE: &str = "checks/x86-oracle/tests/oracle/sse.rs";
const INST: &str = "crates/sake-cpu/src/inst.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 16] = [
    (SSE, "pub const MXCSR_INIT: u32 = 0x1F80;", "スレッドの初めの MXCSR が Windows と違う"),
    (STEP, "                cpu.sse.set_mxcsr(sse.mxcsr()).unwrap_or(());\n            }\n            return Err(Exit::Trap(Trap::SimdError(unmasked)));", "#XM で命令の結果まで書くか、MXCSR の例外のフラグを立てない"),
    (CONTEXT, "pub const FX_WRITTEN: usize = FX_XMM + 8 * FX_REG;", "32 ビットの FXSAVE が XMM7 より後ろのバイトまで書く"),
    (RUN, "        Trap::SimdError(unmasked) => Ok(Exception { code: simd_status(unmasked), eip, detail: Detail::Simd { mxcsr } }),", "#XM の例外の番号か記録の MXCSR が Windows と違う"),
    (RUN, "        Trap::Protection => Ok(Exception { code: STATUS_ACCESS_VIOLATION, eip, detail: Detail::Access(Violation { addr: u32::MAX, access: Touch::Read }) }),", "#GP を Windows と違う例外にする"),
    (RECORD, "            Detail::Simd { mxcsr } => Some((0, mxcsr)),", "#XM の記録の引数が Windows (0 と MXCSR) と違う"),
    (DISPATCH, "        if decode(cpu, &bytes).is_none() {", "ハンドラが予約のビットの立った MXCSR で続けても、例外にせずに続ける"),
    (OPS, "        Op::X87(_) | Op::Sse(_) => e.exit(Code::Interpret, eip),", "翻訳したブロックが XMM と MXCSR を持たずに SSE の命令を実行する"),
    (WINDOWS, "[xmunhandled]=3221226165", "処理されなかった #XM の終了コードを実機と比べない"),
    (HARNESS, "    static RESUME: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };", "差分試験の SIGFPE の飛ぶ先をプロセスで一つにし、並んで走る試験が互いに書き換える"),
    (ORACLE, "fn sse_unmasked_exceptions_match_the_cpu(", "隠していない例外 (#XM) の振る舞いを実機と比べない"),
    (ORACLE, "    let loose = approximate(&op) && !intel();", "Intel の CPU の上でも近似の値を誤差の範囲で比べ、表が Intel の値と違っても気づかない (exact-on-intel)"),
    (INST, "pub const OP_BYTES: usize = 28;", "命令 (`Op`) の大きさの上限を広げ、全ての命令の解読と実行で写す量が増える (op-size)"),
    (INST, "const _: () = assert!(core::mem::size_of::<Op>() <= OP_BYTES);", "命令 (`Op`) の大きさを確かめず、大きな形を足して全ての命令が遅くなる (op-size)"),
    (STEP, "    fpu: &'a mut Option<crate::fpu::Fpu>,", "一命令の文脈が x87 の写しを値で持ち、どの命令でも写しの大きさの分を動かす (scratch-by-ref)"),
    (STEP, "    sse: &'a mut Option<crate::sse::Sse>,", "一命令の文脈が SSE の写しを値で持ち、どの命令でも写しの大きさの分を動かす (scratch-by-ref)"),
];

/// SSE の初めの状態、#XM と #GP の例外、翻訳の外での実行、差分試験の飛ぶ先。
pub fn sse_state(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 16] = [masked_start, committed, wide_save, illegal, plain_gp, empty_record, accepted, translated, unchecked_exit, shared_resume, no_unmasked, wider_op, unchecked_op, fpu_by_value, sse_by_value, loose_on_intel];

/// 自己試験: Intel の CPU の上でも近似の値を誤差の範囲で比べる。
fn loose_on_intel(repo: &mut Repo) {
    repo.edit(ORACLE, |text| text.replace(&["    let loose = approximate(&op)", " && !intel();"].concat(), "    let loose = approximate(&op);"));
}

/// 自己試験: 一命令の文脈に x87 の写しを値で持たせる。
fn fpu_by_value(repo: &mut Repo) {
    repo.edit(STEP, |text| {
        text.replace(&["    fpu: &'a mut ", "Option<crate::fpu::Fpu>,"].concat(), "    fpu: Option<crate::fpu::Fpu>,")
            .replace("fpu: &mut fpu", "fpu")
    });
    repo.edit("crates/sake-cpu/src/exec/x87/unmasked.rs", |text| text.replace("*self.fpu = Some(fpu);", "self.fpu = Some(fpu);"));
    repo.edit("crates/sake-cpu/src/exec/sse/moves.rs", |text| text.replace("*self.fpu = Some(fpu);", "self.fpu = Some(fpu);"));
}

/// 自己試験: 一命令の文脈に SSE の写しを値で持たせる。
fn sse_by_value(repo: &mut Repo) {
    repo.edit(STEP, |text| {
        text.replace(&["    sse: &'a mut ", "Option<crate::sse::Sse>,"].concat(), "    sse: Option<crate::sse::Sse>,")
            .replace("sse: &mut sse", "sse")
    });
    repo.edit("crates/sake-cpu/src/exec/sse/moves.rs", |text| text.replace("*self.sse = Some(sse);", "self.sse = Some(sse);"));
}

/// 自己試験: 命令の大きさの上限を広げる。
fn wider_op(repo: &mut Repo) {
    repo.edit(INST, |text| text.replace(&["pub const OP_BYTES: usize = ", "28;"].concat(), "pub const OP_BYTES: usize = 32;"));
}

/// 自己試験: 命令の大きさを確かめない。
fn unchecked_op(repo: &mut Repo) {
    repo.edit(INST, |text| text.replace(&["const _: () = assert!(core::mem::size_of::<Op>() ", "<= OP_BYTES);\n"].concat(), ""));
}

/// 自己試験: スレッドを例外を隠さずに始める。
fn masked_start(repo: &mut Repo) {
    repo.edit(SSE, |text| text.replace(&["pub const MXCSR_INIT: u32 = ", "0x1F80;"].concat(), "pub const MXCSR_INIT: u32 = 0x0000;"));
}

/// 自己試験: #XM で MXCSR を書き戻さない。
fn committed(repo: &mut Repo) {
    repo.edit(STEP, |text| text.replace(&["cpu.sse.set_mxcsr(", "sse.mxcsr()).unwrap_or(());"].concat(), "let _ = sse;"));
}

/// 自己試験: FXSAVE が 512 バイトを書く。
fn wide_save(repo: &mut Repo) {
    repo.edit(CONTEXT, |text| text.replace(&["pub const FX_WRITTEN: usize = ", "FX_XMM + 8 * FX_REG;"].concat(), "pub const FX_WRITTEN: usize = FX_BYTES;"));
}

/// 自己試験: #XM を不正な命令の例外にする。
fn illegal(repo: &mut Repo) {
    repo.edit(RUN, |text| text.replace(&["Trap::SimdError(unmasked) => Ok(Exception { code: ", "simd_status(unmasked), eip, detail: Detail::Simd { mxcsr } }),"].concat(), "Trap::SimdError(_) => plain(STATUS_ILLEGAL_INSTRUCTION),"));
}

/// 自己試験: #GP を引数の無い例外にする。
fn plain_gp(repo: &mut Repo) {
    repo.edit(RUN, |text| text.replace(&["Trap::Protection => Ok(Exception { code: STATUS_ACCESS_VIOLATION, eip, ", "detail: Detail::Access(Violation { addr: u32::MAX, access: Touch::Read }) }),"].concat(), "Trap::Protection => plain(STATUS_ACCESS_VIOLATION),"));
}

/// 自己試験: #XM の記録に引数を載せない。
fn empty_record(repo: &mut Repo) {
    repo.edit(RECORD, |text| text.replace(&["Detail::Simd { mxcsr } => ", "Some((0, mxcsr)),"].concat(), "Detail::Simd { .. } => None,"));
}

/// 自己試験: 予約のビットの立った MXCSR の CONTEXT でも黙って続ける。
fn accepted(repo: &mut Repo) {
    repo.edit(DISPATCH, |text| text.replace(&["if decode(cpu, &bytes)", ".is_none() {"].concat(), "if decode(cpu, &bytes).is_none() && false {"));
}

/// 自己試験: 翻訳が SSE の命令の前で抜けない。
fn translated(repo: &mut Repo) {
    repo.edit(OPS, |text| text.replace(&["Op::X87(_) | Op::Sse(_) => e.exit(", "Code::Interpret, eip),"].concat(), "Op::X87(_) => e.exit(Code::Interpret, eip),\n        Op::Sse(_) => {}"));
}

/// 自己試験: 処理されなかった #XM の終了コードを比べない。
fn unchecked_exit(repo: &mut Repo) {
    repo.edit(WINDOWS, |text| text.replace(&[" [xmunhandled]=", "3221226165"].concat(), ""));
}

/// 自己試験: SIGFPE の飛ぶ先をプロセスで一つにする。
fn shared_resume(repo: &mut Repo) {
    repo.edit(HARNESS, |text| {
        text.replace(&["    static RESUME: ", "std::cell::Cell<u64> = const { std::cell::Cell::new(0) };\n"].concat(), "")
            .replace("thread_local! {", "static RESUME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);\n\nthread_local! {")
            .replace("RESUME.get() as i64", "RESUME.load(std::sync::atomic::Ordering::Relaxed) as i64")
            .replace("RESUME.set(at);", "RESUME.store(at, std::sync::atomic::Ordering::Relaxed);")
    });
}

/// 自己試験: 隠していない例外の試験を消す。
fn no_unmasked(repo: &mut Repo) {
    repo.edit(ORACLE, |text| text.replace(&["fn sse_unmasked_exceptions_", "match_the_cpu("].concat(), "fn sse_gone("));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "sse-state",
    about: "スレッドは MXCSR 0x1F80 で始め、#XM は MXCSR のフラグだけを立てて Windows の STATUS_FLOAT_MULTIPLE_TRAPS・FAULTS (引数 0 と MXCSR) に、#GP はアドレス 0xFFFFFFFF の読みのアクセス違反にし、FXSAVE は 288 バイトまで書き、命令 (`Op`) は 28 バイトまでにし、一命令の文脈は x87 と SSE の写しを指すだけにし、翻訳は SSE の命令の前で抜け、差分試験の SIGFPE の飛ぶ先はスレッドごと",
    check: sse_state,
    breaks: &BREAKS,
};
