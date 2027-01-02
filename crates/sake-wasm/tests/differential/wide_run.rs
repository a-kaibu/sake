//! 64 ビットの x86 の統括を、参照実行器 (sake-x64) の `run` と照合する。

use sake_harness::Rng;
use sake_harness::wide::{CODE, DATA};
use sake_harness::x64::encoding;
use sake_isa::{Access, Addr64, Bus, Gate};
use sake_ssa::lift::Reach;
use sake_ssa::x64::X64;
use sake_ssa::x64::lift::reach;
use sake_wasm::dispatch::Limits;
use sake_x64::exec::{Exit, fetch_decode, run};
use sake_x64::{Cpu, Reg};

use super::wide_pair::{COLD, Jit, Pair, Subject, jit, memory, runs_match};
use super::wide_ram::WINDOW;

mod failing;
mod chaining;

impl Subject for X64 {
    fn run<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> (Exit, u64) {
        let ran = run(cpu, bus, gate, budget);
        (ran.exit, ran.steps)
    }
}

/// 先頭から `to` (CODE からの位置) への分岐 (条件 `condition`、無ければ JMP)。
fn branch(code: &mut Vec<u8>, condition: Option<u8>, to: usize) {
    match condition {
        Some(condition) => code.extend([0x0F, 0x80 | (condition & 0x0F)]),
        None => code.push(0xE9),
    }
    let end = i32::try_from(code.len().strict_add(4)).unwrap();
    code.extend(i32::try_from(to).unwrap().strict_sub(end).to_le_bytes());
}

/// 無作為な命令の列の三つのかたまりを、かたまりの先頭への分岐でつないだプログラム。
pub(super) fn blocks(rng: &mut Rng) -> Vec<u8> {
    let mut code = Vec::new();
    let mut starts = Vec::new();
    for _ in 0..3 {
        starts.push(code.len());
        for _ in 0..=rng.below(6) {
            // 完了しない命令 (分岐、INT3・HLT など) は少しだけにする。割合は、解読できる符号が増えても変わらないように先に決める。
            let stopping = rng.below(20) == 0;
            let bytes = loop {
                let bytes = encoding(rng);
                let mut flat = sake_harness::Flat { base: CODE, read_only: u64::MAX, bytes: bytes.to_vec() };
                let Ok(inst) = fetch_decode(&mut flat, CODE) else { continue };
                if matches!(reach(inst.op), Reach::Inside) != stopping {
                    break bytes[..usize::from(inst.len)].to_vec();
                }
            };
            code.extend(bytes);
        }
        let to = starts[usize::try_from(rng.below(u64::try_from(starts.len()).unwrap())).unwrap()];
        let condition = rng.byte();
        branch(&mut code, Some(condition), to);
    }
    branch(&mut code, None, 0);
    code
}

/// 無作為なプログラムは、冷たい入口から翻訳した後まで参照実行器の `run` と同じに動く。
#[test]
fn x64_runs_match_the_reference_at_every_budget() {
    runs_match::<X64>(blocks, 1);
}

/// `code` を置き、RSI がデータ、RSP がスタックを指す組。
fn program(jit: Jit<X64>, code: &[u8], fast: bool) -> Pair<X64> {
    let bytes = memory::<X64>(&mut Rng::new(1), code);
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Rsi, DATA);
    cpu.set_reg(Reg::Rsp, DATA + 0x2000);
    Pair::new(jit, &bytes, cpu, true, fast)
}

/// 1 から数え下ろし、呼び出し・復帰・間接の分岐を通る 7 命令のループ (RCX 回) と HLT。
fn calling_loop() -> Vec<u8> {
    [
        &[0xE8, 0x07, 0x00, 0x00, 0x00][..],             // call 0xC
        &[0x48, 0xFF, 0xC9],                             // dec rcx
        &[0x75, 0xF6],                                   // jne 0
        &[0xF4, 0xF4],                                   // hlt; hlt
        &[0x48, 0x01, 0x0E],                             // add [rsi],rcx
        &[0x48, 0x8D, 0x05, 0x02, 0x00, 0x00, 0x00],     // lea rax,[rip+2]
        &[0xFF, 0xE0],                                   // jmp rax
        &[0xC3],                                         // ret
    ]
    .concat()
}

/// RCX 回まわる、三つのブロックのループ (真ん中は RAX が偶数の周だけ) と HLT。
const FORKED_LOOP: [u8; 16] = [
    0x48, 0x01, 0xC8, // add rax,rcx
    0xA8, 0x01, //       test al,1
    0x75, 0x03, //       jne 10
    0x48, 0xFF, 0xC3, // inc rbx
    0x48, 0xFF, 0xC9, // dec rcx
    0x75, 0xF1, //       jne 0
    0xF4, //             hlt
];

