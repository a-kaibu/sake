//! 0x0F で始まる SSE・SSE2 の命令。演算の番号の表は sake-cpu のものを使い、ここではオペランドの作り方だけを決める。

use sake_isa::{Alignment, Fraction, QuietNan};
use sake_cpu::decode::Cursor;
use sake_cpu::decode::sse::{Mandatory, binary, ShiftGroup};
use sake_cpu::ieee::Size;

use crate::inst::sse::{Half, Lane, Sse, Way, Xmm};
use crate::inst::{Base, MemRef};
use crate::state::{Reg, Width, XmmReg};

use super::{DecodeError, ModRm, Prefixes, Rm, modrm};

impl ModRm {
    /// reg の欄の XMM レジスタ。
    const fn xmm(&self) -> XmmReg {
        XmmReg::from_bits(self.reg)
    }

    /// rm の欄の XMM レジスタかメモリ。
    pub(super) const fn xmm_operand(&self) -> Xmm {
        match self.rm {
            Rm::Reg(bits) => Xmm::Reg(XmmReg::from_bits(bits)),
            Rm::Mem(mem) => Xmm::Mem(mem),
        }
    }

    /// rm の欄の XMM レジスタ。
    const fn xmm_register(&self) -> Result<XmmReg, DecodeError> {
        match self.rm {
            Rm::Reg(bits) => Ok(XmmReg::from_bits(bits)),
            Rm::Mem(_) => Err(DecodeError::Invalid),
        }
    }
}

