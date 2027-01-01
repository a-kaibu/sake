//! システムの命令は、OS が値を決めるので命令の前で止まり、OS の値で終える。

#[cfg(test)]
mod contract {
use proptest::prelude::{any, proptest};
use sake_cpu::Flags;
use sake_harness::Flat;
use sake_x64::exec::{Exit, SystemRequest, step};
use sake_x64::inst::{DescriptorQuery, SystemRegister, TableRegister, Trap};
use sake_x64::{Cpu, Reg, Stored};

const BASE: u64 = 0x7_0000_1000;

fn memory(code: &[u8]) -> Flat {
    let mut bytes = vec![0; 0x1000];
    bytes.get_mut(..code.len()).expect("命令は 1 頁より短い").copy_from_slice(code);
    Flat { base: BASE, read_only: BASE + 0x1000, bytes }
}

/// `code` を `rax` と `rcx` を置いて一つ動かし、止まった要求と命令の前の状態を返す。
fn stopped(code: &[u8], rax: u64, rcx: u64) -> (Cpu, SystemRequest) {
    let mut ram = memory(code);
    let mut cpu = Cpu::new(BASE);
    cpu.set_reg(Reg::Rax, rax);
    cpu.set_reg(Reg::Rcx, rcx);
    let before = cpu;
    let Err(Exit::System(request)) = step(&mut cpu, &mut ram) else { panic!("{code:02x?} は止まる") };
    assert_eq!(cpu, before, "{code:02x?}");
    (cpu, request)
}

#[test]
fn system_instructions_stop_before_the_instruction_and_are_finished_outside() {
    // sgdt [rax]; sidt [rax]; sldt [rax]
    for (code, what, len) in [
        (&[0x0F_u8, 0x01, 0x00][..], Stored::Table(TableRegister::Global), 10),
        (&[0x0F, 0x01, 0x08][..], Stored::Table(TableRegister::Interrupt), 10),
        (&[0x0F, 0x00, 0x00][..], Stored::Register(SystemRegister::LocalTable), 2),
    ] {
        let (mut cpu, request) = stopped(code, 0x1234, 0);
        let SystemRequest::Store(store) = request else { panic!("{code:02x?} は書く") };
        assert_eq!((store.what(), store.memory(), store.refused_by_linux()), (what, Some((0x1234, len)), false));
        cpu.finish_system_store(store, what.linux_value());
        assert_eq!((cpu.reg(Reg::Rax), cpu.rip), (0x1234, BASE + 3));
    }
    let (_, request) = stopped(&[0x0F, 0x01, 0x00], u64::MAX, 0);
    assert!(matches!(request, SystemRequest::Store(store) if store.refused_by_linux()));
    // str ax; str eax; str rax: 下の幅の分だけを書き、32 ビットでも上を残す。
    for (code, want) in [
        (&[0x66, 0x0F, 0x00, 0xC8][..], 0xAAAA_AAAA_AAAA_0040),
        (&[0x0F, 0x00, 0xC8], 0xAAAA_AAAA_0000_0040),
        (&[0x48, 0x0F, 0x00, 0xC8], 0x40),
    ] {
        let (mut cpu, request) = stopped(code, 0xAAAA_AAAA_AAAA_AAAA, 0);
        let SystemRequest::Store(store) = request else { panic!("{code:02x?} は書く") };
        assert_eq!(store.memory(), None);
        cpu.finish_system_store(store, store.what().linux_value());
        assert_eq!((cpu.reg(Reg::Rax), cpu.rip), (want, BASE + u64::try_from(code.len()).expect("命令の長さ")));
    }
    // lar eax, ecx; lar ax, cx; lsl eax, ecx
    for (code, query, answer, want) in [
        (&[0x0F, 0x02, 0xC1][..], DescriptorQuery::Access, Some(0x00CF_F300), 0x00CF_F300),
        (&[0x66, 0x0F, 0x02, 0xC1], DescriptorQuery::Access, Some(0x00CF_F300), 0xAAAA_AAAA_AAAA_F300),
        (&[0x0F, 0x03, 0xC1], DescriptorQuery::Limit, Some(0xFFFF_FFFF), 0xFFFF_FFFF),
        (&[0x0F, 0x02, 0xC1], DescriptorQuery::Access, None, 0xAAAA_AAAA_AAAA_AAAA),
    ] {
        let (mut cpu, request) = stopped(code, 0xAAAA_AAAA_AAAA_AAAA, 0x2B);
        let SystemRequest::Query(asked) = request else { panic!("{code:02x?} は調べる") };
        assert_eq!((asked.query(), asked.selector()), (query, 0x2B));
        assert_eq!(cpu.finish_descriptor_query(asked, answer), None);
        assert_eq!((cpu.reg(Reg::Rax), cpu.flags.any(Flags::ZF)), (want, answer.is_some()), "{code:02x?}");
    }
    // verw cx は何も書かず、TF が立っていれば命令の後のトラップが起きる。
    let mut ram = memory(&[0x0F, 0x00, 0xE9]);
    let mut cpu = Cpu::new(BASE);
    cpu.flags = Flags::from_bits(Flags::TF);
    let Err(Exit::System(SystemRequest::Query(asked))) = step(&mut cpu, &mut ram) else { panic!("verw cx") };
    assert_eq!(asked.query(), DescriptorQuery::Writable);
    assert_eq!(cpu.finish_descriptor_query(asked, Some(0)), Some(Trap::SingleStep));
    assert!(cpu.flags.any(Flags::ZF));
}

proptest! {
    /// Linux が見せる値と記述子の答え。表のレジスタは 10 バイトで限界が 0、許す記述子は利用者の 4 つだけで、
    /// 書けるのはデータの記述子だけ。
    #[test]
    fn linux_answers_system_instructions(selector in any::<u16>()) {
        for table in [TableRegister::Global, TableRegister::Interrupt] {
            let value = Stored::Table(table).linux_value();
            proptest::prop_assert_eq!(value & 0xFFFF, 0);
            proptest::prop_assert!(value >> 80 == 0 && value >> 72 == 0xFF);
        }
        proptest::prop_assert_eq!(Stored::Register(SystemRegister::Task).linux_value(), 0x40);
        let mut cpu = Cpu::new(BASE);
        let mut ram = memory(&[0x0F, 0x00, 0xE9]);
        cpu.set_reg(Reg::Rcx, u64::from(selector));
        let Err(Exit::System(SystemRequest::Query(writable))) = step(&mut cpu, &mut ram) else { panic!("verw cx") };
        let mut ram = memory(&[0x0F, 0x00, 0xE1]);
        let Err(Exit::System(SystemRequest::Query(readable))) = step(&mut cpu, &mut ram) else { panic!("verr cx") };
        let user = selector & 4 == 0 && matches!(selector >> 3, 4 | 5 | 6 | 15);
        proptest::prop_assert_eq!(readable.linux_answer().is_some(), user);
        proptest::prop_assert_eq!(writable.linux_answer().is_some(), user && selector >> 3 == 5);
    }
}

