//! Arm64 の差分試験の、CPU ごとに違う所 ([`Guest`])。

use sake_arm64::exec::{fetch_decode, step};
use sake_arm64::fp::{Control, Status};
use sake_arm64::inst::{Float, FloatUnary, Inst};
use sake_arm64::{Cpu, Gpr, Index, Nzcv, Reservation, Size, Span, Vreg};
use sake_isa::{Addr64, Bus};

use crate::wide::{CODE, DATA, Guest, floats, value, vector};
use crate::{Flat, Rng};

/// 命令の群の (決まったビット, その値)。残りのビットは無作為に選ぶ。
const GROUPS: [(u32, u32); 80] = [
    // PC からの番地、即値の足し算・論理・MOV・ビット欄・EXTR。
    (0x1F00_0000, 0x1000_0000),
    (0x1F80_0000, 0x1100_0000),
    (0x1F80_0000, 0x1200_0000),
    (0x1F80_0000, 0x1280_0000),
    (0x1F80_0000, 0x1300_0000),
    (0x7FA0_0000, 0x1380_0000),
    // レジスタの論理・足し算・桁上がり・条件つき比較・選択・一つか二つの元・積和。
    (0x1F00_0000, 0x0A00_0000),
    (0x1F20_0000, 0x0B00_0000),
    (0x1FE0_0000, 0x0B20_0000),
    (0x1FE0_FC00, 0x1A00_0000),
    (0x3FE0_0410, 0x3A40_0000),
    (0x3FE0_0800, 0x1A80_0000),
    (0x7FFF_E000, 0x5AC0_0000),
    (0x7FE0_C000, 0x1AC0_0000),
    (0x7F00_0000, 0x1B00_0000),
    (0xFF60_0000, 0x9B20_0000),
    (0xFF60_FC00, 0x9B40_7C00),
    // CRC32。
    (0x7FE0_E000, 0x1AC0_4000),
    // 分岐。
    (0x7C00_0000, 0x1400_0000),
    (0xFF00_0010, 0x5400_0000),
    (0x7E00_0000, 0x3400_0000),
    (0x7E00_0000, 0x3600_0000),
    (0xFF9F_FC1F, 0xD61F_0000),
    // システム: ヒント、壁、CLREX、NZCV・TPIDR_EL0・FPCR・FPSR の読み書き、固定の値を読むレジスタ、DC CVAC、DC ZVA。
    (0xFFFF_F0FF, 0xD503_201F),
    (0xFFFF_F09F, 0xD503_309F),
    (0xFFFF_F0FF, 0xD503_305F),
    (0xFFDF_FFE0, 0xD51B_4200),
    (0xFFDF_FFC0, 0xD51B_D040),
    (0xFFDF_FFC0, 0xD51B_4400),
    (0xFFFF_FFC0, 0xD53B_0020),
    (0xFFFF_FFE0, 0xD50B_7A20),
    (0xFFFF_FFE0, 0xD50B_7420),
    // メモリ: リテラル、即値、レジスタ、番号の無い変位、組。
    (0x3F00_0000, 0x1800_0000),
    (0x3F00_0000, 0x3900_0000),
    (0x3F20_0000, 0x3800_0000),
    (0x3F20_0C00, 0x3820_0800),
    (0x3E00_0000, 0x2800_0000),
    // LDXR・STXR・LDXP・STXP・LDAR・STLR、比べて交換、不可分な演算。
    (0x3FFF_7C00, 0x085F_7C00),
    (0x3FE0_7C00, 0x0800_7C00),
    (0xBFFF_0000, 0x887F_0000),
    (0xBFE0_0000, 0x8820_0000),
    (0x3FFF_FC00, 0x08DF_FC00),
    (0x3FFF_FC00, 0x089F_FC00),
    (0x3FA0_7C00, 0x08A0_7C00),
    (0xBFA0_7C00, 0x0820_7C00),
    (0x3F20_0C00, 0x3820_0000),
    // SIMD: 同じ形の三つ、長い三つ、二つ、横断、複製と挿入、ZIP など、EXT、TBL、即値、即値のシフト、要素を選ぶ形。
    (0x9F20_0400, 0x0E20_0400),
    (0x9F20_0C00, 0x0E20_0000),
    (0x9F3E_0C00, 0x0E20_0800),
    (0x9F3E_0C00, 0x0E30_0800),
    (0x9FE0_8400, 0x0E00_0400),
    (0xBF20_8C00, 0x0E00_0800),
    (0xBFE0_8400, 0x2E00_0000),
    (0xBFE0_8C00, 0x0E00_0000),
    (0x9FF8_0C00, 0x0F00_0400),
    (0x9F80_0400, 0x0F00_0400),
    (0x9F00_0400, 0x0F00_0000),
    // SIMD の一つの要素だけの形。
    (0xDF20_0400, 0x5E20_0400),
    (0xDF20_0C00, 0x5E20_0000),
    (0xDF3E_0C00, 0x5E20_0800),
    (0xDF3E_0C00, 0x5E30_0800),
    (0xDFE0_8400, 0x5E00_0400),
    (0xDF80_0400, 0x5F00_0400),
    // 浮動小数点の一つの元と選択、V と X の間の移動。
    (0xFF20_7C00, 0x1E20_4000),
    (0xFF20_0C00, 0x1E20_0C00),
    (0x7F36_FC00, 0x1E26_0000),
    // 浮動小数点: 固定小数点と整数の変換、比較、条件つき比較、二つの元、積和。
    (0x7F20_0000, 0x1E00_0000),
    (0x7F20_FC00, 0x1E20_0000),
    (0xFF20_FC07, 0x1E20_2000),
    (0xFF20_0C00, 0x1E20_0400),
    (0xFF20_0C00, 0x1E20_0800),
    (0xFF00_0000, 0x1F00_0000),
    (0xDF00_0400, 0x5F00_0000),
    // V レジスタの読み書き: リテラル、即値、番号の無い変位、組、要素の並び (書き戻しの有り無し)、一つの要素。
    (0x3F00_0000, 0x3D00_0000),
    (0x3F20_0000, 0x3C00_0000),
    (0x3F20_0C00, 0x3C20_0800),
    (0x3E00_0000, 0x2C00_0000),
    (0xBFBF_0000, 0x0C00_0000),
    (0xBFA0_0000, 0x0C80_0000),
    (0xBF00_0000, 0x0D00_0000),
];

