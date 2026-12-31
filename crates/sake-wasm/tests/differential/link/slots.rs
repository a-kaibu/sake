//! つなぎの欄がぶつかる試験。

use sake_cpu::Reg;
use sake_cpu::exec::Exit;
use sake_cpu::inst::Trap;
use sake_harness::END;
use sake_wasm::dispatch::Limits;
use crate::harness::{CODE, Ram, jit, program, same_for};
use super::{jmp, put, rel32};

/// 衝突する番地を探すために足す命令の領域の長さ。
const FAR: u32 = 0x4_0000;

/// 互いに 8 バイト以上離れた、つなぎの表の同じ所に落ちる `count` 個の番地 (`key` が同じ。足した命令の領域の中)。
pub(super) fn colliding(count: usize, key: fn(u32) -> u32) -> Vec<u32> {
    let mut groups: sake_ordered::BTreeMap<u32, Vec<u32>> = sake_ordered::BTreeMap::new();
    for at in END..END + FAR - 8 {
        let group = groups.entry(key(at)).or_default();
        if group.last().is_none_or(|last| at.wrapping_sub(*last) >= 8) {
            group.push(at);
            if group.len() == count {
                return group.clone();
            }
        }
    }
    panic!("つなぎの表の同じ所に落ちる {count} 個の番地が無い");
}

/// 組 (隣り合う二つの欄)。
pub(super) fn set_of(at: u32) -> u32 {
    sake_wasm::abi::link_slot(at) >> 1
}

/// `entry` に `mov ecx, rounds; jmp 先頭` (10 バイト) を置き、ブロック `blocks` を順に回る繰り返しを置く: 最後以外の
/// ブロックは `jmp 次`、最後のブロックは `dec ecx; jnz 先頭; hlt`。どのブロックも一つの分岐で終わる (一つのブロックに
/// 一つの番地)。
pub(super) fn put_loop(ram: &mut Ram, entry: u32, blocks: &[u32], rounds: u32) {
    let [r0, r1, r2, r3] = rounds.to_le_bytes();
    put(ram, entry, &[0xB9, r0, r1, r2, r3]);
    let first = blocks[0];
    let jump = entry.wrapping_add(5);
    put(ram, jump, &jmp(jump, first));
    for pair in blocks.windows(2) {
        put(ram, pair[0], &jmp(pair[0], pair[1]));
    }
    let last = *blocks.last().unwrap();
    let [a, b, c, d] = rel32(last.wrapping_add(1), 6, first);
    put(ram, last, &[0x49, 0x0F, 0x85, a, b, c, d, 0xF4]);
}

/// CODE から [`put_loop`] の `rounds` 周の繰り返しを走らせるメモリと CPU。
pub(super) fn round_trip(blocks: &[u32], rounds: u32) -> (Ram, sake_cpu::Cpu) {
    let (mut ram, cpu) = program(&[]);
    ram.mem = sake_harness::Ram::with_far_code(true, FAR);
    put_loop(&mut ram, CODE, blocks, rounds);
    (ram, cpu)
}

/// [`round_trip`] を終わりまで走らせ、ホストから呼んだ回数とつないだ回数 (どちらも増えた分) を返す。
pub(super) fn host_calls_and_links(translator: &mut crate::harness::Jit, blocks: &[u32], rounds: u32) -> (u64, u64) {
    let (ram, cpu) = round_trip(blocks, rounds);
    let before = translator.stats();
    let (ran, after) = same_for(translator, &ram, cpu, None, 100_000);
    assert_eq!((ran.exit, after.reg(Reg::Ecx)), (Exit::Trap(Trap::Privileged), 0));
    let stats = translator.stats();
    (stats.calls.wrapping_sub(before.calls), stats.links.wrapping_sub(before.links))
}

/// 同じ欄に落ちる二つのブロックは、組の二つの欄に収まって互いにつながったまま走る (一つの欄に一つのブロックだけだと、
/// 行き来するたびに相手を追い出し、どの移りもホストへ返る)。
#[test]
pub(super) fn two_blocks_on_one_slot_both_stay_linked() {
    let blocks = colliding(2, sake_wasm::abi::link_slot);
    let slot = sake_wasm::abi::link_slot(blocks[0]);
    assert_eq!(sake_wasm::abi::link_partner(sake_wasm::abi::link_partner(slot)), slot);
    assert_eq!(sake_wasm::abi::link_partner(slot) >> 1, slot >> 1);
    let mut translator = jit(Limits::DEFAULT);
    let (calls, links) = host_calls_and_links(&mut translator, &blocks, 200);
    assert!(calls < 10 && links <= 4, "200 周でホストから {calls} 回呼び、{links} 回つないだ");
}

/// 一つの組を三つのブロックが取り合うと、組の入れ替えは初めの数回の後は 64 回の求めに一度だけになる: 組に残った二つは
/// 互いにつながり、ホストへ返るのは一周に一度 (残らなかった一つへの移り) で、つなぎ直しは周の数よりずっと少ない。
/// つなぎを全て外すと、組の覚えも初めに戻る (次の実行も初めの数回は入れ替える)。
#[test]
pub(super) fn three_blocks_on_one_set_swap_once_in_a_while() {
    let blocks = colliding(3, set_of);
    let mut translator = jit(Limits::DEFAULT);
    let (calls, links) = host_calls_and_links(&mut translator, &blocks, 640);
    assert!(calls <= 640 + 20, "640 周でホストから {calls} 回呼んだ");
    assert!(links <= 640 / 64 + 10, "640 周で {links} 回つないだ (取り合う組を毎回入れ替えている)");
    assert!(links > 640 / 64, "640 周で {links} 回しかつながない (取り合う組を入れ替えない)");
}

/// 組を取り合ったブロックがもう走らなければ、組に入れなかったブロックが欄を取り、やがてホストへ返らずに回る (取り合われた
/// 組でも入れ替えを止めない)。
#[test]
pub(super) fn a_block_that_stopped_running_gives_its_slot_up() {
    let blocks = colliding(5, set_of);
    let later = CODE + 0x10;
    let (mut ram, cpu) = round_trip(&blocks[..3], 640);
    put_loop(&mut ram, later, &blocks[3..], 1000);
    let mut translator = jit(Limits::DEFAULT);
    // 初めの三つで組を取り合わせ (つなぎは同じメモリの実行をまたいで残る)、次に残りの二つだけを回す。
    let mut first = cpu;
    assert_eq!(translator.run(&mut first, &mut ram, None, 100_000).unwrap().exit, Exit::Trap(Trap::Privileged));
    let mut second = cpu;
    second.eip = later;
    let before = translator.stats().calls;
    assert_eq!(translator.run(&mut second, &mut ram, None, 100_000).unwrap().exit, Exit::Trap(Trap::Privileged));
    assert_eq!(second.reg(Reg::Ecx), 0);
    let calls = translator.stats().calls - before;
    // 二つが組に入るまで (取り合われた組の入れ替えは 64 回の求めに一度、二つ分) は一周に一度ホストへ返り、その後は返らない。
    assert!(calls < 2 * 64 + 10, "1000 周でホストから {calls} 回呼んだ (走らないブロックが欄を持ち続けている)");
}