    #[test]
    fn far_pointer_loads_write_the_register_when_the_segment_is_loaded() {
        // lss rcx, [rax]; lfs ecx, [rax]; lgs cx, [rax]
        for (code, width, want) in [
            (&[0x48, 0x0F, 0xB2, 0x08][..], 8, 0x1122_3344_5566_7788),
            (&[0x0F, 0xB4, 0x08], 4, 0x5566_7788),
            (&[0x66, 0x0F, 0xB5, 0x08], 2, 0xAAAA_AAAA_AAAA_7788),
        ] {
            let mut ram = memory(code);
            let at = 0x800;
            ram.bytes[at..at + 8].copy_from_slice(&0x1122_3344_5566_7788_u64.to_le_bytes());
            ram.bytes[at + width..at + width + 2].copy_from_slice(&0x2B_u16.to_le_bytes());
            let mut cpu = Cpu::new(BASE);
            cpu.set_reg(Reg::Rax, BASE + 0x800);
            cpu.set_reg(Reg::Rcx, 0xAAAA_AAAA_AAAA_AAAA);
            cpu.flags = Flags::from_bits(Flags::TF);
            let before = cpu;
            let Err(Exit::LoadSegment(load)) = step(&mut cpu, &mut ram) else { panic!("{code:02x?} は止まる") };
            assert_eq!((cpu, load.selector()), (before, 0x2B));
            // LSS は SS への MOV と違い、直後の一命令ごとのトラップが起きる。
            assert_eq!(cpu.load_segment(load), Some(Trap::SingleStep));
            assert_eq!((cpu.reg(Reg::Rcx), cpu.selectors.get(load.register())), (want, 0x2B), "{code:02x?}");
        }
    }

