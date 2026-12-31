//! 呼び出しを含むループ: 呼び出し先から戻る所まで一つの module にする。復帰の番地は実際の値で確かめ、呼び出し先が番地を変える・
//! 命令を書き換える・フォルトするときも参照実行器と同じに動く。

use sake_arm64::{Cpu as Arm, Gpr, Index, Size};
use sake_harness::Rng;
use sake_harness::wide::{CODE, DATA};
use sake_isa::{Addr64, Gate};
use sake_ssa::arm64::Arm64;
use sake_ssa::x64::X64;
use sake_wasm::dispatch::Limits;
use sake_x64::{Cpu as X86, Reg};

use super::wide_pair::{COLD, Pair, Subject, jit, memory};

/// 呼び出しの次の番地の、CODE からの位置。
const RETURN_TO: u64 = 5;

/// 呼び出し先を呼んでから数え下ろす x64 のループ (RCX 回)。呼び出し先は、ループのすぐ後に置く。
///
/// `falls` なら数え下ろした後はそのまま呼び出し先へ落ちる。継続先が領域の中の後のブロックへ移るので、復帰は `loop` の頭を
/// 通って継続先へ移る。他は HLT で止まり、継続先は末尾に書く。
fn x64_loop(falls: bool, callee: &[u8]) -> Vec<u8> {
    // dec rcx; jne 0 (と hlt)
    let body: &[u8] = if falls { &[0x48, 0xFF, 0xC9, 0x75, 0xF6] } else { &[0x48, 0xFF, 0xC9, 0x75, 0xF6, 0xF4] };
    // call の行き先は body の直後。
    let mut code = vec![0xE8];
    code.extend(u32::try_from(body.len()).unwrap().to_le_bytes());
    code.extend(body);
    code.extend(callee);
    code
}

fn x64_pair(code: &[u8], rounds: u64) -> Pair<X64> {
    let bytes = memory::<X64>(&mut Rng::new(1), code);
    let mut cpu = X86::new(CODE);
    cpu.set_reg(Reg::Rsp, DATA + 0x2000);
    cpu.set_reg(Reg::Rcx, rounds);
    Pair::new(jit(0, Limits::DEFAULT), &bytes, cpu, true, true)
}

/// add rax,rcx; ret
const PLAIN: [u8; 4] = [0x48, 0x01, 0xC8, 0xC3];

/// どの実行量でも参照実行器と同じ所で止まる。
fn every_budget<I: Subject>(pair: &mut Pair<I>, name: &str, most: u64, gate: Option<Gate<Addr64>>)
where
    I::Cpu: Copy,
{
    let start = pair.cpu;
    for budget in 1..=most {
        pair.cpu = start;
        pair.run(&format!("{name} 実行量 {budget}"), gate, budget);
    }
}

/// 呼び出しを含むループは一つの module になり、一度の呼び出しで周を続ける。
#[test]
fn a_wide_loop_with_a_call_is_one_module() {
    for falls in [false, true] {
        x64_pair(&x64_loop(falls, &PLAIN), 1000).stays_in_one_module(&format!("falls {falls}"), 100_000);
    }
}

/// 呼び出し先が復帰の番地を変える・フォルトする・継続先の命令を書き換える場合も、どの実行量でも参照実行器と同じに動く。
#[test]
fn x64_call_loops_keep_actual_returns_faults_and_code_writes() {
    // add qword [rsp],0x40; ret (復帰の番地を、コードの後の HLT へ変える)
    let changed_return = [0x48, 0x83, 0x04, 0x24, 0x40, 0xC3];
    // mov rsp,0xF0000000; ret
    let fault_return = [0x48, 0xBC, 0, 0, 0, 0xF0, 0, 0, 0, 0, 0xC3];
    for falls in [false, true] {
        // mov byte [rip+d],0xCA; ret は、継続先の dec rcx (CODE+5 から) を dec rdx にする。
        let next = i32::try_from(x64_loop(falls, &[]).len()).unwrap() + 7;
        let mut changed_code = vec![0xC6, 0x05];
        changed_code.extend((7 - next).to_le_bytes());
        changed_code.extend([0xCA, 0xC3]);
        let callees: [(&str, &[u8]); 4] = [("素直", &PLAIN), ("番地を変える", &changed_return), ("フォルト", &fault_return), ("書き換える", &changed_code)];
        for (name, callee) in callees {
            let code = x64_loop(falls, callee);
            every_budget(&mut x64_pair(&code, 4), name, 40, None);
            // 継続先に境界があれば、そこで止まる。
            let at = Addr64::new(CODE + RETURN_TO);
            every_budget(&mut x64_pair(&code, 4), name, 12, Some(Gate { first: at, last: at }));
        }
    }
}

/// 番号 `number` のレジスタ。
fn x(number: u8) -> Gpr {
    Gpr::X(Index::new(number).unwrap())
}

/// X1 が回る数の Arm64 の組。
fn arm64_pair(words: &[u32], rounds: u64) -> Pair<Arm64> {
    arm64_counting(0, words, &[(1, rounds)])
}