/// FPSR の不正確の印 (IXC)。
pub const INEXACT: u64 = 0x10;

/// `word` の、`low` からの 5 ビット。
const fn field(word: u32, low: u32) -> u32 {
    word.wrapping_shr(low) & 0x1F
}

/// 前の排他の読み出し `before` と同じ番地と大きさの、排他の書き込みか、読んだ値と比べる交換。
fn answering(rng: &mut Rng, before: u32) -> Option<u32> {
    // LDXR・LDAXR (一つか組)。
    if before & 0x3FC0_0000 != 0x0840_0000 {
        return None;
    }
    let (rt, rn, pair) = (field(before, 0), field(before, 5), before & 0x0020_0000 != 0);
    let result = (rng.word() & 0x1F).wrapping_shl(16);
    Some(match (rng.below(3), pair) {
        (0, _) | (1, true) => (before & 0xFFA0_FFFF) | result,
        (_, false) => (before & 0xC000_0000) | 0x08A0_7C00 | rt.wrapping_shl(16) | rn.wrapping_shl(5) | (rng.word() & 0x1F),
        (_, true) => (before & 0x4000_0000) | 0x0820_7C00 | (rt & 0x1E).wrapping_shl(16) | rn.wrapping_shl(5) | (rng.word() & 0x1E),
    })
}

