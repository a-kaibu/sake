//! SSE3 の、二つの 128 ビットの値から一つを作る命令の番号。

use sake_isa::Alignment;
use crate::ieee::Size;
use crate::inst::sse::{Sse, Sse3, Way, Xmm};

use super::{Cursor, DecodeError, Mandatory, Prefixes, modrm};

/// 0x0F の後の番号 `opcode` と接頭辞 `prefix` が SSE3 の演算なら、その演算。
pub(super) const fn sse3(prefix: Mandatory, opcode: u8) -> Option<Sse3> {
    let size = match prefix {
        Mandatory::Op => Size::Double,
        Mandatory::Repne => Size::Single,
        Mandatory::None | Mandatory::Rep => {
            return match (opcode, prefix) {
                (0x12, Mandatory::Rep) => Some(Sse3::EvenSingles),
                (0x16, Mandatory::Rep) => Some(Sse3::OddSingles),
                _ => None,
            };
        }
    };
    Some(match opcode {
        0x12 if matches!(prefix, Mandatory::Repne) => Sse3::LowDouble,
        0x7C => Sse3::HorizontalAdd(size),
        0x7D => Sse3::HorizontalSub(size),
        0xD0 => Sse3::AddSub(size),
        _ => return None,
    })
}

/// LDDQU: 揃っていなくてよいメモリからの 128 ビットの読み。
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes) -> Result<Sse, DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
pub(super) fn unaligned_load(cur: &mut Cursor<'_>, prefixes: &Prefixes) -> Result<Sse, DecodeError> {
    let (reg, rm) = modrm(cur, prefixes)?;
    Ok(Sse::Move { alignment: Alignment::Any, way: Way::Load, xmm: reg, other: Xmm::Mem(rm.mem()?) })
}
