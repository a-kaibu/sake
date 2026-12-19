//! x87: Windows と同じ初めの状態、隠していない例外の扱い、翻訳の外での実行。
//!
//! - Windows は 32 ビットのスレッドを制御語 0x027F (53 ビットの精度) で始める。FNINIT の後は
//!   0x037F (64 ビット)。取り違えると double の計算の丸めが変わる (guest/x87.golden)。
//! - 隠していない例外は、実機と同じく行き先を書かないか指数をずらした値を書き、例外を待たせる。待つ
//!   命令を始めると #MF になり、Windows の例外 STATUS_FLOAT_* として渡す。終了コードは実機で 32 ビットの
//!   まま比べる (guest/mf*.golden)。
//! - x87 の状態はブロックの外 (参照実行器) にあるので、翻訳は x87 の命令の前で抜ける。
//! - 参照実行器は命令ごとに整数の部分だけを写し、x87 の状態は x87 の命令のときだけ写す。x87 の
//!   解読と実行は外の関数に置き、毎命令の道に入れない (入れると参照実行器が 15% ほど遅くなった)。

use crate::{Repo, Report, Rule};

const THREADS: &str = "crates/sake/src/win/threads.rs";
const FPU: &str = "crates/sake-cpu/src/fpu.rs";
const EXEC: &str = "crates/sake-cpu/src/exec/x87.rs";
const OPS: &str = "crates/sake-wasm/src/emit/ops.rs";
const STEP: &str = "crates/sake-cpu/src/exec.rs";
const DECODE: &str = "crates/sake-cpu/src/decode/x87.rs";

const RUN: &str = "crates/sake/src/run.rs";
const WINDOWS: &str = "scripts/ci/windows.sh";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 12] = [
    (STEP, "    let mut next = cpu.regs;", "命令ごとに x87 の状態まで写し、参照実行器が遅くなる"),
    (EXEC, "    #[inline(never)]\n    pub(super) fn x87(", "x87 の実行が毎命令の道に入り、参照実行器が遅くなる"),
    (DECODE, "#[inline(never)]\npub(super) fn x87(", "x87 の解読が毎命令の道に入り、参照実行器が遅くなる"),
    (THREADS, "const THREAD_CONTROL: u16 = 0x027F;", "スレッドの初めの精度が Windows (53 ビット) と違い、double の計算の丸めが変わる"),
    (THREADS, "        cpu.fpu.set_control(THREAD_CONTROL);", "スレッドを FNINIT の制御語 (64 ビットの精度) のまま始める"),
    (FPU, "pub const CONTROL_INIT: u16 = 0x037F;", "FNINIT の後の制御語が実機と違う"),
    (EXEC, "        if op.waits() && old.pending() {\n            return Err(Exit::Trap(Trap::FloatError(old.pending_error())));", "保留した例外を待つ命令が #MF を起こさずに続く"),
    (EXEC, "let done = if raised.flags & !old.control() & EXCEPTIONS == 0 { done } else { self.unmasked(op, &mut raised, done) };", "隠していない例外でも、隠したときの結果を書いてしまう"),
    (EXEC, "        if let Some(wrapped) = unmasked::wrapped(rounded, self.control) {", "隠していない上位桁あふれ・下位桁あふれで、指数をずらした値を書かない"),
    (RUN, "        Trap::FloatError(pending) => plain(float_status(pending)),", "#MF を Windows の例外 STATUS_FLOAT_* にしない"),
    (WINDOWS, "    code=$(timeout 120 target/debug/exit-code ", "実機の終了コードを下位 8 ビットで比べ、例外の番号の違いを見逃す"),
    (OPS, "        Op::X87(_) | Op::Sse(_) => e.exit(Code::Interpret, eip),", "翻訳したブロックが x87 の状態を持たずに x87 の命令を実行する"),
];

/// x87 の初めの状態、#MF、翻訳の外での実行。
pub fn x87_state(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 10] = [extended_threads, unset, swallowed, unwaited, unwrapped, unmapped, truncated, translated, whole_copy, inlined];

/// 自己試験: 命令ごとに CPU の全体を写す。
fn whole_copy(repo: &mut Repo) {
    repo.edit(STEP, |text| text.replace(&["let mut next = ", "cpu.regs;"].concat(), "let mut next = *cpu;"));
}

/// 自己試験: x87 の実行を毎命令の道に入れる。
fn inlined(repo: &mut Repo) {
    repo.edit(EXEC, |text| text.replace(&["    #[inline(never)]\n", "    pub(super) fn x87("].concat(), "    pub(super) fn x87("));
}

/// 自己試験: スレッドを 64 ビットの精度で始める。
fn extended_threads(repo: &mut Repo) {
    repo.edit(THREADS, |text| text.replace(&["const THREAD_CONTROL: u16 = ", "0x027F;"].concat(), "const THREAD_CONTROL: u16 = 0x037F;"));
}

/// 自己試験: 制御語を置かない。
fn unset(repo: &mut Repo) {
    repo.edit(THREADS, |text| text.replace(&["cpu.fpu.set_control(", "THREAD_CONTROL);"].concat(), "let _ = THREAD_CONTROL;"));
}

/// 自己試験: 隠していない例外を黙って続ける。
fn swallowed(repo: &mut Repo) {
    repo.edit(EXEC, |text| text.replace(&["{ done } else { self.unmasked(", "op, &mut raised, done) };"].concat(), "{ done } else { done };"));
}

/// 自己試験: 待つ命令を、保留した例外のまま続ける。
fn unwaited(repo: &mut Repo) {
    repo.edit(EXEC, |text| text.replace(&["if op.waits() && ", "old.pending() {"].concat(), "if false {"));
}

/// 自己試験: 隠していない上位桁あふれ・下位桁あふれでも、隠したときの値を書く。
fn unwrapped(repo: &mut Repo) {
    repo.edit(EXEC, |text| text.replace(&["if let Some(wrapped) = unmasked::", "wrapped(rounded, self.control) {"].concat(), "if let Some(wrapped) = None::<unmasked::Shifted> {"));
}

/// 自己試験: #MF を不正な命令の例外にする。
fn unmapped(repo: &mut Repo) {
    repo.edit(RUN, |text| text.replace(&["Trap::FloatError(pending) => ", "plain(float_status(pending)),"].concat(), "Trap::FloatError(_) => plain(STATUS_ILLEGAL_INSTRUCTION),"));
}

/// 自己試験: 実機の終了コードを bash の `$?` (下位 8 ビット) で読む。
fn truncated(repo: &mut Repo) {
    repo.edit(WINDOWS, |text| text.replace(&["code=$(timeout 120 ", "target/debug/exit-code "].concat(), "code=$(timeout 120 true "));
}

/// 自己試験: 翻訳が x87 の命令の前で抜けない。
fn translated(repo: &mut Repo) {
    repo.edit(OPS, |text| text.replace(&["Op::X87(_) | Op::Sse(_) => e.exit(", "Code::Interpret, eip),"].concat(), "Op::X87(_) => {}\n        Op::Sse(_) => e.exit(Code::Interpret, eip),"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "x87-state",
    kind: crate::Kind::Pin,
    about: "スレッドは Windows と同じ x87 の制御語 0x027F で始め、隠していない例外は実機と同じ結果と保留にして待つ命令で #MF (STATUS_FLOAT_*) を起こし、翻訳は x87 の命令の前で抜ける",
    check: x87_state,
    breaks: &BREAKS,
};