/// `values` の番号のレジスタを置き、冷たい入口を `translate_after` 回数える Arm64 の組。
fn arm64_counting(translate_after: u32, words: &[u32], values: &[(u8, u64)]) -> Pair<Arm64> {
    let code: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let bytes = memory::<Arm64>(&mut Rng::new(1), &code);
    let mut cpu = Arm::new(CODE);
    for (number, value) in values {
        cpu.set(x(*number), Size::X, *value);
    }
    Pair::new(jit(translate_after, Limits::DEFAULT), &bytes, cpu, true, true)
}

/// Arm64 の呼び出しを含むループは、呼び出し先が高い番地でも低い番地でも一つの module になり、呼び出し先が X30 を変えても
/// 参照実行器と同じに動く。
#[test]
fn arm64_call_loops_keep_actual_returns() {
    // 呼び出し先は add x2,x2,x1; ret か、復帰の番地を 8 だけ先 (brk) にする add x30,x30,#8; ret。
    for (callee, plain) in [(0x8B01_0042u32, true), (0x9100_23DE, false)] {
        // 高い番地: 0: bl 4; subs x1,x1,#1; b.ne 0; brk    4: callee; ret
        let above = [0x9400_0004, 0xF100_0421, 0x54FF_FFC1, 0xD420_0000, callee, 0xD65F_03C0];
        // 低い番地: 0: b 3    1: callee; ret    3: bl 1; subs x1,x1,#1; b.ne 3; brk
        let below = [0x1400_0003, callee, 0xD65F_03C0, 0x97FF_FFFE, 0xF100_0421, 0x54FF_FFC1, 0xD420_0000];
        // 低い番地の形は、入口の分岐とループの二つの module になる。
        for (words, modules) in [(&above[..], 1), (&below[..], 2)] {
            every_budget(&mut arm64_pair(words, 4), &format!("{words:x?}"), 30, None);
            if plain {
                let mut pair = arm64_pair(words, 1000);
                pair.run("呼び出し", None, 100_000);
                let stats = pair.jit.stats();
                assert!(stats.translated <= modules && stats.calls < 5, "{stats:?}");
            }
        }
    }
}

/// 呼び出し先がループより低い番地にある x64 のプログラム: 0 の JMP でループへ入り、呼び出し先は 5 から。
fn x64_lower_loop(callee: &[u8]) -> Vec<u8> {
    let length = u32::try_from(callee.len()).unwrap();
    let mut code = vec![0xE9];
    code.extend(length.to_le_bytes());
    code.extend(callee);
    // ループ: call 呼び出し先; dec rcx; jne ループ; hlt
    code.push(0xE8);
    code.extend(length.strict_add(5).wrapping_neg().to_le_bytes());
    code.extend([0x48, 0xFF, 0xC9, 0x75, 0xF6, 0xF4]);
    code
}

/// 低い番地の呼び出し先もループと同じ module になる。呼び出し先が自分の命令を書き換えても、参照実行器と同じに動く。
#[test]
fn a_wide_loop_calling_lower_code_is_one_module() {
    // inc rbx の modrm を dec rbx (0xCB) にする: mov byte [rip+2],0xCB; inc rbx; ret
    let rewriting = [0xC6, 0x05, 0x02, 0x00, 0x00, 0x00, 0xCB, 0x48, 0xFF, 0xC3, 0xC3];
    for (name, callee) in [("素直", &PLAIN[..]), ("自分を書き換える", &rewriting)] {
        let code = x64_lower_loop(callee);
        every_budget(&mut x64_pair(&code, 4), name, 40, None);
    }
    let code = x64_lower_loop(&PLAIN);
    let mut pair = x64_pair(&code, 1000);
    pair.run("呼び出し", None, 100_000);
    let stats = pair.jit.stats();
    // 入口の JMP と、ループの二つの module だけで、周の中では表を引かない。
    assert!(stats.translated <= 2 && stats.calls < 5, "{stats:?}");
    // 入口より低い番地の呼び出し先をホストが書き換える (add rax,rcx を sub rax,rcx にする)。
    pair.cpu = x64_pair(&code, 8).cpu;
    pair.write(CODE + 6, &[0x29]);
    pair.run("書き換え", None, 1000);
}

