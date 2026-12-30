//! 手で組んだバイト列。clang の作らない形も、始めと終わりの全ての位置で確かめる。

use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_harness::Rng;
use sake_win64::unwind::{Function, unwind};
use sake_x64::exec::{fetch_decode, step_inst};
use sake_x64::{Cpu, Reg, XmmReg};

use crate::world::{RETURN, STACK, World, differences, state};

/// 手で組むイメージの番地と、その中の置き場所。
pub(super) const BASE: u64 = 0x1_8000_0000;
pub(super) const CODE: u32 = 0x1000;
pub(super) const INFO: u32 = 0x2000;
/// 続きの部分の始まり。
pub(super) const PART: u32 = 0x1100;

/// 始めの操作。
#[derive(Clone, Copy, Debug)]
pub(super) enum Act {
    Push(u8),
    Allocate(u32),
    Frame { reg: u8, distance: u8 },
    Save { reg: u8, slot: u16 },
    SaveVector { reg: u8, slot: u16 },
    Epilogue,
}

/// 欄 `[位置, 操作 | 番号 << 4]` と、その後ろの数。`far` なら、数が小さくても広い形にする。
pub(super) fn code(end: u8, act: Act, far: bool) -> Vec<u8> {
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
pub(super) fn info(flags: u8, acts: &[Act], frame: Option<(u8, u8)>, far: bool, tail: &[u8]) -> Vec<u8> {
    let epilogue = acts.iter().any(|act| matches!(act, Act::Epilogue));
    let codes: Vec<u8> = acts.iter().zip(1u8..=u8::MAX).collect::<Vec<_>>().into_iter().rev().flat_map(|(act, end)| code(end, *act, far)).collect();
    let register = frame.map_or(0, |(reg, distance)| reg | distance << 4);
    let mut bytes = vec![if epilogue { 2 } else { 1 } | flags << 3, u8::try_from(acts.len()).unwrap(), u8::try_from(codes.len() / 2).unwrap(), register];
    bytes.extend(&codes);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes.extend(tail);
    bytes
}

pub(super) fn row(function: Function) -> Vec<u8> {
    [function.start, function.end, function.unwind].iter().flat_map(|part| part.to_le_bytes()).collect()
}

/// 命令が全て INT3 のイメージ。
pub(super) fn made(table: Vec<Function>, parts: &[(u32, Vec<u8>)]) -> World {
    let mut image = vec![0xCC; 0x3000];
    for (at, bytes) in parts {
        let at = usize::try_from(*at).unwrap();
        image.iter_mut().skip(at).zip(bytes).for_each(|(place, byte)| *place = *byte);
    }
    World { base: BASE, image, table, written: BTreeMap::new(), seed: 7 }
}

pub(super) const WHOLE: Function = Function { start: CODE, end: PART, unwind: INFO };

/// 操作を CPU とメモリに行う。
pub(super) fn perform(world: &mut World, cpu: &mut Cpu, act: Act) {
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
pub(super) fn prologue() -> impl Strategy<Value = Vec<Act>> {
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
pub(super) fn closing(acts: &[Act], frame: Option<(u8, u8)>, wide: bool) -> Vec<u8> {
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

mod cases;