    proptest! {
        /// OS の値で終えると、レジスタの形は下の幅の分だけが替わり、記述子を調べる命令は答えがあるときだけ ZF を立てて書く。
        /// 書く番地が -1 の命令だけは肩代わりされない。
        #[test]
        fn finishing_writes_only_what_the_instruction_names(rax in any::<u64>(), value in any::<u128>(), answer in any::<Option<u32>>()) {
            // str eax
            let mut ram = memory(&[0x0F, 0x00, 0xC8]);
            let mut cpu = Cpu::new(BASE);
            cpu.set_reg(Reg::Rax, rax);
            let Err(Exit::System(SystemRequest::Store(store))) = step(&mut cpu, &mut ram) else { panic!("str eax") };
            proptest::prop_assert!(!store.refused_by_linux());
            cpu.finish_system_store(store, value);
            proptest::prop_assert_eq!(u128::from(cpu.reg(Reg::Rax)), u128::from(rax >> 32) << 32 | value & 0xFFFF_FFFF);
            // sgdt [rax]
            let mut ram = memory(&[0x0F, 0x01, 0x00]);
            let mut cpu = Cpu::new(BASE);
            cpu.set_reg(Reg::Rax, rax);
            let Err(Exit::System(SystemRequest::Store(store))) = step(&mut cpu, &mut ram) else { panic!("sgdt [rax]") };
            proptest::prop_assert_eq!(store.refused_by_linux(), rax == u64::MAX);
            // lar eax, ecx
            let mut ram = memory(&[0x0F, 0x02, 0xC1]);
            let mut cpu = Cpu::new(BASE);
            cpu.set_reg(Reg::Rax, rax);
            let Err(Exit::System(SystemRequest::Query(asked))) = step(&mut cpu, &mut ram) else { panic!("lar eax, ecx") };
            proptest::prop_assert_eq!(cpu.finish_descriptor_query(asked, answer), None);
            proptest::prop_assert_eq!(cpu.flags.any(Flags::ZF), answer.is_some());
            proptest::prop_assert_eq!(cpu.reg(Reg::Rax), answer.map_or(rax, u64::from));
        }
    }

    /// Linux の解読器が受け付けない接頭辞の並びの SGDT などは、肩代わりされずに #GP になる (実機の Linux で測った形)。
    #[test]
    fn system_stores_linux_cannot_decode_stay_general_protection_faults() {
        let str_eax = [0x0F, 0x00, 0xC8];
        let sgdt = [0x0F, 0x01, 0x00];
        for (prefixes, instruction, taken) in [
            (&[0x26, 0x26][..], sgdt, true),
            (&[0x2E, 0x48], sgdt, true),
            (&[0x26, 0x36], sgdt, false),
            (&[0x26, 0x36], str_eax, true),
            (&[0x48, 0x26], str_eax, false),
            (&[0x48, 0x48], str_eax, false),
            (&[0x66, 0x66, 0x66, 0x66, 0x48], str_eax, true),
            (&[0x66, 0xF2, 0xF3, 0x26], str_eax, true),
            (&[0x66, 0xF2, 0xF3, 0x26, 0x67], str_eax, false),
            (&[0x66, 0xF2, 0x3E], sgdt, false),
            (&[0x66, 0x3E, 0xF2], sgdt, true),
            (&[0x66, 0xF2, 0x3E], str_eax, true),
            (&[0x66, 0xF2, 0xF3, 0x3E], sgdt, true),
        ] {
            let code = [prefixes, &instruction].concat();
            let mut ram = memory(&code);
            let stop = step(&mut Cpu::new(BASE), &mut ram);
            if taken {
                assert!(matches!(stop, Err(Exit::System(_))), "{code:02x?} {stop:?}");
            } else {
                assert_eq!(stop, Err(Exit::Trap(Trap::Privileged)), "{code:02x?}");
            }
        }
    }
}
