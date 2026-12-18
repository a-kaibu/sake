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
const KEEPS: [(&str, &str, &str); 14] = [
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
    (WINDOWS, "    code=$(timeout 120 target/release/exit-code ", "実機の終了コードを下位 8 ビットで比べ、例外の番号の違いを見逃す"),
    (ORACLE, "    fn x87_unmasked_exceptions_match_the_real_cpu(", "隠していない例外の振る舞いを実機と比べない"),
    (ORACLE, "    let masks = if unmask { rng.below(0x40) as u16 } else { 0x3F };", "隠していない例外の試験が、例外を隠したまま始める"),
    (OPS, "        Op::X87(_) | Op::Sse(_) => e.exit(Code::Interpret, eip),", "翻訳したブロックが x87 の状態を持たずに x87 の命令を実行する"),
];

/// x87 の初めの状態、#MF、翻訳の外での実行。
pub fn x87_state(repo: &Repo, report: &mut Report) {
    report.keeps(repo, &KEEPS);
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 11] = [extended_threads, unset, swallowed, unwaited, unwrapped, unmapped, truncated, masked_oracle, translated, whole_copy, inlined];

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
    repo.edit(WINDOWS, |text| text.replace(&["code=$(timeout 120 ", "target/release/exit-code "].concat(), "code=$(timeout 120 true "));
}