/// 0x0F に続く番号 `opcode` と欠かせない接頭辞 `prefix` の、MM レジスタに触れない SSE・SSE2 の命令。
///
/// # 契約
/// - 拒む: 読めなければ `TooLong` か `Short`、SSE3 以降・接頭辞の合わない形は `Unsupported`、レジスタとメモリの形が合わなければ `Invalid`
/// - 後: 番号と接頭辞の命令を最後まで読み進め、その作用を返す @test(sake-x64::iced any_bytes_agree_with_iced) @test(random_instructions_match_the_cpu)
/// - 失敗: 変えうる cur — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Sse, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn sse(cur: &mut Cursor<'_>, prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Sse, DecodeError> {
    let modrm = modrm(cur, prefixes)?;
    if let Some(op) = binary(cur, prefix, opcode)? {
        return Ok(Sse::Binary { op, dst: modrm.xmm(), src: modrm.xmm_operand() });
    }
    let (xmm, other) = (modrm.xmm(), modrm.xmm_operand());
    let whole = if prefixes.rex.w { Width::W64 } else { Width::W32 };
    let (size, lane) = match prefix {
        Mandatory::None | Mandatory::Rep => (Size::Single, Lane::D),
        Mandatory::Op | Mandatory::Repne => (Size::Double, Lane::Q),
    };
    let packed = matches!(prefix, Mandatory::None | Mandatory::Op);
    let load = |alignment| Sse::Move { alignment, way: Way::Load, xmm, other };
    let store = |alignment, other| Sse::Move { alignment, way: Way::Store, xmm, other };
    Ok(match (opcode, prefix) {
        (0x10, _) if packed => load(Alignment::Any),
        (0x10, _) => Sse::MoveScalar { size, way: Way::Load, xmm, other },
        (0x11, _) if packed => store(Alignment::Any, other),
        (0x11, _) => Sse::MoveScalar { size, way: Way::Store, xmm, other },
        // 接頭辞の無いレジスタの形は MOVHLPS・MOVLHPS。
        (0x12, Mandatory::None) => Sse::MoveHalf { half: Half::LoadLow, xmm, other },
        (0x16, Mandatory::None) => Sse::MoveHalf { half: Half::LoadHigh, xmm, other },
        (0x12, Mandatory::Op) => Sse::MoveHalf { half: Half::LoadLow, xmm, other: Xmm::Mem(modrm.memory()?) },
        (0x16, Mandatory::Op) => Sse::MoveHalf { half: Half::LoadHigh, xmm, other: Xmm::Mem(modrm.memory()?) },
        (0x13, _) if packed => Sse::MoveHalf { half: Half::StoreLow, xmm, other: Xmm::Mem(modrm.memory()?) },
        (0x17, _) if packed => Sse::MoveHalf { half: Half::StoreHigh, xmm, other: Xmm::Mem(modrm.memory()?) },
        (0x28, _) if packed => load(Alignment::Sixteen),
        (0x29, _) if packed => store(Alignment::Sixteen, other),
        (0x2B, _) if packed => store(Alignment::Sixteen, Xmm::Mem(modrm.memory()?)),
        // LDDQU はメモリだけ。
        (0xF0, Mandatory::Repne) => Sse::Move { alignment: Alignment::Any, way: Way::Load, xmm, other: Xmm::Mem(modrm.memory()?) },
        (0x2A, Mandatory::Rep | Mandatory::Repne) => Sse::ConvertFromInt { size, width: whole, dst: xmm, src: modrm.place(prefixes, whole) },
        (0x2C | 0x2D, Mandatory::Rep | Mandatory::Repne) => Sse::ConvertToInt { size, fraction: Fraction::rounded_if(opcode == 0x2D), width: whole, dst: modrm.full(), src: other },
        (0x2E | 0x2F, _) if packed => Sse::CompareFlags { size, quiet: QuietNan::raises_if(opcode == 0x2F), a: xmm, b: other },
        (0x50, _) if packed => Sse::MoveMask { lane, dst: modrm.full(), src: modrm.xmm_register()? },
        (0x6E, Mandatory::Op) => Sse::FromInt { width: whole, xmm, src: modrm.place(prefixes, whole) },
        (0x6F, Mandatory::Op) => load(Alignment::Sixteen),
        (0x6F, Mandatory::Rep) => load(Alignment::Any),
        (0x71..=0x73, Mandatory::Op) => {
            let dst = modrm.xmm_register()?;
            let count = cur.u8()?;
            if let (0x73, 3 | 7) = (opcode, modrm.field) {
                return Ok(Sse::ShiftBytes { left: modrm.field == 7, dst, count });
            }
            let (op, lane) = ShiftGroup { opcode, field: modrm.field }.shift().ok_or(DecodeError::Unsupported)?;
            Sse::Shift { op, lane, dst, count }
        }
        (0x7E, Mandatory::Op) => Sse::ToInt { width: whole, dst: modrm.place(prefixes, whole), xmm },
        (0x7E, Mandatory::Rep) => Sse::MoveQuad { way: Way::Load, xmm, other },
        (0x7F, Mandatory::Op) => store(Alignment::Sixteen, other),
        (0x7F, Mandatory::Rep) => store(Alignment::Any, other),
        (0xAE, Mandatory::None) => match (modrm.field, modrm.rm) {
            (0, Rm::Mem(mem)) => Sse::SaveAll { mem, wide: prefixes.rex.w },
            (1, Rm::Mem(mem)) => Sse::RestoreAll { mem, wide: prefixes.rex.w },
            (2, Rm::Mem(mem)) => Sse::LoadControl(mem),
            (3, Rm::Mem(mem)) => Sse::StoreControl(mem),
            (7, Rm::Mem(mem)) => Sse::Flush(mem),
            // 番号 5 から 7 のレジスタの形は順序の柵 (LFENCE・MFENCE・SFENCE)。
            (5..=7, Rm::Reg(_)) => Sse::Fence,
            _ => return Err(DecodeError::Unsupported),
        },
        (0xC4, Mandatory::Op) => {
            // レジスタの形は 32 ビットのレジスタの下の 16 ビット (AH などは読まない)。
            let src = modrm.place(prefixes, if matches!(modrm.rm, Rm::Reg(_)) { Width::W64 } else { Width::W16 });
            Sse::Insert { lane: Lane::W, dst: xmm, src, index: cur.u8()? }
        }
        (0xC5, Mandatory::Op) => Sse::ExtractWord { dst: modrm.full(), src: modrm.xmm_register()?, index: cur.u8()? },
        (0xD6, Mandatory::Op) => Sse::MoveQuad { way: Way::Store, xmm, other },
        (0xD7, Mandatory::Op) => Sse::MoveMask { lane: Lane::B, dst: modrm.full(), src: modrm.xmm_register()? },
        (0xE7, Mandatory::Op) => store(Alignment::Sixteen, Xmm::Mem(modrm.memory()?)),
        (0xF7, Mandatory::Op) => {
            let at = MemRef { seg: prefixes.seg, base: Base::Reg(Reg::Rdi), index: None, disp: 0, addr: prefixes.addr };
            Sse::MaskedStore { src: xmm, mask: modrm.xmm_register()?, at }
        }
        _ => return Err(DecodeError::Unsupported),
    })
}
