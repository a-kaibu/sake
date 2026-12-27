//! 16 ビットの側から見たシステムとタスクの試験。

use core::num::NonZeroU32;

use proptest::prelude::*;
use sake_cpu::Cpu;
use sake_cpu::segmented::Segments;
use sake_win16::longs::ENTRY_SLOT;
use sake_win16::selector::{Block, Usage};

use super::*;
use crate::segment::loaded;

/// 入口のセグメントだけを配ったシステム。
pub(crate) fn system() -> System {
    let mut selectors = Selectors::default();
    let gate = selectors.place(Block::new(0x5000, NonZeroU32::new(0x1_0000).unwrap(), Usage::Code).unwrap()).unwrap();
    System {
        selectors,
        gate,
        entries: Vec::new(),
        tasks: BTreeMap::new(),
        handles: Handles::default(),
        vectors: BTreeMap::new(),
        instance: 0,
        global: Global::default(),
        resources: Loadable::default(),
        module: Module::default(),
    }
}

/// `system` のセグメントで走る、呼び合いの段が `levels` のタスク。
fn task(system: &System, levels: Vec<Level>) -> Task {
    let gate = system.gate.get();
    let empty = loaded(sake_cpu::segmented::SegReg::Ds, 0, None).unwrap();
    let cpu = SegCpu { cpu: Cpu::new(0), segments: Segments { ss: sake_cpu::segmented::Segment { base: 0x7_0000, ..empty }, ..Segments::all(empty) }, holds_interrupts: false };
    Task { cpu, levels, data: gate, psp: gate, heap: sake_win16::heap::Local::new(0..0x100), stack: (0x100, 0) }
}

fn flat() -> Level {
    Level::Flat { back: AfterFlat::Plain, keep: Vec::new(), scratch: Vec::new(), esp: 0 }
}

fn procedure(system: &System) -> Level {
    let cpu = Box::new(task(system, Vec::new()).cpu);
    Level::Procedure { answer: Settle::Unchanged, keep: Vec::new(), scratch: Vec::new(), frame: Caller { ret: 0, esp: 0 }, cpu, kind: ProcedureKind::Window }
}

