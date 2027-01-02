//! LoadImage の LR_LOADTRANSPARENT と LR_LOADMAP3DCOLORS: 資源の DIB の色表を系の色に置き換える。
//!
//! Windows 実機 (guest/loadmapped.golden、資源は guest/loadmapped.rc) で測った規則:
//! - LR_LOADMAP3DCOLORS は色表の (128, 128, 128)・(192, 192, 192)・(223, 223, 223) の項目をすべて COLOR_3DSHADOW・
//!   COLOR_3DFACE・COLOR_3DLIGHT にする。
//! - LR_LOADTRANSPARENT は画素の並びの最初のバイト (下から上の DIB では左下) の、下位のビット数ぶんを番号とする色表の項目を
//!   COLOR_WINDOW にする。LR_LOADMAP3DCOLORS も立っていれば COLOR_3DFACE にし、灰色の置き換えはしない。
//! - 16 (555)・24・32 ビット (BI_RGB) の DIB はどちらの旗でも変わらない。

use sake_gdi32_core::packed::{Coding, Layout};

use crate::cases::User32Case;
use crate::color::SYSTEM_COLORS;

/// LR_LOADTRANSPARENT。
pub const LR_LOADTRANSPARENT: u32 = 0x0020;
/// LR_LOADMAP3DCOLORS。
pub const LR_LOADMAP3DCOLORS: u32 = 0x1000;

/// COLOR_WINDOW。
const COLOR_WINDOW: usize = 5;
/// COLOR_3DFACE。
const COLOR_3DFACE: usize = 15;
/// COLOR_3DSHADOW。
const COLOR_3DSHADOW: usize = 16;
/// COLOR_3DLIGHT。
const COLOR_3DLIGHT: usize = 22;
/// LR_LOADMAP3DCOLORS の置き換える灰色の明るさと、置き換える先の系の色。
const GRAYS: [(u8, usize); 3] = [(128, COLOR_3DSHADOW), (192, COLOR_3DFACE), (223, COLOR_3DLIGHT)];
/// BITMAPINFOHEADER の biCompression の位置 (BI_RGB は 0)。
const COMPRESSION_AT: usize = 16;
/// BITMAPCOREHEADER の大きさ (色表の項目が 3 バイト)。
const CORE_HEADER: u8 = 12;

/// 系の色 `index` を色表の項目 (青・緑・赤・0) にしたもの。
fn entry(index: usize) -> Option<[u8; 4]> {
    let [red, green, blue, _] = SYSTEM_COLORS.get(index)?.to_le_bytes();
    Some([blue, green, red, 0])
}

/// 旗 `flags` の通りに、詰めた DIB `bytes` (形は `layout`) の色表を置き換える。
///
/// # Errors
/// 測っていない形 (RLE、555 でないマスクの色、BITMAPCOREHEADER) と、色表の外の番号。
pub(super) fn recolor(bytes: &mut [u8], layout: &Layout, flags: u32) -> Result<(), User32Case> {
    let transparent = flags & LR_LOADTRANSPARENT != 0;
    let map = flags & LR_LOADMAP3DCOLORS != 0;
    if !transparent && !map {
        return Ok(());
    }
    let depth = match layout.coding {
        Coding::Rgb24 | Coding::Rgb32 => return Ok(()),
        Coding::Fields16(_) if bytes.get(COMPRESSION_AT) == Some(&0) => return Ok(()),
        Coding::Indexed(depth) if bytes.first() != Some(&CORE_HEADER) => depth,
        Coding::Indexed(_) | Coding::Rle8 | Coding::Rle4 | Coding::Fields16(_) | Coding::Fields32(_) => return Err(User32Case::ModuleImageWithResources),
    };
    let first = bytes.get(sake_num::host_len(layout.bits_at)).copied().ok_or(User32Case::UnreadableBitmapResource)?;
    let table = sake_num::host_len(layout.bits_at.saturating_sub(layout.palette_bytes()))..sake_num::host_len(layout.bits_at);
    let table = bytes.get_mut(table).ok_or(User32Case::UnreadableBitmapResource)?;
    let (entries, _) = table.as_chunks_mut::<4>();
    if transparent {
        let index = match depth {
            1 => first & 1,
            4 => first & 0x0F,
            _ => first,
        };
        let found = entries.get_mut(usize::from(index)).ok_or(User32Case::BitmapIndexOutsideColors)?;
        let target = if map { COLOR_3DFACE } else { COLOR_WINDOW };
        *found = entry(target).ok_or(User32Case::UnmeasuredIndex)?;
        return Ok(());
    }
    for found in entries {
        let [blue, green, red, _] = *found;
        let gray = GRAYS.iter().find(|(level, _)| [blue, green, red] == [*level; 3]);
        if let Some((_, target)) = gray {
            *found = entry(*target).ok_or(User32Case::UnmeasuredIndex)?;
        }
    }
    Ok(())
}
