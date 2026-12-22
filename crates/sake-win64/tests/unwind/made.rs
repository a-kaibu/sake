//! 手で組んだバイト列。clang の作らない形も、始めと終わりの全ての位置で確かめる。

use std::collections::BTreeMap;

use proptest::prelude::*;
use sake_harness::Rng;
use sake_isa::Addr64;
use sake_win64::unwind::{Failure, Function, Guest, Handler, leaf, unwind};
use sake_x64::exec::{fetch_decode, step_inst};
use sake_x64::{Cpu, Reg, XmmReg};

use crate::world::{RETURN, STACK, World, differences, state};

/// 手で組むイメージの番地と、その中の置き場所。
const BASE: u64 = 0x1_8000_0000;
const CODE: u32 = 0x1000;
const INFO: u32 = 0x2000;
/// 続きの部分の始まり。
const PART: u32 = 0x1100;

/// 始めの操作。
#[derive(Clone, Copy, Debug)]
enum Act {
    Push(u8),
    Allocate(u32),
    Frame { reg: u8, distance: u8 },
    Save { reg: u8, slot: u16 },
    SaveVector { reg: u8, slot: u16 },
    Epilogue,
}

/// 欄 `[位置, 操作 | 番号 << 4]` と、その後ろの数。`far` なら、数が小さくても広い形にする。
fn code(end: u8, act: Act, far: bool) -> Vec<u8> {
    let wide = |[near, wide]: [u8; 2], number: u8, slot: u16, size: u32| {
        if far {
            [vec![end, wide | number << 4], u32::from(slot).wrapping_mul(size).to_le_bytes().to_vec()].concat()
        } else {
            [vec![end, near | number << 4], slot.to_le_bytes().to_vec()].concat()
        }
    };
    match act {
        Act::Push(reg) => vec![end, reg << 4],
        Act::Allocate(size) if size <= 128 && !far => vec![end, 2 | u8::try_from((size / 8).wrapping_sub(1)).unwrap() << 4],
        Act::Allocate(size) if size < 0x8_0000 && !far => [vec![end, 1], u16::try_from(size / 8).unwrap().to_le_bytes().to_vec()].concat(),
        Act::Allocate(size) => [vec![end, 0x11], size.to_le_bytes().to_vec()].concat(),
        Act::Frame { .. } => vec![end, 3],
        Act::Save { reg, slot } => wide([4, 5], reg, slot, 8),
        Act::SaveVector { reg, slot } => wide([8, 9], reg, slot, 16),
        Act::Epilogue => vec![end, 6],
    }
}

/// 巻き戻しの情報。操作は行った順で受け取り、一つを 1 バイトの命令とみなす。
fn info(flags: u8, acts: &[Act], frame: Option<(u8, u8)>, far: bool, tail: &[u8]) -> Vec<u8> {
    let epilogue = acts.iter().any(|act| matches!(act, Act::Epilogue));
    let codes: Vec<u8> = acts.iter().zip(1u8..=u8::MAX).collect::<Vec<_>>().into_iter().rev().flat_map(|(act, end)| code(end, *act, far)).collect();
    let register = frame.map_or(0, |(reg, distance)| reg | distance << 4);
    let mut bytes = vec![if epilogue { 2 } else { 1 } | flags << 3, u8::try_from(acts.len()).unwrap(), u8::try_from(codes.len() / 2).unwrap(), register];
    bytes.extend(&codes);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes.extend(tail);
    bytes
}

fn row(function: Function) -> Vec<u8> {
    [function.start, function.end, function.unwind].iter().flat_map(|part| part.to_le_bytes()).collect()
}

/// 命令が全て INT3 のイメージ。
fn made(table: Vec<Function>, parts: &[(u32, Vec<u8>)]) -> World {
    let mut image = vec![0xCC; 0x3000];
    for (at, bytes) in parts {
        let at = usize::try_from(*at).unwrap();
        image.iter_mut().skip(at).zip(bytes).for_each(|(place, byte)| *place = *byte);
    }
    World { base: BASE, image, table, written: BTreeMap::new(), seed: 7 }
}

const WHOLE: Function = Function { start: CODE, end: PART, unwind: INFO };

