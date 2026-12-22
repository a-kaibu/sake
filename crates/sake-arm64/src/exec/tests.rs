use super::*;
use crate::state::{Index, Reservation, Span};
use sake_isa::{Access, Cause};
use alloc::vec::Vec;

/// 番地 0 から始まる、全て触れられるメモリ。
struct Flat(Vec<u8>);

impl Flat {
    /// 命令 `code` を番地 0 から置いた 4096 バイト。
    fn new(code: &[u32]) -> Flat {
        let mut bytes: Vec<u8> = code.iter().flat_map(|word| word.to_le_bytes()).collect();
        bytes.resize(4096, 0);
        Flat(bytes)
    }

    fn range(&self, addr: Addr64, len: usize, access: Access) -> Result<core::ops::Range<usize>, MemFault<Addr64>> {
        let missing = MemFault { addr, access, cause: Cause::NotPresent };
        let first = usize::try_from(addr.get()).map_err(|_| missing)?;
        let end = first.checked_add(len).filter(|&end| end <= self.0.len()).ok_or(missing)?;
        Ok(first..end)
    }
}

impl Bus<Addr64> for Flat {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        out.copy_from_slice(&self.0[self.range(addr, out.len(), Access::Read)?]);
        Ok(())
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        out.copy_from_slice(&self.0[self.range(addr, out.len(), Access::Execute)?]);
        Ok(())
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        let range = self.range(addr, data.len(), Access::Write)?;
        self.0[range].copy_from_slice(data);
        Ok(())
    }
}

fn x(number: u8) -> Gpr {
    Gpr::X(Index::new(number).unwrap())
}

const NOP: u32 = 0xD503_201F;

#[test]
fn runs_stop_at_their_limits() {
    // nop; svc #3; mrs x5, cntvct_el0; ic ivau, x0; nop
    let mut bus = Flat::new(&[NOP, 0xD400_0061, 0xD53B_E045, 0xD50B_7520, NOP]);
    let mut cpu = Cpu::new(0);
    cpu.set(x(0), Size::X, 0x7F);
    let gate = Some(Gate { first: Addr64::new(0x14), last: Addr64::new(0x20) });
    assert_eq!(run(&mut cpu, &mut bus, gate, 1), Ran { exit: Exit::Budget, steps: 1 });
    assert_eq!(run(&mut cpu, &mut bus, gate, 9), Ran { exit: Exit::SupervisorCall(3), steps: 1 });
    assert_eq!(cpu.pc, 8);
    assert_eq!(run(&mut cpu, &mut bus, gate, 9), Ran { exit: Exit::Counter(x(5)), steps: 0 });
    assert_eq!(cpu.pc, 8);
    cpu.answer_counter(x(5), 77);
    assert_eq!((cpu.pc, cpu.get(x(5))), (12, 77));
    assert_eq!(run(&mut cpu, &mut bus, gate, 9), Ran { exit: Exit::InvalidateCode(Addr64::new(0x40)), steps: 1 });
    assert_eq!(run(&mut cpu, &mut bus, gate, 9), Ran { exit: Exit::Gate(Addr64::new(0x14)), steps: 1 });
}

/// 排他の書き込みは、同じ番地と大きさの印が残っているときだけ書く。モデルの排他の書き込みはいつも成功するので、
/// 印の扱いはここで確かめる。
#[test]
fn an_exclusive_store_needs_its_own_reservation() {
    // ldxr x1, [x0]; stxr w2, x3, [x0]; stxr w4, x3, [x0]
    let mut bus = Flat::new(&[0xC85F_7C01, 0xC802_7C03, 0xC804_7C03]);
    let mut cpu = Cpu::new(0);
    cpu.set(x(0), Size::X, 0x100);
    cpu.set(x(3), Size::X, 9);
    cpu.set(x(2), Size::X, u64::MAX);
    step(&mut cpu, &mut bus).unwrap();
    assert_eq!(cpu.reservation, Some(Reservation { addr: 0x100, span: Span::B8 }));
    step(&mut cpu, &mut bus).unwrap();
    assert_eq!((cpu.get(x(2)), bus.0[0x100]), (0, 9));
    bus.0[0x100] = 0;
    step(&mut cpu, &mut bus).unwrap();
    assert_eq!((cpu.get(x(4)), bus.0[0x100]), (1, 0), "印は一度の書き込みで消える");

    for other in [Reservation { addr: 0x108, span: Span::B8 }, Reservation { addr: 0x100, span: Span::B4 }] {
        cpu.pc = 4;
        cpu.reservation = Some(other);
        step(&mut cpu, &mut bus).unwrap();
        assert_eq!((cpu.get(x(2)), bus.0[0x100], cpu.reservation), (1, 0, None), "{other:?}");
    }
}