/// 分岐でつながるブロックのループは一つの module になり、一度の呼び出しで周を続ける。
#[test]
fn a_wide_loop_of_many_blocks_is_one_module() {
    let mut pair = program(jit(0, Limits::DEFAULT), &FORKED_LOOP, true);
    pair.cpu.set_reg(Reg::Rcx, 1000);
    let ran = pair.stays_in_one_module("領域", 100_000);
    assert!(matches!(ran.exit, Exit::Trap(_)), "{ran:?}");
}

/// 周の無い分岐の先のブロックは、一つの module にまとめ、中では表を引かない。
#[test]
fn a_wide_branch_without_a_loop_is_one_module() {
    // test rcx,rcx; je 8; inc rax; inc rbx (8); hlt
    let code = [0x48, 0x85, 0xC9, 0x74, 0x03, 0x48, 0xFF, 0xC0, 0x48, 0xFF, 0xC3, 0xF4];
    for rcx in [0, 1] {
        let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
        pair.cpu.set_reg(Reg::Rcx, rcx);
        pair.run("分岐", None, 100);
        assert_eq!(pair.jit.blocks(), 1);
    }
}

/// ループから出る先のブロックは、ループの module に入れず、別に置く。
#[test]
fn a_wide_region_leaves_out_blocks_off_the_loop() {
    // dec rcx; jne 0; inc rax; inc rbx; hlt
    let code = [0x48, 0xFF, 0xC9, 0x75, 0xFB, 0x48, 0xFF, 0xC0, 0x48, 0xFF, 0xC3, 0xF4];
    let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
    pair.cpu.set_reg(Reg::Rcx, 100);
    pair.run("外", None, 100_000);
    assert_eq!(pair.jit.blocks(), 2);
}

/// 周の中の、自分へ分岐するブロックは同じ module の中で回る。遅延したフラグの繰り上がりを次の周の自分だけが読んでも、どの実行量でも
/// 参照実行器と同じに止まる。
#[test]
fn a_wide_inner_block_loops_inside_its_region() {
    let code = [
        0xB9, 0x05, 0x00, 0x00, 0x00, // mov ecx,5
        0x48, 0x11, 0xD8, //             adc rax,rbx
        0x49, 0x39, 0xC0, //             cmp r8,rax
        0xE2, 0xF8, //                   loop 5
        0x48, 0x83, 0xEA, 0x01, //       sub rdx,1
        0x75, 0xED, //                   jne 0
        0xF4, //                         hlt
    ];
    let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
    pair.cpu.set_reg(Reg::Rbx, 1);
    pair.cpu.set_reg(Reg::R8, 2);
    let start = pair.cpu;
    pair.cpu.set_reg(Reg::Rdx, 1000);
    pair.run("内側", None, 100_000);
    assert_eq!(pair.jit.blocks(), 1, "{:?}", pair.jit.stats());
    for budget in 1..=60 {
        pair.cpu = start;
        pair.cpu.set_reg(Reg::Rdx, 3);
        pair.run(&format!("実行量 {budget}"), None, budget);
    }
}

/// フラグは遅延した形のままブロックの境を越える。CF を残す命令 (INC・DEC) の次のブロックが、その前の CMP の CF を読んでも、
/// どの実行量でも参照実行器と同じ。
#[test]
fn x64_flags_cross_blocks_until_they_are_read() {
    let code = [
        0x48, 0x39, 0xD8, //       0: cmp rax,rbx
        0x74, 0x00, //             3: je 5
        0x48, 0xFF, 0xC2, //       5: inc rdx
        0x74, 0x00, //             8: je 10
        0x72, 0x04, //            10: jc 16
        0x48, 0xFF, 0xC6, //      12: inc rsi
        0x90, //                  15: nop
        0x48, 0x83, 0xD7, 0x00, // 16: adc rdi,0
        0x48, 0x01, 0xD8, //      20: add rax,rbx
        0x48, 0xFF, 0xC9, //      23: dec rcx
        0x75, 0xE4, //            26: jne 0
        0xF4, //                  28: hlt
    ];
    let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
    pair.cpu.set_reg(Reg::Rax, 1);
    pair.cpu.set_reg(Reg::Rbx, 7);
    let start = pair.cpu;
    for budget in 1..=100 {
        pair.cpu = start;
        pair.cpu.set_reg(Reg::Rcx, 8);
        pair.run(&format!("実行量 {budget}"), None, budget);
    }
}

/// 領域はどの実行量でも参照実行器と同じ命令の数で止まり、入口でないブロックが書き換わっても新しい命令を実行する。
#[test]
fn an_x64_region_stops_at_every_budget() {
    let mut pair = program(jit(0, Limits::DEFAULT), &FORKED_LOOP, true);
    let start = pair.cpu;
    for budget in 1..=60 {
        pair.cpu = start;
        pair.cpu.set_reg(Reg::Rcx, 8);
        pair.run(&format!("実行量 {budget}"), None, budget);
    }
    // inc rbx を dec rbx にする。
    pair.write(CODE + 7, &[0x48, 0xFF, 0xCB]);
    pair.cpu = start;
    pair.cpu.set_reg(Reg::Rcx, 8);
    pair.run("書き換え", None, 1000);
}

