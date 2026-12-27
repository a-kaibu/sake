//! ID3DXFont の GetGlyphData と Preload の四つの関数。

use sake_kernel32_core::codepage;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::load::{Finish, Item, Job, Stage, advance};
use super::{FontCase, Function, Next, Request, Screen, Stepped, done};
use crate::sprite::operation::INVALIDCALL;

/// 読む文字列の長さの上限。
const TEXT_LIMIT: usize = 0x1_0000;

/// 文字を字の番号にしてから読み込む。
fn letters(screen: &mut Screen<'_>, this: u32, units: Vec<u16>) -> Stepped {
    let held = screen.font(this)?.held();
    let job = Job { this, rest: Vec::new(), finish: Finish::Preloaded };
    Ok(Step::Ask(Request::Indices { held, units }, Next::Loading { job, stage: Stage::Indexed }))
}

/// `at` からの `len` バイト。
fn read(screen: &mut Screen<'_>, at: Va, len: usize) -> Result<Vec<u8>, Halt> {
    let mut bytes = vec![0; len];
    screen.guest.read_into(at, &mut bytes)?;
    Ok(bytes)
}

/// `first` から `last` まで。`first` が後なら何も読み込まない (guest/d3dxglyph.golden)。
fn range(first: u32, last: u32) -> Result<Vec<u16>, Halt> {
    let refused = |_too_large| Halt::Refused(FontCase::UnmeasuredRange.into());
    let end = u16::try_from(last).map_err(refused)?;
    let Ok(start) = u16::try_from(first) else { return Ok(Vec::new()) };
    Ok((start..=end).collect())
}

/// ID3DXFont::GetGlyphData。
pub struct GetGlyphData;

impl Function for GetGlyphData {
    type Args = (ComObject, Number, Va, Va, Va);

    fn begin(screen: &mut Screen<'_>, (this, glyph, texture, area, cell): Self::Args) -> Stepped {
        screen.font(this.0)?;
        let glyph = u16::try_from(glyph.0).map_err(|_too_large| Halt::Refused(FontCase::UnmeasuredRange.into()))?;
        let finish = Finish::Data { glyph, out: [texture.get(), area.get(), cell.get()] };
        advance(screen, Job { this: this.0, rest: vec![Item::Glyph(glyph)], finish })
    }
}

/// ID3DXFont::PreloadCharacters。
pub struct PreloadCharacters;

impl Function for PreloadCharacters {
    type Args = (ComObject, Number, Number);

    fn begin(screen: &mut Screen<'_>, (this, first, last): Self::Args) -> Stepped {
        letters(screen, this.0, range(first.0, last.0)?)
    }
}

/// ID3DXFont::PreloadGlyphs。
///
/// d3dx9_43 は番号の並びを確保した後、GetGlyphOutline の引ける番号を書き込まないまま読み込む (再配布の DLL の静的な逆アセンブル)。
/// どの字が先に読み込まれるかはヒープの残りで決まるので、ここでは何も読み込まずに S_OK を答える。字は使うときに読み込む。
pub struct PreloadGlyphs;

impl Function for PreloadGlyphs {
    type Args = (ComObject, Number, Number);

    fn begin(screen: &mut Screen<'_>, (this, _first, _last): Self::Args) -> Stepped {
        screen.font(this.0)?;
        done(0)
    }
}

/// ID3DXFont::PreloadTextW。
pub struct PreloadTextW;

impl Function for PreloadTextW {
    type Args = (ComObject, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, text, count): Self::Args) -> Stepped {
        screen.font(this.0)?;
        if text.get() == 0 {
            return done(INVALIDCALL);
        }
        let unreadable = || Halt::Refused(FontCase::UnreadableText.into());
        let units = match usize::try_from(count.0.cast_signed()) {
            Ok(count) => read(screen, text, count.min(TEXT_LIMIT).saturating_mul(2))?.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect(),
            Err(_negative) => screen.guest.wide_string(text, TEXT_LIMIT)?.ok_or_else(unreadable)?,
        };
        letters(screen, this.0, units)
    }
}

/// ID3DXFont::PreloadTextA。
pub struct PreloadTextA;

impl Function for PreloadTextA {
    type Args = (ComObject, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, text, count): Self::Args) -> Stepped {
        screen.font(this.0)?;
        if text.get() == 0 {
            return done(INVALIDCALL);
        }
        let unreadable = || Halt::Refused(FontCase::UnreadableText.into());
        let bytes = match usize::try_from(count.0.cast_signed()) {
            Ok(count) => read(screen, text, count.min(TEXT_LIMIT))?,
            Err(_negative) => screen.guest.c_string(text, TEXT_LIMIT)?.ok_or_else(unreadable)?,
        };
        let units = codepage::wide(&bytes, screen.page).ok_or_else(unreadable)?;
        letters(screen, this.0, units)
    }
}
