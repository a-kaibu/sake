//! 書き込みの転送の試験: 書いた番地を読む列で、読み出しは書いた値に転送されて作用が減り、
//! 参照実行器と同じに動く。

use sake_cpu::exec::BlockLimit;
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::Block;
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;

use crate::harness::{CODE, DATA, Case, Ram, Rng, compare};

/// メモリを HLT で埋め、先頭に命令の列 `code` を置く。
fn halt_after(code: &[u8]) -> Ram {
    let mut ram = Ram::new(false);
    ram.code_mut().fill(0xF4);
    ram.bytes[..code.len()].copy_from_slice(code);
    ram
}

/// ブロックの、一語の読み出しの作用の数。
fn word_loads(block: &Block) -> usize {
    block.effects.iter().filter(|effect| matches!(effect, sake_ssa::ir::Effect::Load { .. })).count()
}

/// 列 `code` を入口の状態 `cpu` と種 `seed` のメモリから持ち上げ、簡約して削減と転送を掛けたブロック
/// (整っていることと参照実行器との一致も確かめる) と、掛ける前のブロック。
fn deduped_case(code: &[u8], cpu: sake_cpu::Cpu, seed: u64, what: &str) -> (Block, Block) {
    let mut ram = halt_after(code);
    ram.randomize_data(&mut Rng::new(seed));
    let case = Case { ram, cpu };
    let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
    let deduped = simplify(&dedupe_loads(&block));
    assert!(deduped.well_formed());
    compare(&deduped, &case).unwrap_or_else(|error| panic!("{what}: {error}"));
    (block, deduped)
}

/// 書き込んだ番地をそのまま読む列で、読み出しは書いた値に転送されて作用が減り、参照実行器と同じに動く。
#[test]
fn forwarded_loads_match_the_reference() {
    // mov [DATA], eax; mov ecx, [DATA]; mov edx, [DATA]; hlt — 読み出しは両方とも転送できる。
    let data = DATA.to_le_bytes();
    let code = [0xA3, data[0], data[1], data[2], data[3], 0x8B, 0x0D, data[0], data[1], data[2], data[3], 0x8B, 0x15, data[0], data[1], data[2], data[3]];
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(sake_cpu::Reg::Eax, 0x1234_5678);
    let (block, deduped) = deduped_case(&code, cpu, 7, "転送");
    assert_eq!((word_loads(&block), word_loads(&deduped)), (2, 0), "読み出しは両方とも転送で除ける");
}

/// 間に書き込みのある読み出しは転送しない (別名の頁で元の番地を変えうる)。広い書き込みと読み出しも同じ。
#[test]
fn forwarding_does_not_cross_an_intervening_store() {
    // mov [DATA], eax; mov [DATA+4], ebx; mov ecx, [DATA]; hlt — 間の書き込みが別名で重なりうるので転送できない。
    let data = DATA.to_le_bytes();
    let next = DATA.checked_add(4).unwrap().to_le_bytes();
    let code = [
        vec![0xA3, data[0], data[1], data[2], data[3]],
        vec![0x89, 0x1D, next[0], next[1], next[2], next[3]],
        vec![0x8B, 0x0D, data[0], data[1], data[2], data[3]],
    ]
    .concat();
    let ram = halt_after(&code);
    let case = Case { ram, cpu: sake_cpu::Cpu::new(CODE) };
    let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
    let deduped = simplify(&dedupe_loads(&block));
    assert_eq!(word_loads(&deduped), word_loads(&block), "間に書き込みがあれば転送しない");
    compare(&deduped, &case).unwrap_or_else(|error| panic!("転送しない: {error}"));
}

/// 広い書き込み (movsd の 8 バイト) をそのまま広く読む列で、読み出しと欄は転送されて参照実行器と同じに動く。
#[test]
fn forwarded_wide_loads_match_the_reference() {
    // movsd [esp-16], xmm1; movsd xmm2, [esp-16]; hlt
    let code: Vec<u8> = vec![0xF2, 0x0F, 0x11, 0x4C, 0x24, 0xF0, 0xF2, 0x0F, 0x10, 0x54, 0x24, 0xF0];
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(sake_cpu::Reg::Esp, DATA.checked_add(0x2000).unwrap());
    cpu.sse.xmm[1] = 0xEFCD_AB89u128 << 32 | 0x6745_2301;
    let (block, deduped) = deduped_case(&code, cpu, 11, "広い転送");
    let wides = |block: &Block| block.effects.iter().filter(|effect| matches!(effect, sake_ssa::ir::Effect::LoadWide { .. })).count();
    assert_eq!((wides(&block), wides(&deduped)), (1, 0), "広い読み出しは転送で除ける");
}
