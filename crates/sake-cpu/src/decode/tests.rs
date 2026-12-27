//! このモジュールの試験。

use super::*;

/// 番号の順のレジスタ (ModRM・SIB の 3 ビットの欄の値)。
const REGS: [Reg; 8] = [Reg::Eax, Reg::Ecx, Reg::Edx, Reg::Ebx, Reg::Esp, Reg::Ebp, Reg::Esi, Reg::Edi];

/// 32 ビットの番地の ModRM・SIB の欄は、ビットの位置 (ModRM は mod 7-6・reg 5-3・r/m 2-0、SIB は
/// scale 7-6・index 5-3・base 2-0) から読む。全ての ModRM と代表の SIB で、変位の読み方も確かめる。
#[test]
fn modrm_and_sib_fields_come_from_their_bit_positions() {
    let prefixes = Prefixes { narrow: false, size_prefix: false, lock: false, rep: Rep::None, seg: Seg::Flat, addr: AddrSize::A32 };
    for byte in 0..=u8::MAX {
        for sib in [0x00u8, 0x24, 0x4C, 0x65, 0x9D, 0xA5, 0xE3, 0xFF] {
            let bytes = [byte, sib, 0x88, 0x56, 0x34, 0x12, 0x9A, 0xBC];
            let mut cur = Cursor::new(&bytes);
            let (reg, rm) = modrm(&mut cur, &prefixes).unwrap();
            let (mode, field, low) = (byte >> 6, (byte >> 3) & 7, byte & 7);
            assert_eq!(reg, field, "{byte:#x}");
            match rm {
                Rm::Reg(number) => assert_eq!((mode, number), (3, low), "{byte:#x}"),
                Rm::Mem(mem) => {
                    let (base, index, at) = if low == 4 {
                        let (scale, index, base) = (sib >> 6, (sib >> 3) & 7, sib & 7);
                        let base = if base == 5 && mode == 0 { None } else { Some(REGS[usize::from(base)]) };
                        (base, (index != 4).then(|| (REGS[usize::from(index)], scale)), 2)
                    } else if low == 5 && mode == 0 {
                        (None, None, 1)
                    } else {
                        (Some(REGS[usize::from(low)]), None, 1)
                    };
                    let word = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                    let disp = match mode {
                        0 if base.is_none() => word,
                        0 => 0,
                        1 => i32::from(i8::from_le_bytes([bytes[at]])).cast_unsigned(),
                        _ => word,
                    };
                    assert_eq!((mem.base, mem.index, mem.disp, mem.addr), (base, index, disp, AddrSize::A32), "{byte:#x} {sib:#x}");
                }
            }
        }
    }
}

/// 8 ビットの即値は符号を拡張してから幅に切る。
#[test]
fn eight_bit_immediates_are_sign_extended_then_cut_to_the_width() {
    for (byte, want) in [(0x80u8, [0x80u32, 0xFF80, 0xFFFF_FF80]), (0x7F, [0x7F, 0x7F, 0x7F]), (0xFF, [0xFF, 0xFFFF, 0xFFFF_FFFF])] {
        let got = [Width::W8, Width::W16, Width::W32].map(|width| Cursor::new(&[byte]).imm8_as(width).unwrap());
        assert_eq!(got, want, "{byte:#x}");
    }
}
