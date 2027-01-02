//! シートの題名の文字。

use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Va;

use super::{Sheets, refused};
use crate::cases::Comctl32Case;

/// PSH_PROPTITLE の題名: `caption` の文字に " Properties" を足した NUL 終端の文字列 (`encoding` の文字種)。
///
/// # 契約
/// - 拒む: 読めない文字列
/// - 後: 元の文字と " Properties" と NUL @test(sake::guests sheethelp::the_default_host_matches_windows)
pub(super) fn composed(state: &mut Sheets<'_>, caption: u32, encoding: Encoding) -> Result<Vec<u8>, sake_winapi::step::Halt> {
    let mut bytes = Vec::new();
    let mut at = caption;
    let mut units = Vec::new();
    loop {
        let unit = if encoding == Encoding::Wide {
            u16::from_le_bytes(state.guest.read::<2>(Va::new(at)).map_err(|_| refused(Comctl32Case::SheetShape))?)
        } else {
            u16::from(u8::from_le_bytes(state.guest.read::<1>(Va::new(at)).map_err(|_| refused(Comctl32Case::SheetShape))?))
        };
        if unit == 0 {
            break;
        }
        units.push(unit);
        at = at.wrapping_add(encoding.pick(1, 2));
    }
    for unit in units.into_iter().chain(" Properties".encode_utf16()).chain([0]) {
        let [low, high] = unit.to_le_bytes();
        bytes.push(low);
        if encoding == Encoding::Wide {
            bytes.push(high);
        }
    }
    Ok(bytes)
}