#[test]
fn a_clear_and_a_system_call_drop_the_reservation() {
    // clrex; svc #0
    let mut bus = Flat::new(&[0xD503_3F5F, 0xD400_0001]);
    let held = Some(Reservation { addr: 0x100, span: Span::B8 });
    let mut cpu = Cpu::new(0);
    cpu.reservation = held;
    step(&mut cpu, &mut bus).unwrap();
    assert_eq!(cpu.reservation, None);
    cpu.reservation = held;
    assert_eq!(step(&mut cpu, &mut bus), Err(Exit::SupervisorCall(0)));
    assert_eq!(cpu.reservation, None);
}

/// 結果が一つに決まらないと仕様が言う組は、未定義にする。
#[test]
fn unpredictable_overlaps_are_undefined() {
    let mut bus = Flat::new(&[]);
    for word in [
        0xF840_8421_u32, // ldr x1, [x1], #8
        0xF800_8C21,     // str x1, [x1, #8]!
        0xA940_0400 | 1, // ldp x1, x1, [x0]
        0xA8C1_0820,     // ldp x0, x2, [x1], #16 (x1 は重ならない)
        0xA8C1_0821,     // ldp x1, x2, [x1], #16
        0xC87F_0401,     // ldxp x1, x1, [x0]
        0xC801_7C01,     // stxr w1, x1, [x0]
        0xC801_7C22,     // stxr w1, x2, [x1]
        0x4821_7C02,     // casp x1, x2, x2, x3, [x0]
    ] {
        bus.store(Addr64::new(0), &word.to_le_bytes()).unwrap();
        let mut cpu = Cpu::new(0);
        cpu.set(x(1), Size::X, 0x100);
        let expected = if word == 0xA8C1_0820 { Ok(()) } else { Err(Exit::Trap(Trap::Undefined(word))) };
        assert_eq!(step(&mut cpu, &mut bus), expected, "{word:08x}");
    }
}

#[test]
fn a_misaligned_pc_stops_before_reading() {
    let mut cpu = Cpu::new(2);
    assert_eq!(step(&mut cpu, &mut Flat::new(&[])), Err(Exit::Trap(Trap::PcAlignment)));
}

/// 上の 8 ビットの札は、読み書き・書き戻し・飛ぶ先のどれでも、メモリの番地と PC に現れない。レジスタには残る。
#[test]
fn tags_reach_neither_memory_nor_the_pc() {
    // str x1, [x0], #8; ldr x2, [x3]; blr x4
    let mut bus = Flat::new(&[0xF800_8401, 0xF940_0062, 0xD63F_0080]);
    let mut cpu = Cpu::new(0);
    let tag = 0xA5 << 56;
    cpu.set(x(0), Size::X, tag | 0x100);
    cpu.set(x(1), Size::X, 77);
    cpu.set(x(3), Size::X, 0x3C << 56 | 0x100);
    cpu.set(x(4), Size::X, tag | 0x40);
    assert_eq!(run(&mut cpu, &mut bus, None, 3), Ran { exit: Exit::Budget, steps: 3 });
    assert_eq!((cpu.get(x(0)), cpu.get(x(2)), cpu.get(x(30)), cpu.pc), (tag | 0x108, 77, 12, 0x40));
}
