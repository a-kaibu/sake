//! SSE3 の、二つの 128 ビットの値から一つを作る命令の番号。

use crate::ieee::Size;
use crate::inst::sse::Sse3;

use super::Mandatory;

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
