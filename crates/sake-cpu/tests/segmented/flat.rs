//! 平らなセグメントのあるコードと、平らな実行器の照合。

use proptest::prelude::*;
use sake_cpu::exec::{Bus, Exit, MemFault, Stepped};
use sake_cpu::inst::{AddrSize, Trap};
use sake_cpu::segmented::exec::{Stop, step};
use sake_cpu::segmented::{Exception, Mode, Rights, SegCpu, SegReg, Segment, Segments, World};
use sake_cpu::{Cpu, Flags, Reg, Width};

use crate::machine::Machine;

/// 平らなセグメント (基底 0、上限 4 GiB、32 ビット)。
fn flat_segment(selector: u16) -> Segment {
    Segment { selector, base: 0, limit: u32::MAX, size: AddrSize::A32, rights: Rights::Data { writable: true, down: false } }
}

/// どのセレクターも平らなセグメントを指す、利用者のコードの世界。
struct FlatWorld(Machine);

impl Bus for FlatWorld {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.0.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.0.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.0.store(addr, data)
    }
}

impl World for FlatWorld {
    fn mode(&self) -> Mode {
        Mode::User
    }

    fn select(&mut self, _: SegReg, selector: u16, _: Segment) -> Result<Segment, Exception> {
        Ok(flat_segment(selector))
    }

    fn input(&mut self, _: u16, _: Width) -> u32 {
        panic!("利用者のコードが口を読んだ")
    }

    fn output(&mut self, _: u16, _: Width, _: u32) {
        panic!("利用者のコードが口へ書いた")
    }
}

/// 平らな実行器で `cpu` を一命令進めた結果。セグメントのレジスタへの MOV は、基底 0 の記述子で終える。平らな実行器だけが扱わない命令は `None`。
fn flat_step(cpu: &mut Cpu, machine: &mut Machine) -> Option<Result<Stepped, Stop>> {
    match sake_cpu::exec::step(cpu, machine) {
        Ok(done) => Some(Ok(done)),
        Err(Exit::LoadSegment(load)) => Some(match cpu.load_segment(load, 0) {
            None => Ok(Stepped { undefined: 0 }),
            Some(trap) => Err(stop_of(Exit::Trap(trap))?),
        }),
        Err(exit) => stop_of(exit).map(Err),
    }
}

/// 平らな実行器の止まり方を、セグメントのある実行器の言葉で言う。平らな実行器だけが扱わない命令は `None`。
fn stop_of(exit: Exit) -> Option<Stop> {
    let exception = |why| Some(Stop::Exception(why));
    match exit {
        Exit::Budget | Exit::Gate(_) | Exit::LoadSegment(_) => panic!("一命令の実行は実行量と境界で止まらず、セグメントの読み込みは終えてある: {exit:?}"),
        Exit::Fault(fault) => Some(Stop::Memory(fault)),
        Exit::Unsupported(_) => None,
        Exit::TimeStamp => Some(Stop::TimeStamp),
        Exit::Trap(trap) => match trap {
            Trap::DivideError(why) => exception(Exception::Divide(why)),
            Trap::InvalidOpcode => exception(Exception::InvalidOpcode),
            Trap::Privileged | Trap::TooLong | Trap::Protection => exception(Exception::Protection(0)),
            Trap::FloatError(pending) => exception(Exception::Float(pending)),
            Trap::SimdError(unmasked) => exception(Exception::Simd(unmasked)),
            Trap::Breakpoint => Some(Stop::Interrupt(3)),
            Trap::Overflow => Some(Stop::Interrupt(4)),
            Trap::Interrupt(vector) => Some(Stop::Interrupt(vector)),
            Trap::SingleStep | Trap::Int1 => Some(Stop::SingleStep),
        },
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, ..ProptestConfig::default() })]

    /// 平らなセグメントでは、平らな実行器の扱う全ての命令が、平らな実行器と同じ状態・メモリ・止まり方になる。
    #[test]
    fn flat_segments_behave_like_the_flat_interpreter(
        code in prop::collection::vec(any::<u8>(), 15),
        registers in prop::array::uniform8(prop_oneof![4 => 0x2_0000u32..0x2_1000, 1 => 0x2_FFF0u32..0x3_0010, 1 => 0u32..40, 1 => any::<u32>()]),
        flags in any::<u32>(),
    ) {
        let mut machine = Machine::new(Mode::User, &code);
        for (at, byte) in machine.bytes[0x2_0000..].iter_mut().enumerate() {
            *byte = ((at * 0x9D) >> 3).to_le_bytes()[0];
        }
        let mut flat = Cpu::new(0x1_0000);
        for (reg, value) in Reg::ALL.into_iter().zip(registers) {
            flat.set_reg(reg, value);
        }
        flat.flags = flat.flags.with(sake_cpu::Masked { mask: Flags::CF | Flags::PF | Flags::AF | Flags::ZF | Flags::SF | Flags::DF | Flags::OF | Flags::TF, value: flags });
        let selected = |cpu: &Cpu| {
            let [es, cs, ss, ds, fs, gs] = SegReg::ALL.map(|reg| flat_segment(cpu.selectors.get(reg)));
            Segments { es, cs, ss, ds, fs, gs }
        };
        let mut segmented = SegCpu { cpu: flat, segments: selected(&flat), holds_interrupts: false };
        let mut flat_world = FlatWorld(Machine { bytes: machine.bytes.clone(), mode: Mode::User, ports: Vec::new() });

        let actual = step(&mut segmented, &mut flat_world);
        let Some(expected) = flat_step(&mut flat, &mut machine) else { return Ok(()) };
        prop_assert_eq!(segmented.segments, selected(&flat));
        // セレクターは、セグメントのある CPU では `segments` だけが持つ。
        segmented.cpu.selectors = flat.selectors;
        prop_assert_eq!(segmented.cpu, flat);
        // 続けて積む命令 (PUSHA・ENTER) は、途中で失敗すると積んだ分が残る (80386 の記録と同じ)。平らな実行器は
        // 先に全ての範囲を確かめるので、失敗の番地と残るメモリだけは比べない。
        // 4 GiB の端をまたぐ範囲は、メモリより先にセグメントの上限が拒む。
        match (actual, expected) {
            (Err(Stop::Memory(actual)), Err(Stop::Memory(expected))) => {
                prop_assert_eq!((actual.access, actual.cause), (expected.access, expected.cause));
            }
            (Err(Stop::Exception(Exception::Stack(0) | Exception::Protection(0))), Err(Stop::Memory(expected)))
                if expected.addr >= u32::MAX - 0x200 => {}
            _ => {
                prop_assert_eq!(actual, expected);
                prop_assert!(flat_world.0.bytes == machine.bytes, "メモリが違う");
            }
        }
    }
}