/// 操作を CPU とメモリに行う。
fn perform(world: &mut World, cpu: &mut Cpu, act: Act) {
    let rsp = cpu.reg(Reg::Rsp);
    match act {
        Act::Push(reg) => {
            let top = rsp.wrapping_sub(8);
            cpu.set_reg(Reg::Rsp, top);
            world.write(top, &cpu.reg(Reg::from_bits(reg)).to_le_bytes());
        }
        Act::Allocate(size) => cpu.set_reg(Reg::Rsp, rsp.wrapping_sub(size.into())),
        Act::Frame { reg, distance } => cpu.set_reg(Reg::from_bits(reg), rsp.wrapping_add(u64::from(distance) << 4)),
        Act::Save { reg, slot } => world.write(rsp.wrapping_add(u64::from(slot) << 3), &cpu.reg(Reg::from_bits(reg)).to_le_bytes()),
        Act::SaveVector { reg, slot } => world.write(rsp.wrapping_add(u64::from(slot) << 4), &cpu.xmm(XmmReg::from_bits(reg)).to_le_bytes()),
        Act::Epilogue => {}
    }
    cpu.rip = cpu.rip.wrapping_add(1);
}

/// 始めの並び: 積む、取る、枠を決める、退避する。退避は、取った中に重ならずに置く。
fn prologue() -> impl Strategy<Value = Vec<Act>> {
    let pushed = prop::sample::subsequence(vec![3u8, 5, 6, 7, 12, 13, 14, 15], 0..=8);
    let size = prop_oneof![40u32..0x800, 0x7_FFE0u32..0x8_0040].prop_map(|size| size.next_multiple_of(8).max(400));
    (pushed, size, any::<bool>(), 0u8..16, prop::sample::subsequence((6u8..16).collect::<Vec<_>>(), 0..=10), any::<bool>()).prop_map(|(regs, size, framed, distance, vectors, late)| {
        // 大きなスタックでは、退避の位置も 16 ビットに収まらない所に置く。
        let (single, double) = if size > 0x7_0000 { (0x3000u16.., 0x1804u16..) } else { (0.., 4..) };
        // 後ろの半分は積まずに、取ったスタックへ書く。
        let (early, saved) = regs.split_at(regs.len().div_ceil(2));
        let mut acts: Vec<Act> = early.iter().map(|reg| Act::Push(*reg)).collect();
        acts.push(Act::Allocate(size));
        let frame = early.first().filter(|_| framed).map(|reg| Act::Frame { reg: *reg, distance });
        acts.extend(frame.filter(|_| !late));
        acts.extend(saved.iter().zip(single).map(|(reg, slot)| Act::Save { reg: *reg, slot }));
        acts.extend(vectors.iter().zip(double).map(|(reg, slot)| Act::SaveVector { reg: *reg, slot }));
        acts.extend(frame.filter(|_| late));
        acts
    })
}

/// 始めの操作に対の、終わりの命令: スタックを戻し、積んだ逆の順に降ろして戻る。`wide` なら 32 ビットの数で書く。
fn closing(acts: &[Act], frame: Option<(u8, u8)>, wide: bool) -> Vec<u8> {
    let size = acts.iter().find_map(|act| if let Act::Allocate(size) = act { Some(*size) } else { None }).unwrap();
    let mut bytes = match frame {
        None => [vec![0x48, 0x81, 0xC4], size.to_le_bytes().to_vec()].concat(),
        Some((reg, distance)) => {
            let distance = size.wrapping_sub(u32::from(distance) << 4);
            let (mode, number) = match i8::try_from(distance) {
                Ok(near) if !wide => (0x60, near.to_le_bytes().to_vec()),
                Ok(_) | Err(_) => (0xA0, distance.to_le_bytes().to_vec()),
            };
            let index = if reg & 7 == 4 { vec![0x24] } else { vec![] };
            [vec![0x48 | reg >> 3, 0x8D, mode | reg & 7], index, number].concat()
        }
    };
    for act in acts.iter().rev() {
        if let Act::Push(reg) = act {
            bytes.extend(if *reg >= 8 { vec![0x41, 0x58 | reg & 7] } else { vec![0x58 | reg] });
        }
    }
    bytes.push(0xC3);
    bytes
}

