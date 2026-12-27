//! ModRM と SIB のバイトが指すレジスタか番地。

use crate::inst::{AddrSize, MemRef, Place, Seg};
use crate::state::{Reg, RegBits, RegRef, Width};
use super::{Cursor, DecodeError};

/// ModRM の r/m の側。
#[derive(Clone, Copy)]
pub enum Rm {
    /// レジスタの番号 (3 ビット)。
    Reg(RegBits),
    /// メモリ。
    Mem(MemRef),
}

impl Rm {
    /// レジスタの番号なら幅 `width` のレジスタのオペランド、メモリならそのメモリ。
    pub(super) const fn place(self, width: Width) -> Place {
        match self {
            Rm::Reg(bits) => Place::Reg(RegRef::from_bits(width, bits)),
            Rm::Mem(mem) => Place::Mem(mem),
        }
    }

    /// メモリのオペランドだけを許す命令のためのもの。レジスタなら命令は定義されていない。
    pub(super) const fn memory(self) -> Result<MemRef, DecodeError> {
        match self {
            Rm::Reg(_) => Err(DecodeError::Invalid),
            Rm::Mem(mem) => Ok(mem),
        }
    }
}

/// 基底がスタックのレジスタ (BP・SP) か。SP は 32 ビットの番地だけが基底にする。
///
/// # 契約
/// - 後: `base` が ESP か EBP なら `true` @test(sake-cpu::iced any_bytes_agree_with_iced)
pub(super) const fn on_the_stack(base: Option<Reg>) -> bool {
    matches!(base, Some(Reg::Esp | Reg::Ebp))
}

/// 16 ビットの番地の ModRM のメモリの形 (SIB は無い): r/m 0 から 7 は BX+SI・BX+DI・BP+SI・BP+DI・SI・DI・
/// BP・BX、mode 0 の r/m 6 は 16 ビットの変位だけ。mode 1 は 8 ビットの変位を符号拡張し、mode 2 は 16 ビット
/// の変位を足す。和は実行のときに 2^16 で回す。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], seg: Seg, mode: u8{v: v < 3}, rm: RegBits) -> Result<MemRef, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn modrm16(cur: &mut Cursor<'_>, seg: Seg, mode: u8, rm: RegBits) -> Result<MemRef, DecodeError> {
    let (base, index) = match rm {
        0 => (Some(Reg::Ebx), Some(Reg::Esi)),
        1 => (Some(Reg::Ebx), Some(Reg::Edi)),
        2 => (Some(Reg::Ebp), Some(Reg::Esi)),
        3 => (Some(Reg::Ebp), Some(Reg::Edi)),
        4 => (Some(Reg::Esi), None),
        5 => (Some(Reg::Edi), None),
        6 if mode == 0 => (None, None),
        6 => (Some(Reg::Ebp), None),
        _ => (Some(Reg::Ebx), None),
    };
    let disp = match mode {
        0 if base.is_none() => u32::from(cur.u16()?),
        0 => 0,
        1 => cur.i8()?,
        _ => u32::from(cur.u16()?),
    };
    cur.stack_based = on_the_stack(base);
    Ok(MemRef { seg, base, index: index.map(|reg| (reg, 0)), disp, addr: AddrSize::A16 })
}
