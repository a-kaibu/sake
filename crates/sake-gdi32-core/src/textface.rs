//! GetTextFaceA: 選んだフォントの書体の名前。
//!
//! 規則は CI の Windows で測った (guest/gditext.golden、guest/dialog.golden の probe.face、guest/wizfont.ja-golden の face)。

use sake_num::{Absent, Clamped, OrAbsent};
use sake_winapi::args::{DataLength, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::fonted::{default_font, memfont, raster, sans_serif, system_face};
use crate::lettering::{Lettered, refused, system_halt, translated, written};
use crate::typeface::{sansserif, system};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 既定のフォントの名前。
const SYSTEM: &[u8] = b"System";

/// 族の名前 (UTF-16、NUL か終わりまで) の ASCII のバイト (GetTextFaceA が書く書体の名前)。
///
/// # 契約
/// - 拒む: NUL の前に ASCII でない字があれば `None`
/// - 後: NUL の前の各々の字を 1 バイトにした並び (Windows 実機 guest/dialog.golden の probe.face) @test(sake::guests dialog::the_default_host_matches_windows) @kani(gdi_face_ascii) @test(an_ascii_family_keeps_its_bytes)
#[must_use]
pub fn ascii_face(family: &[u16]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for &unit in family {
        if unit == 0 {
            break;
        }
        bytes.push(u8::try_from(unit).ok().filter(u8::is_ascii)?);
    }
    Some(bytes)
}

/// GetTextFaceA: フォントの名前 (既定のフォントは "System"、メモリのフォントはその族の名前、機械のフォントは [`system::text_face`]) を
/// 大きさ -1 までの長さで NUL 終わりで書いて、書いた長さ (NUL は数えない) を返す。NULL の DC は ERROR_INVALID_HANDLE で 0。
/// 最後のエラーは変えない。
///
/// # Errors
///
/// NULL でも DC でもないハンドル、測っていないフォント、ASCII でないメモリのフォントの名前、0 の大きさ、書けない出力先。
pub fn get_text_face_a(mut lent: Lettered<'_>, (dc, size, out): (Hdc, DataLength, Va)) -> Result<Answer, Halt> {
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    translated(lent.fonts, dc.0)?;
    // メモリのフォントは、登録したフォントの族の名前 (Windows 実機 guest/dialog.golden の probe.face)。
    let face = if let Some((ttf, _)) = memfont(lent.fonts, dc.0) {
        ascii_face(&ttf.family).ok_or_else(|| refused(Gdi32Case::NonAsciiCharacter))?
    } else if let Some((face, logical)) = system_face(lent.fonts, dc.0) {
        system::text_face(lent.fonts.files(), face, logical).map_err(system_halt)?
    } else if let Some(logical) = sans_serif(lent.fonts, dc.0) {
        // ビットマップの書体も選んだ名前のまま (guest/wizfont.ja-golden の face)。
        if logical.name() != sansserif::NAME || !sansserif::is_measured(logical) {
            return Err(refused(Gdi32Case::UnmeasuredSystemFont));
        }
        sansserif::NAME.to_vec()
    } else if let Some(font) = raster(lent.fonts, dc.0) {
        font.face.clone()
    } else {
        default_font(lent.fonts, dc.0)?;
        SYSTEM.to_vec()
    };
    if size.0 == 0 {
        return Err(refused(Gdi32Case::ZeroSize));
    }
    let room = usize::clamped(size.0).saturating_sub(1);
    let shown = room.min(face.len());
    let mut bytes = Vec::with_capacity(shown.saturating_add(1));
    bytes.extend_from_slice(face.get(..shown).absent_default(Absent::PastEnd));
    bytes.push(0);
    written(&mut lent.guest, out, &bytes)?;
    Ok(Answer::new(u32::clamped(shown)))
}