/// 自己試験: 隠していない例外の試験も、例外を全て隠して始める。
fn masked_oracle(repo: &mut Repo) {
    repo.edit(ORACLE, |text| text.replace(&["if unmask { rng.below(0x40) ", "as u16 } else { 0x3F };"].concat(), "if unmask { 0x3F } else { 0x3F };"));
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

/// Intel SDM が定めるのに前は解読しなかった x87 の命令の腕と名前: D9 のレジスタの形 (reg の欄、下位 3 ビット)
/// の組と、環境と状態の出し入れ・詰めた 10 進数のメモリの形 (0x66 つきの 16 ビットの形も読む)。
const DOCUMENTED: [(&str, &str); 36] = [
    ("(2, 0) =>", "FNOP"),
    ("(4, 0) =>", "FCHS"),
    ("(4, 1) =>", "FABS"),
    ("(4, 4) =>", "FTST"),
    ("(4, 5) =>", "FXAM"),
    ("(5, 0) =>", "FLD1"),
    ("(5, 1) =>", "FLDL2T"),
    ("(5, 2) =>", "FLDL2E"),
    ("(5, 3) =>", "FLDPI"),
    ("(5, 4) =>", "FLDLG2"),
    ("(5, 5) =>", "FLDLN2"),
    ("(5, 6) =>", "FLDZ"),
    ("(6, 0) =>", "F2XM1"),
    ("(6, 1) =>", "FYL2X"),
    ("(6, 2) =>", "FPTAN"),
    ("(6, 3) =>", "FPATAN"),
    ("(6, 4) =>", "FXTRACT"),
    ("(6, 5) =>", "FPREM1"),
    ("(6, 6) =>", "FDECSTP"),
    ("(6, 7) =>", "FINCSTP"),
    ("(7, 0) =>", "FPREM"),
    ("(7, 1) =>", "FYL2XP1"),
    ("(7, 2) =>", "FSQRT"),
    ("(7, 3) =>", "FSINCOS"),
    ("(7, 4) =>", "FRNDINT"),
    ("(7, 5) =>", "FSCALE"),
    ("(7, 6) =>", "FSIN"),
    ("(7, 7) =>", "FCOS"),
    ("(0xD9, 0) => X87::Load(st)", "FLD ST(i)"),
    ("(0xD9, 1) | (0xDD, 1) | (0xDF, 1) => X87::Exchange(i)", "FXCH"),
    ("(0xD9, 4) => X87::LoadEnv(mem, layout)", "FLDENV"),
    ("(0xD9, 6) => X87::StoreEnv(mem, layout)", "FNSTENV"),
    ("(0xDD, 4) => X87::Restore(mem, layout)", "FRSTOR"),
    ("(0xDD, 6) => X87::Save(mem, layout)", "FNSAVE"),
    ("(0xDF, 4) => X87::Load(Operand::Bcd(mem))", "FBLD"),
    ("(0xDF, 6) => store(Operand::Bcd(mem), true, false)", "FBSTP"),
];

/// 差分試験 (checks/x86-oracle) の x87 の場合。
const ORACLE: &str = "checks/x86-oracle/tests/oracle/x87.rs";

/// Intel SDM の定める x87 の命令を全て解読し、実機との差分試験が D9 E0 から FF を別に選び、環境と状態の
/// 出し入れの 16 ビットの形も選んで確かめ、最後のビットの一つ分の差を許すのは超越関数だけ。
pub fn x87_opcodes(repo: &Repo, report: &mut Report) {
    let decode = repo.text(DECODE);
    for (arm, name) in DOCUMENTED {
        if !decode.contains(arm) {
            report.add(DECODE, 1, format!("{name} (`{arm}`) を解読しない: Intel SDM の定める x87 の命令は全て実機に合わせて実行する"));
        }
    }
    if let Some(line) = decode.lines().position(|line| line.contains("DecodeError::Unsupported")) {
        report.add(DECODE, line.saturating_add(1), "x87 の命令を対応範囲の外にしている: 予約の番号は実機と同じく #UD (DecodeError::Invalid)、他は全て実行する");
    }
    report.keeps(repo, &[
        (ORACLE, "fn reserved_x87_encodings_raise_invalid_opcode_on_the_real_cpu(", "予約の番号が実機でも #UD になるかを確かめない"),
        (ORACLE, "fn d9_register_instructions_match_the_real_cpu(", "D9 E0 から FF の命令は全体の 1/800 ほどしか選ばれず、値の境目を確かめられない"),
        (ORACLE, "let trig = matches!(op, X87::Trig(_) | X87::Math(_));", "厳密な命令の値まで最後のビットの一つ分の差を許してしまう"),
        (ORACLE, "if matches!((opcode, reg), (0xD9 | 0xDD, 4 | 6)) && rng.chance() {", "0x66 つきの 16 ビットの形の環境と状態を実機と比べない"),
    ]);
}

/// 自己試験: FSCALE を解読しない。
fn unscaled(repo: &mut Repo) {
    repo.edit(DECODE, |text| text.replace(&["(7, 5) => ", "X87::Scale,\n"].concat(), ""));
}

/// 自己試験: FNSAVE を解読しない。
fn unsaved(repo: &mut Repo) {
    repo.edit(DECODE, |text| text.replace(&["(0xDD, 6) => ", "X87::Save(mem, layout),\n"].concat(), ""));
}

/// 自己試験: 予約の番号を対応範囲の外に戻す。
fn reserved_unsupported(repo: &mut Repo) {
    repo.edit(DECODE, |text| text.replacen(&["Err(DecodeError::", "Invalid)"].concat(), "Err(DecodeError::Unsupported)", 1));
}

/// 自己試験: 剰余の値まで一つ分の差を許す。
fn lenient(repo: &mut Repo) {
    repo.edit(ORACLE, |text| text.replace(&["X87::Trig(_) | ", "X87::Math(_))"].concat(), "X87::Trig(_) | X87::Math(_) | X87::Remainder { .. })"));
}

/// 自己試験: D9 の命令を別に選ぶ試験を消す。
fn unfocused(repo: &mut Repo) {
    repo.edit(ORACLE, |text| text.replace(&["fn d9_register_instructions_", "match_the_real_cpu("].concat(), "fn d9_gone("));
}

/// 自己試験の壊し方。
pub(crate) const OPCODE_BREAKS: [fn(&mut Repo); 5] = [unscaled, unsaved, reserved_unsupported, lenient, unfocused];

/// 規則。
pub(crate) const OPCODE_RULE: Rule = Rule {
    id: "x87-opcodes",
    kind: crate::Kind::Pin,
    about: "Intel SDM の定める x87 の命令を全て解読して予約の番号は実機と同じく #UD にし、差分試験が D9 E0 から FF と 16 ビットの形の環境を選び、一つ分の差は超越関数だけに許す",
    check: x87_opcodes,
    breaks: &OPCODE_BREAKS,
};