/// 無作為な一つの命令の語。前の語 `before` が排他の読み出しなら、続く書き込みを選ぶことが多い。
pub fn word(rng: &mut Rng, before: Option<u32>) -> u32 {
    if let Some(before) = before
        && rng.chance()
        && let Some(word) = answering(rng, before)
    {
        return word;
    }
    let (fixed, bits) = rng.pick(&GROUPS).unwrap_or((0, 0));
    let word = (rng.word() & !fixed) | bits;
    if word & 0x3FE0_0000 == 0x0860_0000 && rng.chance() {
        // LDXP の二つの読み先を、CASP が読める並びにする。
        let rt = field(word, 0) & 0x1E;
        return (word & 0xFFFF_83E0) | rt | (rt | 1).wrapping_shl(10);
    }
    word
}

impl Guest for Cpu {
    /// UDF #0。
    const BLANK: u8 = 0;
    const LONGEST: usize = 4;

    fn entry(rng: &mut Rng) -> Cpu {
        let mut cpu = Cpu::new(CODE);
        for index in (0..=30).filter_map(Index::new) {
            let value = value(rng);
            // 番地を揃えなければならない命令が多いので、多くを 16 の倍数にする。
            cpu.set(Gpr::X(index), Size::X, if value >= CODE && rng.below(4) != 0 { value & !15 } else { value });
        }
        cpu.sp = DATA.wrapping_add(0x2000).wrapping_add(rng.below(4).wrapping_mul(16)).wrapping_add(if rng.below(8) == 0 { rng.below(16) } else { 0 });
        cpu.nzcv = Nzcv::from_bits(rng.word());
        cpu.tpidr = rng.next();
        cpu.tpidrro = rng.next();
        for reg in (0..32).map(Vreg::new) {
            let value = if rng.chance() { vector(rng) } else { floats(rng) };
            cpu.set_vector(reg, value);
        }
        // 計算は、不正確の印が立っていて FPCR が既定のときだけ翻訳されるので、その形に寄せる。
        cpu.status = Status::from_register(if rng.below(8) == 0 { rng.next() } else { rng.next() | INEXACT });
        cpu.control = Control::from_register(if rng.below(8) == 0 { rng.next() } else { 0 });
        if rng.chance() {
            let span = rng.pick(&[Span::B1, Span::B2, Span::B4, Span::B8, Span::B16]).unwrap_or(Span::B8);
            let addr = Index::new(rng.byte() & 15).map_or(0, |index| cpu.get(Gpr::X(index)));
            cpu.reservation = Some(Reservation { addr, span });
        }
        cpu
    }

    fn encoding(rng: &mut Rng, before: &[u8]) -> Vec<u8> {
        let before = before.last_chunk().map(|bytes| u32::from_le_bytes(*bytes));
        word(rng, before).to_le_bytes().into()
    }

    fn length(ram: &mut Flat, pc: u64) -> Option<usize> {
        fetch_decode(ram, pc).ok().map(|_| 4)
    }

    fn step<B: Bus<Addr64>>(&mut self, bus: &mut B) -> bool {
        step(self, bus).is_ok()
    }

    fn declines(&self, ram: &mut Flat) -> bool {
        match fetch_decode(ram, self.pc) {
            Ok(Inst::Float(float)) => !matches!(float, Float::Select { .. } | Float::Unary { op: FloatUnary::Move | FloatUnary::Abs | FloatUnary::Neg, .. }),
            Ok(_) | Err(_) => false,
        }
    }

    fn pc(&self) -> u64 {
        self.pc
    }

    fn shown(&self) -> String {
        let regs: Vec<String> = (0..=30).filter_map(Index::new).map(|index| format!("x{}={:#x}", index.get(), self.get(Gpr::X(index)))).collect();
        let vectors: Vec<String> = (0..32).map(Vreg::new).map(|reg| format!("v{}={:#x}", reg.get(), self.vector(reg))).collect();
        format!(
            "{} sp={:#x} pc={:#x} nzcv={:#x} tpidr={:#x} {:x?} fpsr={:#x} fpcr={:#x} {}",
            regs.join(" "),
            self.sp,
            self.pc,
            self.nzcv.register(),
            self.tpidr,
            self.reservation,
            self.status.register(),
            self.control.register(),
            vectors.join(" ")
        )
    }
}