/// 入口を自分で呼ぶ再帰は、呼び出し・復帰・復帰して続くループが一つの module の中で進み、どの実行量でも参照実行器と同じに止まる。
#[test]
fn a_wide_recursion_is_one_module() {
    // 0: push rbx; mov rbx,rcx; xor eax,eax; cmp rcx,2; jb 0x24
    // 0xc: push rax; lea rcx,[rbx-1]; call 0; pop rdx; add rax,rdx; sub rbx,2; cmp rbx,1; ja 0xc
    // 0x24: add rax,rbx; pop rbx; ret
    let code = [
        0x53, 0x48, 0x89, 0xCB, 0x31, 0xC0, 0x48, 0x83, 0xF9, 0x02, 0x72, 0x18, //
        0x50, 0x48, 0x8D, 0x4B, 0xFF, 0xE8, 0xEA, 0xFF, 0xFF, 0xFF, 0x5A, 0x48, 0x01, 0xD0, //
        0x48, 0x83, 0xEB, 0x02, 0x48, 0x83, 0xFB, 0x01, 0x77, 0xE8, //
        0x48, 0x01, 0xD8, 0x5B, 0xC3,
    ];
    every_budget(&mut x64_pair(&code, 6), "再帰", 60, None);
    let mut pair = x64_pair(&code, 15);
    pair.run("再帰", None, 1_000_000);
    let stats = pair.jit.stats();
    assert!(stats.translated == 1 && stats.calls < 10, "{stats:?}");
}

/// X3 と X4 の行き先を、`choose` の条件で選んで呼ぶ Arm64 のループ (X1 回)。行き先は 0x18 の add x2,x2,x1; ret と 0x20 の sub x2,x2,x1; ret。
fn arm64_indirect(choose: u32, rounds: u64) -> Pair<Arm64> {
    // choose; csel x5,x3,x4,ne; blr x5; subs x1,x1,#1; b.ne 0; brk
    let words = [choose, 0x9A84_1065, 0xD63F_00A0, 0xF100_0421, 0x54FF_FF81, 0xD420_0000, 0x8B01_0042, 0xD65F_03C0, 0xCB01_0042, 0xD65F_03C0];
    arm64_counting(COLD, &words, &[(1, rounds), (3, CODE + 0x18), (4, CODE + 0x20)])
}

/// x64 の call rsi が、R8 の add rax,rcx; ret か R9 の add rbx,rcx; ret を呼ぶループ (RCX 回)。
fn x64_indirect(rounds: u64) -> Pair<X64> {
    // mov rsi,r8; test rcx,1; cmovnz rsi,r9; call rsi; dec rcx; jne 0; hlt
    let code = [
        0x4C, 0x89, 0xC6, 0x48, 0xF7, 0xC1, 0x01, 0x00, 0x00, 0x00, 0x49, 0x0F, 0x45, 0xF1, 0xFF, 0xD6, 0x48, 0xFF, 0xC9, 0x75, 0xEB, 0xF4, //
        0x48, 0x01, 0xC8, 0xC3, //
        0x48, 0x01, 0xCB, 0xC3,
    ];
    let bytes = memory::<X64>(&mut Rng::new(1), &code);
    let mut cpu = X86::new(CODE);
    cpu.set_reg(Reg::Rsp, DATA + 0x2000);
    cpu.set_reg(Reg::Rcx, rounds);
    cpu.set_reg(Reg::R8, CODE + 22);
    cpu.set_reg(Reg::R9, CODE + 26);
    Pair::new(jit(COLD, Limits::DEFAULT), &bytes, cpu, true, true)
}

/// 二つの行き先を呼び分ける間接の呼び出しのループは、冷たい実行で行き先を覚えて、呼び先を含む一つの関数で周を続ける。
#[test]
fn a_wide_indirect_call_loop_is_one_module() {
    // tst x1,#1
    let mut pair = arm64_indirect(0xF240_003F, 10_000);
    pair.run("Arm64 の間接呼び出し", None, 1_000_000);
    let stats = pair.jit.stats();
    // 行き先を覚えなければ、ループ・二つの呼び先・継続先の四つに分かれる。
    assert!(stats.translated <= 2 && stats.calls < 5, "{stats:?}");
    let mut pair = x64_indirect(10_000);
    pair.run("x64 の間接呼び出し", None, 1_000_000);
    let stats = pair.jit.stats();
    // 行き先を覚えなければ、ループ・二つの呼び先・継続先の四つに分かれる。
    assert!(stats.translated <= 2 && stats.calls < 5, "{stats:?}");
}

/// 翻訳した後に初めて現れる行き先も、どの実行量でも参照実行器と同じに呼ぶ。
#[test]
fn wide_indirect_calls_reach_targets_seen_late_or_never() {
    // tst x1,#1 と、cmp x1,#8 (8 以下になると、冷たい間に見ていない行き先へ移る)。
    for choose in [0xF240_003F, 0xF100_203F] {
        for rounds in [1, 2, 9, 40] {
            let mut pair = arm64_indirect(choose, rounds);
            let start = pair.cpu;
            for budget in 1..=60 {
                pair.cpu = start;
                pair.run(&format!("{choose:x} 周 {rounds} 実行量 {budget}"), None, budget);
            }
            pair.cpu = start;
            pair.run("最後まで", None, 10_000);
        }
    }
    for rounds in [1, 2, 9, 40] {
        let mut pair = x64_indirect(rounds);
        let start = pair.cpu;
        for budget in 1..=60 {
            pair.cpu = start;
            pair.run(&format!("x64 周 {rounds} 実行量 {budget}"), None, budget);
        }
        pair.cpu = start;
        pair.run("最後まで", None, 10_000);
    }
}
