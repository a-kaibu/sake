//! 64 ビットの x86 の統括を、参照実行器 (sake-x64) の `run` と照合する。

use sake_cpu::exec::BlockLimit;
use sake_guestmem::WidePage;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::RegionSource;
use sake_harness::Rng;
use sake_harness::wide::{CODE, DATA};
use sake_harness::x64::encoding;
use sake_isa::{Access, Addr64, Bus, Gate};
use sake_ssa::lift::Reach;
use sake_ssa::x64::X64;
use sake_ssa::x64::lift::reach;
use sake_wasm::abi::Running;
use sake_wasm::dispatch::{Broken, Chain, Limits, Loader};
use sake_wasm::wide::dispatch::{Called, Engine, Profile, WideTranslator};
use sake_wasmi::wide::Wasmi;
use sake_wasmi::{Block, WasmiRegion};
use sake_x64::exec::{Exit, fetch_decode, run};
use sake_x64::{Cpu, Reg};

use super::wide_pair::{COLD, Jit, Pair, Subject, jit, memory, runs_match};
use super::wide_ram::{Paged, WINDOW};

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
fn blocks(rng: &mut Rng) -> Vec<u8> {
    let mut code = Vec::new();
    let mut starts = Vec::new();
    for _ in 0..3 {
        starts.push(code.len());
        for _ in 0..=rng.below(6) {
            let bytes = loop {
                let bytes = encoding(rng);
                let mut flat = sake_harness::Flat { base: CODE, read_only: u64::MAX, bytes: bytes.to_vec() };
                let Ok(inst) = fetch_decode(&mut flat, CODE) else { continue };
                // 完了しない命令 (INT3・HLT など) は少しだけにする。
                if matches!(reach(inst.op), Reach::Inside) || rng.below(6) == 0 {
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
    let ran = pair.run("領域", None, 100_000);
    assert!(matches!(ran.exit, Exit::Trap(_)), "{ran:?}");
    let stats = pair.jit.stats();
    assert!(pair.jit.blocks() == 1 && stats.translated == 1 && stats.calls < 3, "{} {stats:?}", pair.jit.blocks());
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

/// ブロックは互いにつながり、一度の呼び出しで周を続ける。表に載った頁へのアクセスは遅い経路へ来ない。
#[test]
fn x64_blocks_chain_without_returning_to_the_host() {
    let mut pair = program(jit(0, Limits::DEFAULT), &calling_loop(), true);
    pair.cpu.set_reg(Reg::Rcx, 1000);
    let ran = pair.run("つなぎ", None, 100_000);
    assert_eq!((ran.steps, matches!(ran.exit, Exit::Trap(_))), (7000, true));
    let stats = pair.jit.stats();
    assert!(stats.calls < 20 && stats.links == 4 && pair.actual.slow < 20, "{stats:?} {}", pair.actual.slow);
    // つなぎは実行をまたいで残る。
    for _ in 0..3 {
        pair.cpu.rip = CODE;
        pair.cpu.set_reg(Reg::Rcx, 100);
        pair.run("二度目", None, 100_000);
    }
    assert_eq!(pair.jit.stats().links, 4);
}

/// つないだブロックが、つないだ別のブロックの命令を (そのままの番地からも別名からも) 書き換えると、次に入るときは新しい命令を実行する。
#[test]
fn x64_code_rewritten_by_a_linked_block_runs_anew() {
    for target in [CODE + 0x40, WINDOW + 0x40] {
        // 0: mov [rdi],cl; jmp 0x40    0x40: add rax,imm8 (0x43 が即値); dec rcx; jne 0; hlt
        let mut code = vec![0x88, 0x0F];
        branch(&mut code, None, 0x40);
        code.resize(0x40, 0xF4);
        code.extend([0x48, 0x83, 0xC0, 0x00, 0x48, 0xFF, 0xC9]);
        branch(&mut code, Some(5), 0);
        for fast in [false, true] {
            let mut pair = program(jit(1, Limits::DEFAULT), &code, fast);
            pair.cpu.set_reg(Reg::Rdi, target + 3);
            pair.cpu.set_reg(Reg::Rcx, 100);
            let ran = pair.run("書き換え", None, 10_000);
            assert_eq!(ran.steps, 500);
            assert_eq!(pair.cpu.reg(Reg::Rax), 5050);
            assert!(pair.jit.stats().invalidated > 50);
        }
    }
}

/// つないだ先のブロックが、入口のブロックとは別の頁にある自分の続きの命令を (別名からも) 書き換えたら、その周から新しい命令を実行する。
#[test]
fn a_linked_x64_block_that_rewrites_itself_runs_the_new_code() {
    // 0: jmp 0x1040    0x1040: mov [rdi],cl; add rax,imm8 (0x1045 が即値); dec rcx; jne 0; hlt
    let mut code = Vec::new();
    branch(&mut code, None, 0x1040);
    code.resize(0x1040, 0xF4);
    code.extend([0x88, 0x0F, 0x48, 0x83, 0xC0, 0x00, 0x48, 0xFF, 0xC9]);
    branch(&mut code, Some(5), 0);
    code.push(0xF4);
    for target in [DATA + 0x45, WINDOW + 0x45] {
        let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
        pair.reference.remap(6, Some((1, true)));
        pair.actual.remap(6, Some((1, true)));
        // 一周目は別の頁へ書いて、二つのブロックをつなぐ。
        pair.cpu.set_reg(Reg::Rdi, DATA + 0x1000);
        pair.cpu.set_reg(Reg::Rcx, 2);
        pair.run("書き換えの前", None, 100);
        pair.cpu.rip = CODE;
        pair.cpu.set_reg(Reg::Rdi, target);
        pair.cpu.set_reg(Reg::Rcx, 100);
        pair.run("書き換え", None, 10_000);
        assert_eq!(pair.cpu.reg(Reg::Rax), 5050);
    }
}

/// 見張った頁への書き込みでつなぎを外した後も、書かれていない頁のブロックはまたつながる。
#[test]
fn x64_blocks_chain_again_after_a_write_to_a_watched_page() {
    // 0: jmp 0x1040    0x1040: jmp 0x40    0x40: mov [rdi],cl; mov rdi,rsi; jmp 0x60    0x60: dec rcx; jne 0x40; hlt
    let mut code = Vec::new();
    branch(&mut code, None, 0x1040);
    code.resize(0x40, 0xF4);
    code.extend([0x88, 0x0F, 0x48, 0x89, 0xF7]);
    branch(&mut code, None, 0x60);
    code.resize(0x60, 0xF4);
    code.extend([0x48, 0xFF, 0xC9]);
    branch(&mut code, Some(5), 0x40);
    code.resize(0x1040, 0xF4);
    branch(&mut code, None, 0x40);
    let mut pair = program(jit(0, Limits::DEFAULT), &code, true);
    // 一周だけ書いて全てのブロックをつなぎ、次の実行の一周目で、つないだブロック (0x1040) の頁を書く。
    for (to, rounds) in [(DATA + 0x1000, 3), (DATA + 0x100, 100)] {
        pair.cpu.rip = CODE;
        pair.cpu.set_reg(Reg::Rsi, DATA + 0x1000);
        pair.cpu.set_reg(Reg::Rdi, to);
        pair.cpu.set_reg(Reg::Rcx, rounds);
        pair.run("見張った頁への書き込み", None, 10_000);
    }
    assert!(pair.jit.stats().calls < 20, "{:?}", pair.jit.stats());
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

/// 何も読み込めない実行器。
struct Failing(Wasmi<X64>);

impl RegionSource for Failing {
    type Region = WasmiRegion;

    fn region(&mut self) -> WasmiRegion {
        self.0.region()
    }
}

impl Loader<Addr64> for Failing {
    type Module = Block;
    type Error = &'static str;

    fn instantiate(&mut self, _: &sake_wasm::batch::Batch) -> Result<Vec<Block>, &'static str> {
        Err("読み込めない")
    }

    fn link(&mut self, _: sake_wasm::abi::Slot, _: Addr64, _: &Block) -> Result<(), &'static str> {
        Ok(())
    }

    fn unlink(&mut self) {}

    fn unlink_slot(&mut self, _slot: sake_wasm::abi::Slot) {}

    fn release(&mut self, _: Block) {}

    fn held(&self) -> usize {
        0
    }
}

impl Engine<X64> for Failing {
    const SHARES_GUEST: bool = false;

    fn call<B: Backing<Addr64, WidePage>>(&mut self, _: &Block, _: &mut Cpu, _: &mut B, _: u64, _: Running<Addr64, WidePage>, _: &Chain<Addr64, WidePage>) -> Result<Called, &'static str> {
        Err("呼べない")
    }
}

/// 実行器が失敗したら、その理由で止まり、完了した命令の分だけ進んでいる。
#[test]
fn a_failing_wide_engine_stops_the_run_with_its_error() {
    let mut failing = WideTranslator::<X64, Failing, Block>::new(Failing(Wasmi::new().unwrap()), Profile { translate_after: 1, ..Profile::OPTIMIZING }, Limits::DEFAULT);
    let region = failing.engine_mut().region();
    let mut memory = Paged::new(region, &memory::<X64>(&mut Rng::new(1), &[0x48, 0xFF, 0xC0, 0xEB, 0xFB]), false, false);
    let mut cpu = Cpu::new(CODE);
    // 一周目 (inc rax; jmp) は参照実行器が実行し、二周目に翻訳して失敗する。
    assert_eq!(failing.run(&mut cpu, &mut memory, None, 100), Err(Broken::Engine("読み込めない")));
    assert_eq!((cpu.reg(Reg::Rax), cpu.rip), (1, CODE));
}

/// 翻訳した後でも、TF が立っていれば一命令ごとに止まる。
#[test]
fn a_trap_flag_stops_after_every_instruction() {
    let mut pair = program(jit(0, Limits::DEFAULT), &calling_loop(), true);
    pair.cpu.set_reg(Reg::Rcx, 10);
    pair.run("TF の前", None, 35);
    let flags = pair.cpu.flags.bits();
    for _ in 0..7 {
        pair.cpu.flags = sake_cpu::Flags::from_bits(flags | sake_cpu::Flags::TF);
        let ran = pair.run("TF", None, 100);
        assert_eq!((ran.steps, ran.exit), (1, Exit::Trap(sake_x64::inst::Trap::SingleStep)));
    }
}

/// ブロックの命令の数の上限は、翻訳したブロックも参照実行器の区切りも守る。
#[test]
fn x64_block_limits_hold() {
    let code = [0x48, 0xFF, 0xC0].repeat(20);
    for limit in [1, 3, 7] {
        let profile = Profile { block_limit: BlockLimit::new(limit).unwrap(), translate_after: 1, batch_after: 1, ..Profile::OPTIMIZING };
        let mut pair = program(WideTranslator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT), &code, true);
        for _ in 0..3 {
            pair.cpu.rip = CODE;
            assert_eq!(pair.run("上限", None, 100).steps, 20);
        }
        assert_eq!(pair.jit.blocks(), 20usize.div_ceil(limit));
    }
}