proptest! {
    /// 一番内側が 16 ビットのときだけ、入口のセグメントを付けて 16 ビットの形で走る。
    #[test]
    fn only_a_sixteen_bit_level_runs_segmented(kinds in prop::collection::vec(0_u8..3, 0..5)) {
        let mut system = system();
        let thread = ThreadId::saved(1, core::num::NonZeroU32::MIN, kome::InstanceId::new(1));
        prop_assert!(system.segmented(thread).is_none());
        let levels = kinds.iter().map(|kind| match kind {
            0 => flat(),
            1 => procedure(&system),
            _ => Level::Leaving,
        }).collect();
        let task = task(&system, levels);
        system.tasks.insert(thread, task);
        let inner = system.segmented(thread);
        prop_assert_eq!(inner.is_some(), matches!(kinds.last(), None | Some(1)));
        if let Some((_, gate)) = inner {
            prop_assert_eq!(gate.selector, system.gate.get());
        }
    }

    /// 受け取った 32 ビットの手続きは、同じ番地なら同じ入口になり、入口から元の番地に戻る。他の入口は手続きでない。
    #[test]
    fn a_received_procedure_goes_back_to_itself(procedures in prop::collection::vec(1_u32..6, 0..12), names in 0_usize..4) {
        let mut system = system();
        system.entries = vec![Entry::Missing { module: String::from("X"), symbol: String::from("Y") }; names];
        let mut given = BTreeMap::new();
        for procedure in procedures {
            let far = system.receive(procedure).unwrap();
            prop_assert_eq!(*given.entry(procedure).or_insert(far), far);
            prop_assert_eq!(system.received(far), Some(procedure));
            prop_assert_eq!(system.received(far.wrapping_add(1)), None);
            prop_assert_eq!(system.received(far.wrapping_add(0x1_0000)), None);
        }
        prop_assert_eq!(system.entries.len(), given.len().saturating_add(names));
        for at in 0..names {
            prop_assert_eq!(system.received(FarPointer { selector: system.gate.get(), offset: entry_offset(at).unwrap() }.to_u32()), None);
        }
    }

    /// 入口は升の頭だけにあり、並びの順に引ける。
    #[test]
    fn entries_sit_at_every_slot(names in prop::collection::vec("[A-Z]{1,8}", 0..20), offset in 0_u32..100) {
        let mut system = system();
        system.entries = names.iter().map(|name| Entry::Missing { module: String::from("X"), symbol: name.clone() }).collect();
        let slot = u32::from(ENTRY_SLOT);
        for (at, entry) in (0_u32..).step_by(usize::from(ENTRY_SLOT)).zip(&system.entries) {
            prop_assert_eq!(system.entry(at), Some(entry));
        }
        let inside = offset.is_multiple_of(slot) && usize::try_from(offset.checked_div(slot).unwrap()).unwrap() < names.len();
        prop_assert_eq!(system.entry(offset).is_some(), inside);
    }

    /// far の番地はセグメントの中だけで基底に位置を足した番地になり、0 と番号はそのまま通る。
    #[test]
    fn far_addresses_stay_inside_their_segment(base in 0x1000_u32..0x7000_0000, size in 1_u32..=0x1_0000, offset: u16, number: u16) {
        let mut system = system();
        let selector = system.selectors.place(Block::new(base, NonZeroU32::new(size).unwrap(), Usage::Data).unwrap()).unwrap().get();
        let far = FarPointer { selector, offset }.to_u32();
        let expected = (u32::from(offset) < size).then(|| base.checked_add(u32::from(offset)).unwrap());
        prop_assert_eq!(system.linear(far).map(Va::get), expected);
        prop_assert_eq!(system.far(far), expected);
        prop_assert_eq!(system.resource_name(far), expected);
        prop_assert_eq!(system.resource_name(u32::from(number)), Some(u32::from(number)));
        prop_assert_eq!(system.far(0), Some(0));
        // 配っていないセレクター。
        let stray = FarPointer { selector: selector.checked_add(8).unwrap(), offset }.to_u32();
        prop_assert_eq!(system.linear(stray), None);
        prop_assert_eq!(system.far(stray), None);
    }

    /// 置いたレジスタの下の語だけが変わり、答えは DX:AX に分かれる。スタックの位置は SS の基底から数える。
    #[test]
    fn only_the_low_words_change(before: [u32; 8], values in prop::collection::vec((0_usize..8, any::<u16>()), 0..8), answer: u32, offset in 0_u32..0x1_0000) {
        const REGS: [Reg; 8] = [Reg::Eax, Reg::Ecx, Reg::Edx, Reg::Ebx, Reg::Esp, Reg::Ebp, Reg::Esi, Reg::Edi];
        let mut task = task(&system(), Vec::new());
        for (reg, value) in REGS.into_iter().zip(before) {
            task.cpu.cpu.set_reg(reg, value);
        }
        let chosen: Vec<_> = values.iter().map(|(at, value)| (REGS[*at], *value)).collect();
        task.set_registers(&chosen);
        for (at, value) in before.into_iter().enumerate() {
            let now = task.cpu.cpu.reg(REGS[at]);
            prop_assert_eq!(now >> 16, value >> 16);
            let last = values.iter().rev().find(|(to, _)| *to == at);
            prop_assert_eq!(low_word(now), last.map_or(low_word(value), |(_, word)| u32::from(*word)));
        }
        prop_assert_eq!(task.top(), low_word(task.cpu.cpu.reg(Reg::Esp)));
        prop_assert_eq!(task.stacked(offset).get(), 0x7_0000_u32.checked_add(offset).unwrap());
        task.answer(answer);
        prop_assert_eq!(FarPointer { selector: u16::try_from(low_word(task.cpu.cpu.reg(Reg::Edx))).unwrap(), offset: u16::try_from(low_word(task.cpu.cpu.reg(Reg::Eax))).unwrap() }.to_u32(), answer);
    }

    /// ハンドルの引数は下の語だけを番号として見る。
    #[test]
    fn a_handle_argument_is_its_low_word(wide in 0x1_0000_u32..0x7FFF_0000, high: u16) {
        let mut system = system();
        let number = system.handles.narrow(wide).unwrap();
        prop_assert_eq!(system.wide_handle(FarPointer { selector: high, offset: number }.to_u32()), wide);
        let mut seen = Seen { system: &mut system, image_base: 0x40_0000 };
        prop_assert_eq!(seen.narrow(wide), Some(number));
        prop_assert_eq!(seen.wide(number), wide);
        prop_assert_eq!(seen.instance(), (0, 0x40_0000));
        prop_assert_eq!(seen.name(5), Some(5));
    }

    /// 表の行は、保存しても同じ行に戻る。
    #[test]
    fn a_row_is_saved_by_its_names(ordinal in 1_u16..200) {
        if let Some(listed) = api::numbered(b"KERNEL", ordinal) {
            let row = Row::new(listed);
            let bytes = sake_save::write(&row);
            prop_assert_eq!(sake_save::read::<Row>(&bytes).unwrap(), row);
        }
    }
}