proptest! {
    /// 任意の始めの並びを、任意の所まで行って巻き戻す。続きの部分に分けても、版 2 でも、広い形でも同じ。
    #[test]
    fn any_prologue_unwinds_from_any_step(acts in prologue(), split in 0usize..30, stop in 0usize..30, far: bool, epilogue: bool, seed: u64) {
        let frame = acts.iter().find_map(|act| if let Act::Frame { reg, distance } = act { Some((*reg, *distance)) } else { None });
        let split = split.min(acts.len());
        let (first, rest) = acts.split_at(split);
        // 続きの部分は、元の始めを終えた後に始まる。枠を先に決めたなら、続きの情報も枠を名乗る。
        let before = first.iter().any(|act| matches!(act, Act::Frame { .. }));
        let mut first = first.to_vec();
        if epilogue {
            first.insert(0, Act::Epilogue);
        }
        let part = Function { start: PART, end: PART + 0x100, unwind: INFO + 0x800 };
        let mut world = made(vec![WHOLE, part], &[
            (INFO, info(0, &first, frame.filter(|_| before), far, &[])),
            (INFO + 0x800, info(4, rest, frame, far, &row(WHOLE))),
        ]);
        world.write(STACK, &RETURN.to_le_bytes());
        let mut rng = Rng::new(seed | 1);
        let mut cpu = state(&mut rng, BASE + u64::from(CODE));
        let called = cpu;
        for (index, act) in first.iter().chain(rest).enumerate() {
            if index == first.len() {
                cpu.rip = BASE + u64::from(PART);
            }
            if index == stop {
                break;
            }
            perform(&mut world, &mut cpu, *act);
        }
        if stop > acts.len() {
            // 始めを終えた後は、退避したレジスタを自由に使う。枠があれば RSP も動く。
            for act in &acts {
                match act {
                    Act::Push(reg) | Act::Save { reg, .. } if frame.is_none_or(|(held, _)| held != *reg) => cpu.set_reg(Reg::from_bits(*reg), rng.next()),
                    Act::SaveVector { reg, .. } => cpu.set_xmm(XmmReg::from_bits(*reg), rng.next().into()),
                    Act::Push(_) | Act::Save { .. } | Act::Allocate(_) | Act::Frame { .. } | Act::Epilogue => {}
                }
            }
            if frame.is_some() {
                cpu.set_reg(Reg::Rsp, cpu.reg(Reg::Rsp).wrapping_sub(0x120));
            }
        }
        let here = if cpu.rip >= BASE + u64::from(PART) { part } else { WHOLE };
        let done = unwind(cpu, BASE, here, &mut world).unwrap();
        prop_assert_eq!(differences(&done.caller, &called), Vec::<String>::new());
    }

    /// 任意の始めに対の終わりの命令を実行し、一つ進むごとに巻き戻す。
    #[test]
    fn any_epilogue_unwinds_from_any_step(acts in prologue(), wide: bool, seed: u64) {
        let frame = acts.iter().find_map(|act| if let Act::Frame { reg, distance } = act { Some((*reg, *distance)) } else { None });
        let at = CODE + 0x40;
        let ending = closing(&acts, frame, wide);
        let mut world = made(vec![WHOLE], &[(INFO, info(0, &acts, frame, false, &[])), (at, ending.clone())]);
        world.write(STACK, &RETURN.to_le_bytes());
        let mut rng = Rng::new(seed | 1);
        let mut cpu = state(&mut rng, BASE + u64::from(CODE));
        let called = cpu;
        for act in &acts {
            perform(&mut world, &mut cpu, *act);
        }
        // 積んだレジスタは変わっている。書いて退避したものは、片付けの前に戻してある。
        for act in &acts {
            if let Act::Push(reg) = act && frame.is_none_or(|(held, _)| held != *reg) {
                cpu.set_reg(Reg::from_bits(*reg), rng.next());
            }
        }
        if frame.is_some() {
            cpu.set_reg(Reg::Rsp, cpu.reg(Reg::Rsp).wrapping_sub(0x120));
        }
        cpu.rip = BASE + u64::from(at);
        while cpu.rip != RETURN {
            let done = unwind(cpu, BASE, WHOLE, &mut world).unwrap();
            prop_assert_eq!(differences(&done.caller, &called), Vec::<String>::new(), "{:x?} の {:x}", ending, cpu.rip);
            let inst = fetch_decode(&mut world, cpu.rip).unwrap();
            step_inst(&mut cpu, &mut world, inst).unwrap();
        }
        prop_assert_eq!(differences(&cpu, &called), Vec::<String>::new());
    }
}

