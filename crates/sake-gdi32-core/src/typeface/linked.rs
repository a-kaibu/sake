//! ビットマップの書体 "MS Sans Serif" が他の書体から借りる日本語の文字の幅。
//!
//! 808 の日本語版 Windows (guest/linkdraw.ja-golden の sans.11) で、CP932 の文字を UTF-16 にして DrawTextW で一文字ずつ測った規則:
//! - 半角カナと漢字は、結んだ面 MS UI Gothic の 10 画素の送り幅。
//! - 記号・英数字・ギリシャ文字・キリル文字・罫線は文字によって違う書体から借りるので、測った幅の表を引く (かなも同じ行にある)。
//!   表 (`OUT_DIR/linked_table.rs`) は build.rs が作る。

use sake_font::bytecode::Ppem;
use sake_font::sysface::FontFile;
use super::system::{Sized, SystemError};
use sake_kernel32_core::codepage::CodePage;

include!(concat!(env!("OUT_DIR"), "/linked_table.rs"));

/// 結んだ面と、その em の画素の数 (高さ -11 と -12 の像は同じ)。
const LINKED: (&str, u32) = ("MS UI Gothic", 10);

/// ビットマップの書体で測る日本語の文字 `unit` の幅。
///
/// # 契約
/// - 拒む: 表に無い文字で、ホストが結んだ面を渡していなければ `Linked`、面の対応に無ければ `MissingGlyph`、32 ビットに収まらなければ `Unsized`
/// - 後: 測った表の幅か、表に無ければ結んだ面の送り幅を大きさにした値 @test(sake::guests japan::linkdraw::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&[FontFile], u16) -> Result<i32, SystemError>)]
pub fn advance(files: &[FontFile], unit: u16) -> Result<i32, SystemError> {
    if let Some((_, width)) = LINKED_ADVANCES.binary_search_by_key(&unit, |(key, _)| *key).ok().and_then(|at| LINKED_ADVANCES.get(at)) {
        return Ok(i32::from(*width));
    }
    let (name, ppem) = LINKED;
    for file in files {
        if let Some(face) = file.faces.iter().find(|face| face.english.iter().copied().eq(name.encode_utf16())) {
            let found = Sized { file, face, code_page: CodePage::Japanese, size: Ppem { wide: ppem, tall: ppem }, bold: false, shell: None };
            return found.placed(u32::from(unit)).map(|(_, width)| width);
        }
    }
    // 結んだ面はホストの渡すフォントなので、無いことがある (Gdi の表の誤りではない)。
    Err(SystemError::Linked)
}
