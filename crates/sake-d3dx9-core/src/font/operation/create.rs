//! D3DXCreateFont の四つの関数。

use sake_winapi::args::{Bool32, ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{FontCase, Function, Screen, Stepped, done, make};
use crate::font::desc::{self, ANSI_BYTES, Desc, WIDE_BYTES};
use crate::sprite::operation::INVALIDCALL;

/// ANSI の名前を読むバイト数の上限。
const NAME_LIMIT: usize = 0x1_0000;

/// 引数の記述。
type Numbers = (Number, Number, Number, Number, Bool32, Number, Number, Number, Number);

/// D3DXCreateFont の引数の記述。名前は後で入れる。
fn described((height, width, weight, mips, italic, charset, precision, quality, pitch): Numbers) -> Desc {
    let low = |value: Number| value.0.to_le_bytes()[0];
    Desc { height: height.0, width: width.0, weight: weight.0, mips: mips.0, italic: italic.0, kinds: [low(charset), low(precision), low(quality), low(pitch)], face: [0; desc::FACE_UNITS] }
}

/// CreateFont の引数: 装置、数の 9 つ、名前、書き戻し先。
type Full = (ComObject, Number, Number, Number, Number, Bool32, Number, Number, Number, Number, Va, Va);

/// 名前の番地を欄にする読み方。
type ReadFace = fn(&mut Screen<'_>, Va) -> Result<[u16; desc::FACE_UNITS], Halt>;

/// 引数から作る。
fn create(screen: &mut Screen<'_>, (device, height, width, weight, mips, italic, charset, precision, quality, pitch, name, out): Full, face: ReadFace) -> Stepped {
    if device.0 == 0 || out.get() == 0 {
        return done(INVALIDCALL);
    }
    let mut desc = described((height, width, weight, mips, italic, charset, precision, quality, pitch));
    if name.get() != 0 {
        desc.face = face(screen, name)?;
    }
    make(device.0, out, desc)
}

/// UTF-16 の名前。
fn wide_face(screen: &mut Screen<'_>, name: Va) -> Result<[u16; desc::FACE_UNITS], Halt> {
    let units = screen.guest.wide_string(name, NAME_LIMIT)?.ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
    Ok(desc::face_of(&units))
}

/// ANSI の名前。
fn ansi_face(screen: &mut Screen<'_>, name: Va) -> Result<[u16; desc::FACE_UNITS], Halt> {
    let bytes = screen.guest.c_string(name, NAME_LIMIT)?.ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
    desc::face_of_ansi(&bytes, screen.page).ok_or(Halt::Refused(FontCase::UnreadableName.into()))
}

/// D3DXCreateFontW。
pub struct CreateW;

impl Function for CreateW {
    type Args = Full;

    fn begin(screen: &mut Screen<'_>, args: Full) -> Stepped {
        create(screen, args, wide_face)
    }
}

/// D3DXCreateFontA。
pub struct CreateA;

impl Function for CreateA {
    type Args = Full;

    fn begin(screen: &mut Screen<'_>, args: Full) -> Stepped {
        create(screen, args, ansi_face)
    }
}

/// D3DXCreateFontIndirectW。
pub struct CreateIndirectW;

impl Function for CreateIndirectW {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, (device, at, out): Self::Args) -> Stepped {
        if device.0 == 0 || at.get() == 0 || out.get() == 0 {
            return done(INVALIDCALL);
        }
        let bytes: [u8; WIDE_BYTES] = screen.guest.read(at)?;
        let desc = Desc::from_wide(&bytes).ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
        make(device.0, out, desc)
    }
}

/// D3DXCreateFontIndirectA。
pub struct CreateIndirectA;

impl Function for CreateIndirectA {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, (device, at, out): Self::Args) -> Stepped {
        if device.0 == 0 || at.get() == 0 || out.get() == 0 {
            return done(INVALIDCALL);
        }
        let bytes: [u8; ANSI_BYTES] = screen.guest.read(at)?;
        let desc = Desc::from_ansi(&bytes, screen.page).ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
        make(device.0, out, desc)
    }
}
