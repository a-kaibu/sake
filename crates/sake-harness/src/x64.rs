//! 64 ビットの x86 の差分試験の、CPU ごとに違う所 ([`Guest`])。

use sake_cpu::Flags;
use sake_cpu::sse::Mxcsr;
use sake_isa::{Addr64, Bus};
use sake_x64::exec::{fetch_decode, step};
use sake_x64::inst::Op;
use sake_x64::inst::sse::{Binary, Sse};
use sake_x64::{Cpu, Reg, XmmReg};

use crate::wide::{CODE, DATA, Guest, floats, put, value, vector};
use crate::{Flat, Rng};

/// 全ての例外を隠し、最も近い値へ丸め、不正確の印の立った MXCSR。
pub const STEADY: u16 = 0x1FA0;

/// 無作為な一つの命令のバイト列: 接頭辞、REX、番号、続き。続きを同じバイトで埋めることが多い (変位と即値が小さい数か負の数になる)。
#[must_use]
pub fn encoding(rng: &mut Rng) -> [u8; 15] {
    let mut head = Vec::new();
    // SSE の命令は、接頭辞 (66・F3・F2) と 0F の続きの番号の組が揃わないと現れないので、四つに一つは番号から選ぶ。
    let vector = rng.below(4) == 0;
    if vector {
        head.extend(rng.pick(&[None, Some(0x66), Some(0x66), Some(0x66), Some(0xF3), Some(0xF3), Some(0xF2), Some(0xF2)]).flatten());
    } else if rng.below(4) == 0 {
        head.extend(rng.pick(&[0x66, 0x66, 0x67, 0x64, 0x65, 0xF0]));
    }
    if rng.below(4) != 0 {
        head.push(0x40 | (rng.byte() & 0x0F));
    }
    if vector && rng.below(8) == 0 {
        // PSHUFB・PALIGNR・AES・PCLMULQDQ と SSE4.1 の欄の整数の命令と PINSRB・PINSRD・PINSRQ (0x66 0x0F 0x38 か 0x3A): 他の無作為な番号の組では現れない。
        head.clear();
        head.push(0x66);
        if rng.chance() {
            head.push(0x40 | (rng.byte() & 0x0F));
        }
        let (map, number) = rng.pick(&[(0x38u8, 0x29u8), (0x38, 0x38), (0x38, 0x39), (0x38, 0x3A), (0x38, 0x3B), (0x38, 0x3C), (0x38, 0x3D), (0x38, 0x3E), (0x38, 0x3F), (0x38, 0x40), (0x3A, 0x20), (0x3A, 0x22), (0x38, 0x00), (0x3A, 0x0F), (0x38, 0xDB), (0x38, 0xDC), (0x38, 0xDD), (0x38, 0xDE), (0x38, 0xDF), (0x3A, 0x44), (0x3A, 0xDF)]).unwrap_or((0x38, 0x40));
        head.extend([0x0F, map, number]);
    } else if vector {
        let (first, last) = rng.pick(&[(0x10u8, 0x17u8), (0x28, 0x2F), (0x50, 0x5F), (0x50, 0x5F), (0x50, 0x5F), (0x50, 0x5F), (0x60, 0x7F), (0x60, 0x7F), (0xC2, 0xC6), (0xD0, 0xFF), (0xD0, 0xFF), (0xD0, 0xFF), (0xAE, 0xAE)]).unwrap_or((0x10, 0x17));
        let number = rng.below(u64::from(last.abs_diff(first)).strict_add(1));
        head.extend([0x0F, u8::try_from(number).map_or(first, |number| first.wrapping_add(number))]);
    } else if rng.below(3) == 0 {
        head.push(0x0F);
    }
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.byte());
    put(&mut bytes, 0, &head);
    if let Some(fill) = rng.pick(&[None, Some(0u8), Some(0), Some(0xFF)]).flatten() {
        for byte in bytes.iter_mut().skip(head.len().wrapping_add(3)) {
            *byte = fill;
        }
    }
    bytes
}

impl Guest for Cpu {
    /// HLT (利用者のコードには許されない命令)。
    const BLANK: u8 = 0xF4;
    const LONGEST: usize = 15;

    fn entry(rng: &mut Rng) -> Cpu {
        let mut cpu = Cpu::new(CODE);
        for reg in Reg::ALL {
            let value = value(rng);
            cpu.set_reg(reg, value);
        }
        cpu.set_reg(Reg::Rsp, DATA.wrapping_add(0x2000).wrapping_add(rng.below(64)));
        cpu.fs_base = rng.below(0x40);
        cpu.gs_base = if rng.chance() { 0 } else { rng.next() & 0xFFF8 };
        for reg in XmmReg::ALL {
            let value = if rng.chance() { vector(rng) } else { floats(rng) };
            cpu.set_xmm(reg, value);
        }
        // 計算は、不正確の印が立っていて他が既定のときだけ翻訳されるので、その形に寄せる。
        cpu.mxcsr = match rng.below(8) {
            0 => Mxcsr::INIT,
            1 => Mxcsr::from_bits(u16::from_le_bytes([rng.byte(), rng.byte()])),
            2 => Mxcsr::from_bits(STEADY | u16::from_le_bytes([rng.byte(), rng.byte()]) & 0x805F),
            _ => Mxcsr::from_bits(STEADY),
        };
        cpu.flags = Flags::from_bits((rng.word() & (Flags::STATUS | Flags::DF)) | Flags::IF);
        cpu
    }

    fn encoding(rng: &mut Rng, _before: &[u8]) -> Vec<u8> {
        encoding(rng).into()
    }

    fn length(ram: &mut Flat, pc: u64) -> Option<usize> {
        fetch_decode(ram, pc).ok().map(|inst| usize::from(inst.len))
    }

    fn step<B: Bus<Addr64>>(&mut self, bus: &mut B) -> bool {
        step(self, bus).is_ok()
    }

    fn declines(&self, ram: &mut Flat) -> bool {
        let Ok(inst) = fetch_decode(ram, self.rip) else { return false };
        matches!(
            inst.op,
            Op::Sse(Sse::Binary { op: Binary::Float(..) | Binary::Resize(_) | Binary::Convert(_), .. } | Sse::CompareFlags { .. } | Sse::ConvertFromInt { .. } | Sse::ConvertToInt { .. })
        )
    }

    fn pc(&self) -> u64 {
        self.rip
    }

    fn shown(&self) -> String {
        let regs: Vec<String> = Reg::ALL.map(|reg| format!("{reg:?}={:#x}", self.reg(reg))).into();
        let xmm: Vec<String> = XmmReg::ALL.map(|reg| format!("{:#x}", self.xmm(reg))).into();
        format!("{} rip={:#x} flags={:#x} mxcsr={:#x} xmm={}", regs.join(" "), self.rip, self.flags.bits(), self.mxcsr.bits(), xmm.join(" "))
    }
}