#[test]
fn the_handler_works_only_in_the_body() {
    let acts = [Act::Push(3), Act::Allocate(32)];
    let ending = vec![0x48, 0x83, 0xC4, 0x20, 0x5B, 0xC3];
    for (flags, exception, termination) in [(1, true, false), (2, false, true), (3, true, true)] {
        let mut world = made(vec![WHOLE], &[(INFO, info(flags, &acts, None, false, &0x1234u32.to_le_bytes())), (CODE + 9, ending.clone())]);
        world.write(STACK, &RETURN.to_le_bytes());
        let mut cpu = state(&mut Rng::new(9), BASE + u64::from(CODE));
        let called = cpu;
        for act in acts {
            assert_eq!(unwind(cpu, BASE, WHOLE, &mut world).unwrap().handler, None, "始めの途中");
            perform(&mut world, &mut cpu, act);
        }
        let body = unwind(cpu, BASE, WHOLE, &mut world).unwrap();
        assert_eq!(body.handler, Some(Handler { routine: 0x1234, data: INFO + 12, exception, termination }));
        assert_eq!(body.frame.get(), cpu.reg(Reg::Rsp));
        assert_eq!(differences(&body.caller, &called), Vec::<String>::new());
        cpu.rip = BASE + u64::from(CODE) + 9;
        assert_eq!(unwind(cpu, BASE, WHOLE, &mut world).unwrap().handler, None, "終わりの途中");
    }
}

