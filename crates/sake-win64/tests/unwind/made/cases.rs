//! 手で組んだ場合ごとの試験。

use sake_isa::Addr64;
use sake_win64::unwind::{Failure, Function, Guest, Handler, leaf, unwind};
use sake_x64::Reg;

use super::*;
use crate::world::{RETURN, STACK, World, state};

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
