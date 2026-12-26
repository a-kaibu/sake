//! 続けた実行と、実モードの割り込みの性質。

use proptest::prelude::*;
use sake_cpu::exec::Gate;
use sake_cpu::segmented::exec::{FarGate, Ran, Stop, deliver_real, fetch_decode, run, step};
use sake_cpu::segmented::{Mode, SegCpu, SegReg, Segment, Start};
use sake_cpu::{Flags, Masked, Reg};

use crate::machine::{CODE, Machine, STACK};

/// 実モードの、でたらめなレジスタの状態。
fn real() -> impl Strategy<Value = SegCpu> {
    (prop::array::uniform8(any::<u16>()), any::<u32>(), any::<u32>()).prop_map(|(values, flags, high)| {
        let mut cpu = SegCpu::real(Start { selector: CODE, ip: 0 });
        cpu.segments.ss = Segment::real(STACK);
        cpu.segments.ds = Segment::real(STACK);
        for (reg, value) in Reg::ALL.into_iter().zip(values) {
            cpu.cpu.set_reg(reg, u32::from(value));
        }
        // 上の半分は、16 ビットの命令が保つことを見るために混ぜる。
        cpu.cpu.set_reg(Reg::Edx, high);
        cpu.cpu.flags = cpu.cpu.flags.popped(flags & !Flags::TF);
        cpu
    })
}

/// 割り込みの先のセグメント。スタックのセグメント (どの SP でも) と重ならない所に置く。重なると、積んだ値が
/// 先の IRET を書き潰す。
const HANDLER: u16 = 0x3000;
const _: () = assert!(HANDLER >= STACK + 0x1000);

proptest! {
    #![proptest_config(ProptestConfig { cases: 1_000, ..ProptestConfig::default() })]

    /// 続けて動かすことは、一つずつ動かすことと同じ。境界は、その範囲の命令の前で止めるだけ。
    #[test]
    fn a_run_is_its_steps(code in prop::collection::vec(prop_oneof![any::<u8>(), 0..0x60u8], 32), cpu in real(), budget in 0..10u64, first in 0..20u32, len in 0..6u32, elsewhere in any::<bool>()) {
        let gate = FarGate { selector: if elsewhere { STACK } else { CODE }, offsets: Gate { first, last: first.saturating_add(len) } };
        let (mut whole, mut world) = (cpu, Machine::new(Mode::Real, &code));
        let ran = run(&mut whole, &mut world, Some(gate), budget);

        let (mut single, mut single_world) = (cpu, Machine::new(Mode::Real, &code));
        let mut steps = 0u64;
        let stop = loop {
            let inside = single.segments.cs.selector == gate.selector && (first..=first.saturating_add(len)).contains(&single.cpu.eip);
            if inside {
                break Stop::Gate(single.cpu.eip);
            }
            if steps == budget {
                break Stop::Budget;
            }
            let before = single;
            let read = fetch_decode(&single, &mut single_world);
            match (read, step(&mut single, &mut single_world)) {
                (Ok(_), Ok(_)) => steps = steps.saturating_add(1),
                (Ok(_), Err(stop)) => {
                    // 完了してから止まるのは、割り込みと HLT だけ (一命令ごとのトラップは初めの旗には無い)。
                    if matches!(stop, Stop::Interrupt(_) | Stop::Halt | Stop::SingleStep) {
                        steps = steps.saturating_add(1);
                    }
                    break stop;
                }
                (Err(refused), done) => {
                    prop_assert_eq!(done.err(), Some(refused));
                    prop_assert_eq!(single, before);
                    break refused;
                }
            }
        };
        prop_assert_eq!(ran, Ran { stop, steps });
        prop_assert_eq!(single, whole);
        prop_assert_eq!(single_world.ports, world.ports);
        prop_assert!(single_world.bytes == world.bytes, "メモリが違う");
    }

    /// 割り込みを届けて IRET で戻ると、元の状態に戻る。間は IF と TF が落ちて、表の指す番地にいる。
    #[test]
    fn an_interrupt_returns_where_it_came_from(cpu in real(), vector in any::<u8>(), ip in 0..0x1000u16, at in any::<u16>(), sp in 3..0x8000u16, traps in any::<bool>()) {
        let mut machine = Machine::new(Mode::Real, &[]);
        let entry = usize::from(vector) << 2;
        for (slot, byte) in machine.bytes.iter_mut().skip(entry).zip([ip.to_le_bytes(), HANDLER.to_le_bytes()].concat()) {
            *slot = byte;
        }
        // HANDLER:ip に IRET を置く。
        for slot in machine.bytes.iter_mut().skip(usize::from(HANDLER) << 4).take(0x1000) {
            *slot = 0xCF;
        }
        let mut before = cpu;
        before.cpu.eip = u32::from(at);
        before.cpu.set_reg(Reg::Esp, u32::from(sp) << 1);
        before.cpu.flags = before.cpu.flags.with(Masked { mask: Flags::TF, value: if traps { Flags::TF } else { 0 } });
        before.holds_interrupts = true;

        let mut cpu = before;
        prop_assert_eq!(deliver_real(&mut cpu, &mut machine, vector), Ok(()));
        prop_assert_eq!((cpu.segments.cs, cpu.cpu.eip), (Segment::real(HANDLER), u32::from(ip)));
        prop_assert!(!cpu.cpu.flags.any(Flags::IF) && !cpu.cpu.flags.any(Flags::TF));
        prop_assert!(!cpu.holds_interrupts);
        prop_assert_eq!(cpu.cpu.reg(Reg::Esp), u32::from(sp.saturating_sub(3)) << 1);
        prop_assert_eq!(*cpu.segments.get(SegReg::Ss), Segment::real(STACK));

        prop_assert!(step(&mut cpu, &mut machine).is_ok());
        before.holds_interrupts = false;
        prop_assert_eq!(cpu, before);
    }
}
