//! セグメントレジスタの契約: 読み込みは命令の前で止まって外で終え、空のセグメントを通した読み書きは #GP になる。
//! 記述子の答えと実機での #GP は、本物の Linux と比べる crates/sake-linux/tests/native.rs が確かめる。

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap・添字) を使う。
#[cfg(test)]
mod contract {
use sake_cpu::exec::{Bus, Exit, MemFault, step};
use sake_cpu::inst::{Seg, Trap};
use sake_cpu::segment::{CodeReach, CodeSegment, DescriptorTable, LinuxTable, Selectors, is_empty, loads_in_long_mode};
use sake_cpu::segmented::SegReg;
use sake_cpu::{Cpu, Flags, Reg};

const BASE: u32 = 0x1000;

/// [`BASE`] からの、どこも読み書きできる 4 KiB のメモリ。
struct Ram {
    bytes: Vec<u8>,
    stores: usize,
}

impl Ram {
    fn new(code: &[u8]) -> Ram {
        let mut bytes = vec![0; 0x1000];
        bytes[..code.len()].copy_from_slice(code);
        Ram { bytes, stores: 0 }
    }

    fn at(&mut self, addr: u32, len: usize) -> &mut [u8] {
        let start = usize::try_from(addr - BASE).unwrap();
        &mut self.bytes[start..start + len]
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        out.copy_from_slice(self.at(addr, out.len()));
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.load(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.at(addr, data.len()).copy_from_slice(data);
        self.stores += 1;
        Ok(())
    }
}

/// セグメントレジスタの番号とセレクタの読み書き、空の判定。
#[test]
fn segment_registers_follow_their_encoding() {
    let mut selectors = Selectors::LINUX;
    for (value, sreg) in (0x10u16..).zip(SegReg::ALL) {
        selectors.set(sreg, value);
    }
    assert_eq!(SegReg::ALL.map(|sreg| selectors.get(sreg)), [0x10, 0x11, 0x12, 0x13, 0x14, 0x15]);
    assert_eq!([0, 1, 3, 4, 0x2B].map(is_empty), [true, true, true, false, false]);
    let seen = |selectors: Selectors| (selectors.empty().any(), [Seg::Flat, Seg::Fs, Seg::Gs].map(|seg| selectors.empty().hit(seg)));
    assert_eq!(seen(Selectors::WINDOWS), (false, [false; 3]));
    assert_eq!(seen(Selectors::LINUX), (true, [false, true, true]));
    selectors.set(SegReg::Gs, 3);
    assert_eq!(seen(selectors), (true, [false, false, true]));
}

/// 読み込みの MOV は命令の前で止まり、外で記述子を決めてから終える。レジスタからもメモリからも 16 ビットを読む。
#[test]
fn a_segment_load_stops_before_the_instruction_and_is_finished_outside() {
    // mov gs, [0x1100] ; mov fs, eax ; mov ss, eax
    let mut ram = Ram::new(&[0x8E, 0x2D, 0x00, 0x11, 0, 0, 0x8E, 0xE0, 0x8E, 0xD0]);
    ram.store(0x1100, &[0x63, 0x00, 0xFF, 0xFF]).unwrap();
    let mut cpu = Cpu::new(BASE);
    cpu.set_reg(Reg::Eax, 0xABCD_006B);
    for (sreg, selector, len, base, trap) in [(SegReg::Gs, 0x63, 6, 0x1200, Some(Trap::SingleStep)), (SegReg::Fs, 0x6B, 2, 0x1300, None), (SegReg::Ss, 0x6B, 2, 0, None)] {
        // TF のトラップは、SS への MOV の直後だけ起きない。
        cpu.flags = Flags::from_bits(if sreg == SegReg::Fs { 0 } else { Flags::TF });
        let before = cpu;
        let Err(Exit::LoadSegment(load)) = step(&mut cpu, &mut ram) else { panic!("セグメントの読み込みで止まらない") };
        assert_eq!((load.register(), load.selector(), cpu), (sreg, selector, before));
        assert_eq!(cpu.load_segment(load, base), trap);
        assert_eq!((cpu.eip, cpu.selectors.get(sreg)), (before.eip + len, selector));
    }
    assert_eq!((cpu.gs_base, cpu.fs_base), (0x1200, 0x1300));
}

/// 空のセグメントを通すと、どの形の読み書きも #GP になり、何も変えない。メモリに触れない命令は続く。
#[test]
fn an_access_through_an_empty_segment_is_a_protection_fault() {
    let touching: [&[u8]; 14] = [
        &[0x65, 0xA1, 0, 0x11, 0, 0],             // mov eax, gs:[0x1100]
        &[0x65, 0xC6, 0x05, 0, 0x11, 0, 0, 1],    // mov byte gs:[0x1100], 1
        &[0x64, 0x01, 0x05, 0, 0x11, 0, 0],       // add fs:[0x1100], eax
        &[0x65, 0x8F, 0x05, 0, 0x11, 0, 0],       // pop gs:[0x1100]
        &[0x65, 0xFF, 0x25, 0, 0x11, 0, 0],       // jmp gs:[0x1100]
        &[0x65, 0xAC],                            // lodsb gs:[esi]
        &[0x65, 0xD7],                            // xlatb gs:[ebx]
        &[0x65, 0xD9, 0x05, 0, 0x11, 0, 0],       // fld dword gs:[0x1100]
        &[0x65, 0xD9, 0x1D, 0, 0x11, 0, 0],       // fstp dword gs:[0x1100]
        &[0x65, 0xD9, 0x35, 0, 0x11, 0, 0],       // fnstenv gs:[0x1100]
        &[0x65, 0x0F, 0x28, 0x05, 0, 0x11, 0, 0], // movaps xmm0, gs:[0x1100]
        &[0x65, 0x0F, 0x7F, 0x05, 0, 0x11, 0, 0], // movq gs:[0x1100], mm0
        &[0x65, 0x8E, 0x05, 0, 0x11, 0, 0],       // mov es, gs:[0x1100]
        &[0x65, 0x8C, 0x05, 0, 0x11, 0, 0],       // mov gs:[0x1100], es
    ];
    let start = |selectors| {
        let mut cpu = Cpu::new(BASE);
        cpu.selectors = selectors;
        for reg in [Reg::Esi, Reg::Ebx, Reg::Esp] {
            cpu.set_reg(reg, 0x1200);
        }
        cpu
    };
    for code in touching {
        let mut ram = Ram::new(code);
        let mut cpu = start(Selectors::LINUX);
        assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::Protection)), "{code:02X?}");
        assert_eq!((cpu, ram.stores), (start(Selectors::LINUX), 0), "{code:02X?}");
        let got = step(&mut start(Selectors::WINDOWS), &mut ram);
        assert!(!matches!(got, Err(Exit::Trap(_))), "空でなければ触れられる {code:02X?}: {got:?}");
    }
    // lea eax, gs:[0x1100] ; nop gs:[eax] ; stosb (書く側は ES) ; rep lodsb gs:[esi] (0 回)
    for code in [&[0x65, 0x8D, 0x05, 0, 0x11, 0, 0][..], &[0x65, 0x0F, 0x1F, 0x00], &[0x65, 0xAA], &[0xF3, 0x65, 0xAC]] {
        let mut cpu = start(Selectors::LINUX);
        cpu.set_reg(Reg::Edi, 0x1200);
        assert!(step(&mut cpu, &mut Ram::new(code)).is_ok(), "{code:02X?}");
    }
}

