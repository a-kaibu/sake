use super::*;
use crate::state::{Index, Reservation, Span, Vreg};
use proptest::prelude::*;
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

/// `left` 回のデータアクセスの後は、全ての読み書きが失敗するメモリ。
struct Cut {
    memory: Flat,
    left: u32,
}

impl Cut {
    fn spend(&mut self, addr: Addr64, access: Access) -> Result<(), MemFault<Addr64>> {
        self.left = self.left.checked_sub(1).ok_or(MemFault { addr, access, cause: Cause::NotPresent })?;
        Ok(())
    }
}

impl Bus<Addr64> for Cut {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.spend(addr, Access::Read)?;
        self.memory.load(addr, out)
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.memory.fetch(addr, out)
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        self.spend(addr, Access::Write)?;
        self.memory.store(addr, data)
    }
}

/// メモリに触れる命令の語 (op0 が x1x0) と、システムの命令の語。
fn touching_words() -> impl Strategy<Value = u32> {
    prop_oneof![
        8 => any::<u32>().prop_map(|word| word & !(1 << 25) | 1 << 27),
        1 => any::<u32>().prop_map(|word| 0xD500_0000 | word & 0x000F_FFFF),
    ]
}

/// レジスタの値。多くは、メモリの中の 16 の倍数の番地か、小さい添字。
fn register_values() -> impl Strategy<Value = u64> {
    prop_oneof![
        6 => (16_u64..240).prop_map(|line| line.strict_mul(16)),
        2 => 0_u64..32,
        1 => 0_u64..4200,
        1 => any::<u64>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 命令がメモリの失敗か例外で止まったら、途中の何番目のアクセスが失敗しても、CPU もメモリも命令の前のままである。
    #[test]
    fn a_stopped_instruction_changes_nothing(
        word in touching_words(),
        registers in proptest::collection::vec(register_values(), 31),
        vectors in proptest::collection::vec(any::<u128>(), 32),
        sp in 16_u64..240,
        reserved in proptest::option::of((16_u64..240, 0_usize..5)),
        left in 0_u32..3,
    ) {
        let mut memory = Flat::new(&[word]);
        for (at, byte) in memory.0.iter_mut().enumerate().skip(4) {
            *byte = at.to_le_bytes()[0];
        }
        let mut cpu = Cpu::new(0);
        for (number, value) in (0..31).zip(&registers) {
            cpu.set(x(number), Size::X, *value);
        }
        for (number, value) in (0..32).zip(&vectors) {
            cpu.set_vector(Vreg::new(number), *value);
        }
        cpu.sp = sp.strict_mul(16);
        cpu.reservation = reserved.map(|(line, span)| Reservation { addr: line.strict_mul(16), span: [Span::B1, Span::B2, Span::B4, Span::B8, Span::B16][span] });
        let (before, bytes) = (cpu, memory.0.clone());
        let mut bus = Cut { memory, left };
        if let Err(Exit::Fault(_) | Exit::Trap(_) | Exit::Counter(_)) = step(&mut cpu, &mut bus) {
            prop_assert_eq!(cpu, before);
            prop_assert!(bus.memory.0 == bytes, "メモリが変わった");
        }
    }

    /// 一歩は、読んで解読した命令を実行したのと同じ。読めるのは 4 の倍数の番地の、命令になる語だけ。
    #[test]
    fn a_step_is_one_decoded_instruction(word in prop_oneof![touching_words(), any::<u32>()], pc in prop_oneof![4 => Just(0u64), 1 => 0u64..12, 1 => Just(4096u64)], registers in proptest::collection::vec(register_values(), 31)) {
        let mut cpu = Cpu::new(pc);
        for (number, value) in (0..31).zip(&registers) {
            cpu.set(x(number), Size::X, *value);
        }
        let (mut whole, mut apart) = (cpu, cpu);
        let (mut one, mut two) = (Flat::new(&[word, word]), Flat::new(&[word, word]));
        let fetched = fetch_decode(&mut two, pc);
        match fetched {
            Ok(inst) => {
                prop_assert!(pc.is_multiple_of(4) && pc < 4096);
                let stepped = step_inst(&mut apart, &mut two, inst);
                if stepped.is_ok() && !matches!(inst, Inst::Branch(_)) {
                    prop_assert_eq!(apart.pc, pc.saturating_add(4));
                }
                prop_assert_eq!(step(&mut whole, &mut one), stepped);
            }
            Err(exit) => {
                let wanted = match exit {
                    Exit::Trap(Trap::PcAlignment) => !pc.is_multiple_of(4),
                    Exit::Trap(Trap::Undefined(seen)) => pc.is_multiple_of(4) && decode(seen).is_none(),
                    Exit::Fault(fault) => pc == 4096 && fault == MemFault { addr: Addr64::new(pc), access: Access::Execute, cause: Cause::NotPresent },
                    Exit::Trap(_) | Exit::Budget | Exit::Gate(_) | Exit::SupervisorCall(_) | Exit::Counter(_) | Exit::InvalidateCode(_) => false,
                };
                prop_assert!(wanted, "{:?}", exit);
                prop_assert_eq!(step(&mut whole, &mut one), Err(exit));
            }
        }
        prop_assert_eq!(whole, apart);
        prop_assert!(one.0 == two.0, "メモリが違う");
    }

    /// 時計の答えは、行き先だけを変えて次の命令へ進む (行き先が XZR なら何も変えない)。
    #[test]
    fn an_answered_counter_writes_only_its_register(number in 0u8..31, zero: bool, count: u64, pc: u64) {
        let rt = if zero { Gpr::Zero } else { x(number) };
        let mut cpu = Cpu::new(pc);
        let mut wanted = cpu;
        cpu.answer_counter(rt, count);
        prop_assert_eq!(cpu.pc, pc.wrapping_add(4));
        prop_assert_eq!(cpu.get(rt), if zero { 0 } else { count });
        wanted.pc = cpu.pc;
        if !zero {
            wanted.set(rt, Size::X, count);
        }
        prop_assert_eq!(cpu, wanted);
    }
}

#[test]
fn only_plain_ordered_stores_fault_as_writes() {
    // ldar x0, [x1]; ldxr x0, [x1]; swp x0, x2, [x1]; cas x0, x2, [x1]; stlr x0, [x1]; stxr w2, x0, [x1]
    let words = [(0xC8DF_FC20_u32, Access::Read), (0xC85F_7C20, Access::Read), (0xF820_8022, Access::Read), (0xC8A0_7C22, Access::Read), (0xC89F_FC20, Access::Write), (0xC802_7C20, Access::Write)];
    for (word, access) in words {
        let mut bus = Flat::new(&[word]);
        let mut cpu = Cpu::new(0);
        cpu.set(x(1), Size::X, 0x104);
        assert_eq!(run(&mut cpu, &mut bus, None, 1).exit, Exit::Trap(Trap::DataAlignment(Addr64::new(0x104), access)), "{word:08x}");
    }
}
