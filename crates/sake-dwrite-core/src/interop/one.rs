//! IDWriteGdiInterop1 の CreateFontFromLOGFONT と GetFontSignature。
//!
//! 引数の扱いは CI の Windows Server で測った (docs/measured/dwrite.md の「GDI との行き来」)。

use sake_font::ttf::Reader;
use sake_gdi32_core::fonttables::font_signature;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::calls::{CreateFontFromLogfont, Interop, Made, Table, asked};
use crate::cases::DwriteCase;
use crate::faces::calls::file_of;
use crate::fonts::Look;

const S_OK: u32 = 0;
const E_INVALIDARG: u32 = 0x8007_0057;
/// FONTSIGNATURE の大きさ。
const SIGNATURE: usize = 24;

/// IDWriteGdiInterop1::CreateFontFromLOGFONT。集まりは NULL (システムの集まり) か、渡した書体の集まり。
pub struct CreateFontFromLogfontIn;

impl Operation for CreateFontFromLogfontIn {
    type Args = (ComObject, Va, ComObject, WordOut);
    type State<'a> = Interop<'a>;
    type Ask = Made;
    type Next = WordOut;

    fn start(mut interop: Interop<'_>, (this, log, collection, out): Self::Args) -> Result<Step<Made, WordOut>, Halt> {
        let factory = interop.factory(this)?;
        let collection = if collection.0 == 0 {
            None
        } else {
            interop.table.collection(collection).ok_or(Halt::Refused(DwriteCase::GuestCollection.into()))?;
            Some(collection.0)
        };
        asked(&mut interop, factory, collection, (log, out))
    }

    fn resume(interop: Interop<'_>, out: WordOut, font: u32) -> Result<Step<Made, WordOut>, Halt> {
        CreateFontFromLogfont::resume(interop, out, font)
    }
}

/// 書体の印を `out` へ書く。`look` が `None` (NULL の引数) なら 0 を書いて E_INVALIDARG。
fn signed(interop: &mut Interop<'_>, look: Option<Look>, out: Va) -> Result<Answer, Halt> {
    let Some(look) = look else {
        interop.guest.write(out, &[0; SIGNATURE])?;
        return Ok(Answer::new(E_INVALIDARG));
    };
    let (file, face) = file_of(interop.files, look)?;
    let words = file.table(face, *b"OS/2").and_then(|os2| font_signature(&Reader { bytes: os2 })).ok_or(Halt::Refused(DwriteCase::BrokenFontFile.into()))?;
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    interop.guest.write(out, &bytes)?;
    Ok(Answer::new(S_OK))
}

/// GetFontSignature の引数の書体の引き方。
pub trait Signed {
    /// ポインタ `this` の書体。
    fn look(table: &dyn Table, this: ComObject) -> Option<Look>;
}

/// 書体の実体を渡す GetFontSignature。
pub struct OfFace;

impl Signed for OfFace {
    fn look(table: &dyn Table, this: ComObject) -> Option<Look> {
        table.face(this)
    }
}

/// 書体を渡す GetFontSignature。
pub struct OfFont;

impl Signed for OfFont {
    fn look(table: &dyn Table, this: ComObject) -> Option<Look> {
        table.font(this)
    }
}

/// IDWriteGdiInterop1::GetFontSignature。
///
/// # Errors
/// GDI との行き来でないか、`K` の書体でないポインタ。機械に無いか読めない書体のファイル。書けない出力先。
///
/// # 契約
/// - 後: OS/2 の表の印を書いて S_OK。NULL の書体は 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(tests::a_signature_is_read_from_the_file) @test(sake::guests dwgdi1::the_default_host_matches_windows)
pub fn signature<K: Signed>(mut interop: Interop<'_>, (this, object, out): (ComObject, ComObject, Va)) -> Result<Answer, Halt> {
    interop.factory(this)?;
    let look = if object.0 == 0 { None } else { Some(K::look(interop.table, object).ok_or(Halt::Refused(DwriteCase::NotObject.into()))?) };
    signed(&mut interop, look, out)
}

#[cfg(test)]
mod tests;
