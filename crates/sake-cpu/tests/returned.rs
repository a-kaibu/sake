//! float を返す関数の戻りが、値を ST(0) へ積む FLD m32 と同じ状態にすること。

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap・添字) を使う。
#[cfg(test)]
mod contract {
use sake_cpu::exec::{Access, Bus, Cause, MemFault, load_single, store_single, step};
use sake_cpu::f80::F80;
use sake_cpu::{Cpu, Flags, Reg};

/// 命令 FLD DWORD PTR [EAX] の番地。
const CODE: u32 = 0x1000;
/// 値の番地。
const VALUE: u32 = 0x2000;

/// 番地 [`CODE`] の 2 バイトの命令 `code` だけを読み出せる命令の取り出し。
fn instruction(code: [u8; 2], addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
    let from = usize::try_from(addr - CODE).unwrap();
    match code.get(from..from + out.len()) {
        Some(bytes) => {
            out.copy_from_slice(bytes);
            Ok(())
        }
        None => Err(MemFault { addr: CODE + 2, access: Access::Execute, cause: Cause::NotPresent }),
    }
}

/// 命令と値だけがあるメモリ。
struct Ram(u32);

impl Ram {
    const fn with(bits: u32) -> Ram {
        Ram(bits)
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        assert_eq!(addr, VALUE);
        out.copy_from_slice(&self.0.to_le_bytes());
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        instruction([0xD9, 0x00], addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        panic!("FLD は書かない: {addr:#x} へ {data:?}")
    }
}

/// float を返す関数の戻り ([`load_single`]) は、値の種類・スタックの空き・隠した例外と隠していない例外のどの組でも、
/// メモリからの FLD m32 と同じ x87 の状態にし、他のレジスタを変えない。
#[test]
fn a_returned_float_is_loaded_like_fld() {
    let values = [0u32, 0x8000_0000, 0x3F80_0000, 1, 0x7F80_0000, 0x7FC0_0001, 0xFFC1_2345, 0x7F81_2345, 0xFFA0_0001];
    for bits in values {
        for depth in 0..=8 {
            for control in [0x37Fu16, 0x37E, 0x37D, 0x340] {
                // FLD DWORD PTR [EAX]
                let mut ram = Ram::with(bits);
                let mut loaded = Cpu::new(CODE);
                for _ in 0..depth {
                    loaded.fpu.push(F80::ONE);
                }
                loaded.fpu.set_control(control);
                let mut returned = loaded;
                // 一命令ごとのトラップの印は、戻り値を積むことでは起きない。
                returned.flags = returned.flags.with(sake_cpu::Masked { mask: Flags::TF, value: if depth % 2 == 0 { Flags::TF } else { 0 } });
                loaded.set_reg(Reg::Eax, VALUE);
                step(&mut loaded, &mut ram).unwrap();
                let before = returned;
                load_single(&mut returned, bits).unwrap();
                let case = format!("{bits:08x} depth {depth} control {control:03x}");
                assert_eq!(returned.fpu.status(), loaded.fpu.status(), "{case}");
                assert_eq!(returned.fpu.tags(), loaded.fpu.tags(), "{case}");
                assert_eq!(returned.fpu.stack(), loaded.fpu.stack(), "{case}");
                assert_eq!((returned.regs, returned.eip), (before.regs, before.eip), "{case}");
                // 隠していない例外が待っていれば、どちらも次の FLD の前で止まる。
                let pending = returned.fpu.pending();
                let again = load_single(&mut returned, bits);
                loaded.eip = before.eip;
                assert_eq!(again, step(&mut loaded, &mut ram).map(|_| ()), "{case}");
                assert_eq!(again.is_err(), pending, "{case}");
            }
        }
    }
}

/// 命令 FSTP DWORD PTR [EAX] と、書かれる 4 バイトだけがあるメモリ。
struct Sink([u8; 4]);

impl Bus for Sink {
    fn load(&mut self, addr: u32, _out: &mut [u8]) -> Result<(), MemFault> {
        panic!("FSTP は読まない: {addr:#x}")
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        instruction([0xD9, 0x18], addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        assert_eq!(addr, VALUE);
        self.0.copy_from_slice(data);
        Ok(())
    }
}

/// float を返す手続きの戻りを受ける ([`store_single`]) のは、値の種類・スタックの深さ (空も)・丸めと例外の隠し方のどの組でも、
/// メモリへの FSTP m32 と同じ値と x87 の状態にし、他のレジスタを変えない。
#[test]
fn a_stored_float_is_popped_like_fstp() {
    let values = [0u32, 0x8000_0000, 0x3F80_0000, 1, 0x7F80_0000, 0x7FC0_0001, 0x7F81_2345, 0x3FE6_6666];
    let shapes = values.iter().flat_map(|&bits| (0..=8).map(move |depth| (bits, depth)));
    shapes.flat_map(|(bits, depth)| [0x37Fu16, 0x37E, 0x340, 0xF7F].map(|control| (bits, depth, control))).for_each(|(bits, depth, control)| {
                let mut stored = Cpu::new(CODE);
                for _ in 0..depth {
                    load_single(&mut stored, bits).unwrap_or(());
                }
                stored.fpu.set_control(control);
                stored.set_reg(Reg::Eax, VALUE);
                let mut popped = stored;
                let mut sink = Sink([0; 4]);
                let before = popped;
                let got = store_single(&mut popped);
                let expected = step(&mut stored, &mut sink).map(|_| u32::from_le_bytes(sink.0));
                let case = format!("{bits:08x} depth {depth} control {control:03x}");
                assert_eq!(got, expected, "{case}");
        // 隠していない例外で止まれば、どちらも x87 の値を書かず、状態は比べない。
        let same_x87 = got.is_err() || (popped.fpu.status(), popped.fpu.tags(), popped.fpu.stack()) == (stored.fpu.status(), stored.fpu.tags(), stored.fpu.stack());
        assert!(same_x87, "{case}");
        assert_eq!((popped.regs, popped.eip), (before.regs, before.eip), "{case}");
    });
}
}