#[test]
fn returning_from_the_kernel_clears_empty_selectors() {
    for selector in 0..=u16::MAX {
        for sreg in SegReg::ALL {
            let mut before = Selectors::WINDOWS;
            before.set(sreg, selector);
            let mut wanted = before;
            // CS と SS は戻り先として読み直すので、空でも変わらない。
            if selector < 4 && !matches!(sreg, SegReg::Cs | SegReg::Ss) {
                wanted.set(sreg, 0);
            }
            assert_eq!(before.returned(), wanted, "{sreg:?} {selector:#x}");
        }
    }
}

/// 64 ビットの Linux で読み込めるセレクタ。値は実機で 0 から 0xFF までを一つずつ読み込んで確かめた。
#[test]
fn long_mode_selectors_follow_the_linux_table() {
    let data: Vec<u16> = (0..=u16::MAX).filter(|&selector| loads_in_long_mode(SegReg::Ds, selector)).collect();
    assert_eq!(data, [0, 1, 2, 3, 0x20, 0x21, 0x22, 0x23, 0x28, 0x29, 0x2A, 0x2B, 0x30, 0x31, 0x32, 0x33, 0x78, 0x79, 0x7A, 0x7B]);
    for selector in 0..=u16::MAX {
        for sreg in [SegReg::Es, SegReg::Fs, SegReg::Gs] {
            assert_eq!(loads_in_long_mode(sreg, selector), data.contains(&selector));
        }
        assert_eq!(loads_in_long_mode(SegReg::Ss, selector), selector == 0x2B);
        assert!(!loads_in_long_mode(SegReg::Cs, selector));
    }
}

proptest::proptest! {
    /// SS でも CS でもないレジスタは、読み込めるセレクタなら空か、表の 4・5・6・15 番を指す。
    #[test]
    fn loadable_selectors_are_empty_or_user_entries(selector in proptest::prelude::any::<u16>()) {
        let loaded = loads_in_long_mode(SegReg::Gs, selector);
        proptest::prop_assert_eq!(loaded, selector <= 3 || [4, 5, 6, 15].iter().any(|entry| selector & !3 == entry * 8));
    }
}

proptest::proptest! {
    /// 遠く移れるコードは利用者の 32 ビット (0x20) と 64 ビット (0x30) の記述子だけで、復帰と IRET は RPL 3 を求める。SS は
    /// 0x2B だけ。
    #[test]
    fn far_transfers_follow_the_linux_table(selector in proptest::prelude::any::<u16>()) {
        let kind = match selector & !3 {
            0x20 => CodeSegment::Compatibility,
            0x30 => CodeSegment::Long,
            _ => CodeSegment::Refused,
        };
        proptest::prop_assert_eq!(LinuxTable.code(CodeReach::Transfer, selector), kind);
        let returned = if selector & 3 == 3 { kind } else { CodeSegment::Refused };
        proptest::prop_assert_eq!(LinuxTable.code(CodeReach::Return, selector), returned);
        proptest::prop_assert_eq!(LinuxTable.stack(selector), selector == 0x2B);
    }
}
}