/// 実行の合間にホストが命令を書くか、頁の対応を変えたら、つないだブロックも新しい命令を実行する。
#[test]
fn x64_code_changed_between_runs_is_translated_again() {
    // 0: jmp 窓の 0x80    0x80: mov eax,1; dec rcx; jne 窓の 0x80; hlt
    let mut code = Vec::new();
    branch(&mut code, None, usize::try_from(WINDOW - CODE).unwrap() + 0x80);
    code.resize(0x80, 0xF4);
    code.extend([0xB8, 1, 0, 0, 0, 0x48, 0xFF, 0xC9, 0x75, 0xF6]);
    let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
    let go = |pair: &mut Pair<X64>, expected: u64| {
        pair.cpu.rip = CODE;
        pair.cpu.set_reg(Reg::Rcx, 10);
        pair.run("変更の後", None, 1000);
        assert_eq!(pair.cpu.reg(Reg::Rax), expected);
    };
    go(&mut pair, 1);
    pair.write(CODE + 0x81, &[2]);
    go(&mut pair, 2);
    // 窓を、命令の頁を写して即値を 3 にしたデータの頁へ付け替える。
    let mut page = pair.reference.contents()[..0x1000].to_vec();
    page[0x81] = 3;
    pair.write(DATA + 0x1000, &page);
    for map in [Some((2, true)), Some((0, true))] {
        pair.reference.remap(6, map);
        pair.actual.remap(6, map);
        go(&mut pair, if map == Some((2, true)) { 3 } else { 2 });
    }
    pair.reference.remap(6, None);
    pair.actual.remap(6, None);
    pair.cpu.rip = CODE;
    let ran = pair.run("対応を外した後", None, 1000);
    assert!(matches!(ran.exit, Exit::Fault(fault) if fault.access == Access::Execute), "{ran:?}");
}

/// 置き場の上限がどれだけ小さくても、参照実行器と同じに動き、置いたブロックは上限を越えない。
#[test]
fn any_x64_cache_limits_run_the_same_as_the_reference() {
    for (blocks, bytes) in [(0, 1 << 20), (1, 1 << 20), (2, 1 << 20), (3, 1 << 20), (100, 0), (100, 700), (100, 2000)] {
        for after in [0, COLD] {
            let mut pair = program(jit(after, Limits { blocks, bytes }), &calling_loop(), true);
            pair.cpu.set_reg(Reg::Rcx, 50);
            assert_eq!(pair.run(&format!("{blocks} 個 {bytes} バイト"), None, 10_000).steps, 350);
            assert!(pair.jit.blocks() <= blocks);
        }
    }
}

/// 冷たい入口は、翻訳したブロックが始まる番地だけで数え、まとめて一つの module に読み込む。
#[test]
fn cold_x64_runs_enter_only_where_blocks_start() {
    let mut pair = program(jit(COLD, Limits::DEFAULT), &calling_loop(), true);
    pair.cpu.set_reg(Reg::Rcx, 100);
    assert_eq!(pair.run("冷たい入口", None, 10_000).steps, 700);
    let stats = pair.jit.stats();
    // 四つのブロックを COLD 周だけ参照実行器で走らせる。
    assert_eq!((stats.fallbacks.cold, stats.translated), (u64::from(COLD) * 4, 4), "{stats:?}");
    assert_eq!(pair.jit.blocks(), 4);
    // 持ち上げない命令 (PUSHF) の前で区切る: inc rax; pushf; inc rax; hlt
    let mut pair = program(jit(COLD, Limits::DEFAULT), &[0x48, 0xFF, 0xC0, 0x9C, 0x48, 0xFF, 0xC0], true);
    pair.run("持ち上げない命令", None, 100);
    let stats = pair.jit.stats();
    assert_eq!((stats.fallbacks.cold, stats.fallbacks.unplaced), (2, 2), "{stats:?}");
}

/// 共有しない実行では import だけの形を使い、実行を始め直せば前の形を残さない。
#[test]
fn wide_memory_path_changes_only_between_empty_caches() {
    use sake_wasm::wide::MemoryPath;
    let mut pair = program(jit(0, Limits::DEFAULT), &calling_loop(), false);
    let start = pair.cpu;
    let mut lengths = Vec::new();
    for path in [MemoryPath::ImportOnly, MemoryPath::Guarded, MemoryPath::ImportOnly] {
        match path {
            MemoryPath::ImportOnly => pair.jit.forget_with_memory(path),
            MemoryPath::Guarded => pair.jit.forget(),
        }
        assert_eq!((pair.jit.blocks(), pair.jit.bytes()), (0, 0));
        pair.cpu = start;
        pair.cpu.set_reg(Reg::Rcx, 50);
        assert_eq!(pair.run("メモリへの経路", None, 10_000).steps, 350);
        assert!(pair.jit.blocks() > 0);
        lengths.push(pair.jit.bytes());
    }
    assert!(lengths[0] < lengths[1]);
    assert_eq!(lengths[0], lengths[2]);
}