/// 片付けの形と、似ているが違う形。違う形では、並びを取り消した結果になる。
#[test]
fn only_the_closing_shape_is_followed() {
    let acts = [Act::Push(5), Act::Allocate(0x80), Act::Frame { reg: 5, distance: 2 }];
    let part = Function { start: PART, end: PART + 0x100, unwind: INFO + 0x800 };
    let other = Function { start: PART + 0x100, end: PART + 0x200, unwind: INFO };
    let at = CODE + 0x20;
    let far = |target: u32| [vec![0xE9], target.wrapping_sub(at + 5).to_le_bytes().to_vec()].concat();
    // RSP がもう戻してある所で止まり、戻り先が頂にある。片付けと読めば頂から、読まなければ枠から戻る。
    for (bytes, closes) in [
        (vec![0xC3], true),
        (vec![0xC2, 8, 0], true),
        (vec![0xF3, 0xC3], true),
        (vec![0xEB, 0x10], false),
        (vec![0xEB, 0xDE], true),
        (far(PART + 0x10), false),
        (far(PART + 0x110), true),
        (far(0x2F00), true),
        (vec![0xFF, 0x25, 1, 2, 3, 4], true),
        (vec![0x48, 0xFF, 0xE0], true),
        (vec![0x49, 0xFF, 0x23], true),
        (vec![0xFF, 0xE0], false),
        (vec![0x48, 0xFF, 0xD0], false),
        (vec![0x90, 0xC3], false),
        (vec![0x48, 0x8D, 0x6D, 0x60, 0xC3], false),
        (vec![0x4C, 0x8D, 0x65, 0x60, 0xC3], false),
        (vec![0x67, 0x8D, 0x65, 0x60, 0xC3], false),
        (vec![0x50, 0x58, 0xC3], false),
        (vec![0x66, 0x58, 0xC3], false),
        (vec![0x48, 0x83, 0xEC, 0x20, 0xC3], false),
    ] {
        let mut world = made(vec![WHOLE, part, other], &[
            (INFO, info(0, &acts, Some((5, 2)), false, &[])),
            (INFO + 0x800, info(4, &[], Some((5, 2)), false, &row(WHOLE))),
            (at, bytes.clone()),
        ]);
        world.write(STACK, &RETURN.to_le_bytes());
        let mut cpu = state(&mut Rng::new(3), BASE + u64::from(CODE));
        for act in acts {
            perform(&mut world, &mut cpu, act);
        }
        let top = cpu.reg(Reg::Rsp) - 0x40;
        world.write(top, &0x1111u64.to_le_bytes());
        cpu.set_reg(Reg::Rsp, top);
        cpu.rip = BASE + u64::from(at);
        let done = unwind(cpu, BASE, WHOLE, &mut world).unwrap();
        assert_eq!(done.caller.rip, if closes { 0x1111 } else { RETURN }, "{bytes:x?}");
    }
    // 残りの命令が頂から降ろす長さと、降ろした値の行き先。
    for (bytes, below, popped) in [
        (vec![0x48, 0x83, 0xC4, 0x10, 0xC3], 0x10, None),
        (vec![0x48, 0x81, 0xC4, 0x20, 0, 0, 0, 0xC3], 0x20, None),
        (vec![0x5B, 0xC3], 8, Some(Reg::Rbx)),
        (vec![0x40, 0x5B, 0xC3], 8, Some(Reg::Rbx)),
        (vec![0x48, 0x5E, 0xC3], 8, Some(Reg::Rsi)),
        (vec![0x41, 0x5F, 0xC3], 8, Some(Reg::R15)),
    ] {
        let mut world = made(vec![WHOLE], &[(INFO, info(0, &acts, Some((5, 2)), false, &[])), (at, bytes.clone())]);
        world.write(STACK, &0x4444u64.to_le_bytes());
        world.write(STACK + below, &0x1111u64.to_le_bytes());
        let done = unwind(state(&mut Rng::new(3), BASE + u64::from(at)), BASE, WHOLE, &mut world).unwrap();
        assert_eq!((done.caller.rip, done.caller.reg(Reg::Rsp)), (0x1111, STACK + below + 8), "{bytes:x?}");
        assert!(popped.is_none_or(|reg| done.caller.reg(reg) == 0x4444), "{bytes:x?}");
    }
    // 枠のレジスタから戻す形: 基底と距離の書き方。
    for (reg, bytes) in [
        (5u8, vec![0x48, 0x8D, 0x65, 0x60, 0xC3]),
        (5, vec![0x48, 0x8D, 0xA5, 0x60, 0, 0, 0, 0xC3]),
        (3, vec![0x48, 0x8D, 0x23, 0xC3]),
        (12, vec![0x49, 0x8D, 0x24, 0x24, 0xC3]),
        (12, vec![0x49, 0x8D, 0x64, 0x24, 0x60, 0xC3]),
        (12, vec![0x49, 0x8D, 0xA4, 0x24, 0x60, 0, 0, 0, 0xC3]),
    ] {
        let mut world = made(vec![WHOLE], &[(INFO, info(0, &[Act::Allocate(8), Act::Frame { reg, distance: 0 }], Some((reg, 0)), false, &[])), (at, bytes.clone())]);
        let mut cpu = state(&mut Rng::new(3), BASE + u64::from(at));
        // 距離を書かない形は、枠そのものから戻る。
        let distance = if bytes.contains(&0x60) { 0x60 } else { 0 };
        world.write(cpu.reg(Reg::from_bits(reg)) + distance, &0x2222u64.to_le_bytes());
        let done = unwind(cpu, BASE, WHOLE, &mut world).unwrap();
        assert_eq!((done.caller.rip, done.caller.reg(Reg::Rsp)), (0x2222, cpu.reg(Reg::from_bits(reg)) + distance + 8), "{bytes:x?}");
        // 枠でないレジスタからなら、片付けではない。
        cpu.rip = BASE + u64::from(at);
        let mut plain = made(vec![WHOLE], &[(INFO, info(0, &[Act::Allocate(8)], None, false, &[])), (at, bytes)]);
        plain.write(STACK + 8, &RETURN.to_le_bytes());
        assert_eq!(unwind(cpu, BASE, WHOLE, &mut plain).unwrap().caller.rip, RETURN);
    }
}

/// CPU が例外で積む枠 (RIP・CS・RFLAGS・RSP・SS) を降ろすと、割り込まれた所そのものになる。
#[test]
fn a_machine_frame_returns_to_the_interrupted_place() {
    for error in [false, true] {
        let bytes = [vec![1, 0, 1, 0, 0, if error { 0x1A } else { 0x0A }], vec![0, 0]].concat();
        let mut world = made(vec![WHOLE], &[(INFO, bytes)]);
        let frame = STACK + if error { 8 } else { 0 };
        for (at, value) in [(0, 0x3333u64), (8, 0x33), (16, 0x202), (24, 0x7000_1000_0000), (32, 0x2B)] {
            world.write(frame + at, &value.to_le_bytes());
        }
        let cpu = state(&mut Rng::new(3), BASE + u64::from(CODE) + 4);
        let done = unwind(cpu, BASE, WHOLE, &mut world).unwrap();
        assert_eq!((done.caller.rip, done.caller.reg(Reg::Rsp)), (0x3333, 0x7000_1000_0000));
    }
}

/// 巻き戻しの情報の RVA が奇数の項目は、別の項目を指す。
#[test]
fn a_function_may_point_to_another() {
    let mut world = made(vec![WHOLE], &[(INFO, info(0, &[Act::Allocate(8)], None, false, &[])), (INFO + 0x100, row(WHOLE))]);
    world.write(STACK + 8, &RETURN.to_le_bytes());
    let cpu = state(&mut Rng::new(3), BASE + u64::from(CODE) + 4);
    let pointing = Function { unwind: INFO + 0x101, ..WHOLE };
    assert_eq!(unwind(cpu, BASE, pointing, &mut world).unwrap().caller.rip, RETURN);
}

#[test]
fn damaged_information_is_refused() {
    let round = Function { unwind: INFO, ..WHOLE };
    for (bytes, why) in [
        (vec![0, 0, 0, 0], "知らない版"),
        (vec![3, 0, 0, 0], "知らない版"),
        (vec![1, 0, 1, 0, 0, 7, 0, 0], "知らない操作"),
        (vec![1, 0, 1, 0, 0, 6, 0, 0], "版 1 に無い操作"),
        (vec![1, 0, 3, 0, 0, 0x21, 0, 0, 0, 0, 0, 0], "知らない取り方"),
        (vec![1, 0, 1, 0, 0, 0x2A, 0, 0], "知らない枠"),
        (vec![1, 0, 1, 0, 0, 1, 0, 0], "途中で終わる操作"),
        (vec![1, 0, 2, 0, 0, 5, 0, 0], "途中で終わる操作"),
        (info(4, &[], None, false, &row(round)), "輪になった続き"),
    ] {
        let mut world = made(vec![WHOLE], &[(INFO, bytes)]);
        let cpu = state(&mut Rng::new(3), BASE + u64::from(CODE) + 4);
        assert_eq!(unwind(cpu, BASE, WHOLE, &mut world), Err(Failure::Malformed), "{why}");
    }
}

/// 決まった番地から先を読めないメモリ。
struct Edge(World, u64);

impl Guest<u64> for Edge {
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), u64> {
        if at.get().wrapping_add(u64::try_from(out.len()).unwrap()) > self.1 {
            return Err(at.get());
        }
        self.0.copy(at, out);
        Ok(())
    }

    fn function(&mut self, rva: u32) -> Option<Function> {
        Guest::function(&mut self.0, rva)
    }
}

#[test]
fn a_leaf_returns_to_the_top_of_the_stack() {
    let mut world = made(vec![], &[]);
    world.write(STACK, &RETURN.to_le_bytes());
    let cpu = state(&mut Rng::new(3), BASE);
    assert_eq!(differences(&leaf(cpu, &mut world).unwrap(), &cpu), Vec::<String>::new());
    assert_eq!(leaf(cpu, &mut Edge(world, STACK + 7)), Err(Failure::Memory(STACK)));
}

/// 読めるメモリの端にある `ret` は、その先を読まずに片付けと分かる。スタックが読めなければ、その番地を報せる。
#[test]
fn an_ending_at_the_edge_of_memory_is_followed() {
    let last = BASE + u64::from(CODE) + 0x20;
    let mut world = made(vec![WHOLE], &[(INFO - 0x1800, info(0, &[Act::Allocate(8)], None, false, &[])), (CODE + 0x20, vec![0xC3])]);
    let mut cpu = state(&mut Rng::new(3), last);
    cpu.set_reg(Reg::Rsp, BASE + 0x100);
    world.write(BASE + 0x100, &RETURN.to_le_bytes());
    let function = Function { unwind: INFO - 0x1800, ..WHOLE };
    let mut edge = Edge(world, last + 1);
    assert_eq!(unwind(cpu, BASE, function, &mut edge).unwrap().caller.rip, RETURN);
    cpu.set_reg(Reg::Rsp, STACK);
    assert_eq!(unwind(cpu, BASE, function, &mut edge), Err(Failure::Memory(STACK)));
    cpu.rip = last + 1;
    assert_eq!(unwind(cpu, BASE, function, &mut edge), Err(Failure::Memory(last + 1)));
}
