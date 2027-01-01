//! 画素の形式と重ねの面の関数。gdi32 の ChoosePixelFormat などと opengl32 の wglChoosePixelFormat などが、同じ規則で答える。
//! 「GDI Generic」の形式は重ねの面を一つも持たないので、主の面 (0 番) だけが番号として通る。
//!
//! 全て Windows 実機 (guest/pixopen.golden・guest/pixfmt.golden・guest/wglctx.golden) で測った。docs/measured/opengl32.md。

use core::marker::PhantomData;

use sake_gdi32_core::dc::Hgdi;
use sake_mem::guest::Va;
use sake_winapi::args::{Bool32, DataLength, GlInt, Index, Number};
use sake_winapi::step::{Answer, Halt};

use super::calls::{OnAim, Wgl, reply, unmeasured};
use crate::format::{DESCRIPTOR_LEN, Wanted};
use crate::surface::{self, Aim, Described, Refused};

#[cfg(test)]
mod tests;

/// wglChoosePixelFormat。
#[derive(Debug)]
pub struct ChooseFormat;

impl OnAim for ChooseFormat {
    type Args = (Hgdi, Va);
    type Kept = Va;

    fn split((dc, wanted): (Hgdi, Va)) -> (Hgdi, Va) {
        (dc, wanted)
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, wanted: Va) -> Result<Answer, Halt> {
        if aim == Aim::NotDc {
            return Ok(reply(surface::Answer::fail(Refused::InvalidHandle)));
        }
        let bytes = state.guest.read::<DESCRIPTOR_LEN>(wanted)?;
        Ok(reply(surface::choose(&mut state.driver.listed, &aim, (Wanted::read(&bytes), state.driver.list)).map_err(unmeasured)?))
    }
}

/// wglDescribePixelFormat。
#[derive(Debug)]
pub struct DescribeFormat;

impl OnAim for DescribeFormat {
    type Args = (Hgdi, Index, DataLength, Va);
    type Kept = (u32, u32, Va);

    fn split((dc, index, size, out): (Hgdi, Index, DataLength, Va)) -> (Hgdi, (u32, u32, Va)) {
        (dc, (index.0, size.0, out))
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, (index, size, out): (u32, u32, Va)) -> Result<Answer, Halt> {
        let (answer, bytes) = surface::describe(&mut state.driver.listed, &aim, Described { index, size, list: state.driver.list }, out.get() != 0);
        if let Some(bytes) = bytes {
            state.guest.write(out, &bytes)?;
        }
        Ok(reply(answer))
    }
}

/// wglGetPixelFormat。
#[derive(Debug)]
pub struct GetFormat;

impl OnAim for GetFormat {
    type Args = (Hgdi,);
    type Kept = ();

    fn split((dc,): (Hgdi,)) -> (Hgdi, ()) {
        (dc, ())
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, (): ()) -> Result<Answer, Halt> {
        let chosen = match aim {
            Aim::Live { target, .. } => state.driver.chosen(target),
            Aim::Ended | Aim::NotDc => None,
        };
        Ok(reply(match chosen {
            Some(number) => surface::Answer::quiet(number.get()),
            None => surface::Answer::fail(Refused::InvalidPixelFormat),
        }))
    }
}

/// wglSetPixelFormat。
#[derive(Debug)]
pub struct SetFormat;

impl OnAim for SetFormat {
    type Args = (Hgdi, Index, Va);
    type Kept = u32;

    fn split((dc, index, _): (Hgdi, Index, Va)) -> (Hgdi, u32) {
        (dc, index.0)
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, index: u32) -> Result<Answer, Halt> {
        Ok(reply(state.driver.set(aim, index)?))
    }
}

/// gdi32 の GetPixelFormat。最後のエラーが wglGetPixelFormat と違う。
#[derive(Debug)]
pub struct GdiGetFormat;

impl OnAim for GdiGetFormat {
    type Args = (Hgdi,);
    type Kept = ();

    fn split((dc,): (Hgdi,)) -> (Hgdi, ()) {
        (dc, ())
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, (): ()) -> Result<Answer, Halt> {
        let chosen = match aim {
            Aim::Live { target, .. } => state.driver.chosen(target),
            Aim::Ended | Aim::NotDc => None,
        };
        Ok(reply(match chosen {
            Some(number) => surface::Answer::quiet(number.get()),
            None if state.driver.asked => surface::Answer::fail(Refused::InvalidPixelFormat),
            None => surface::Answer::quiet(0),
        }))
    }
}

/// gdi32 の SetPixelFormat。呼んだことを覚える。
#[derive(Debug)]
pub struct GdiSetFormat;

impl OnAim for GdiSetFormat {
    type Args = (Hgdi, Index, Va);
    type Kept = u32;

    fn split(args: (Hgdi, Index, Va)) -> (Hgdi, u32) {
        SetFormat::split(args)
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, index: u32) -> Result<Answer, Halt> {
        state.driver.asked = true;
        SetFormat::answer(state, aim, index)
    }
}

/// gdi32 の画素の形式の関数: opengl32 が載っていなければ、Windows の gdi32 は呼び出しの間だけ読み込んで放すので、`T` の後に読み込んでいる間
/// だけ続く状態を捨てる (guest/pixfmt.golden)。
#[derive(Debug)]
pub struct Borrowed<T>(PhantomData<T>);

impl<T: OnAim> OnAim for Borrowed<T> {
    type Args = T::Args;
    type Kept = T::Kept;

    fn split(args: T::Args) -> (Hgdi, T::Kept) {
        T::split(args)
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, kept: T::Kept) -> Result<Answer, Halt> {
        let answer = T::answer(state, aim, kept);
        if !state.loaded {
            state.driver.unload();
        }
        answer
    }
}

/// wglCreateLayerContext。主の面なら wglCreateContext と同じ。
#[derive(Debug)]
pub struct CreateLayerContext;

impl OnAim for CreateLayerContext {
    type Args = (Hgdi, GlInt);
    type Kept = i32;

    fn split((dc, plane): (Hgdi, GlInt)) -> (Hgdi, i32) {
        (dc, plane.0)
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, plane: i32) -> Result<Answer, Halt> {
        Ok(reply(match state.driver.seen(aim).layer(plane) {
            Some(answer) => answer,
            None => state.driver.create(aim)?,
        }))
    }
}

/// wglDescribeLayerPlane。いつも 0。
#[derive(Debug)]
pub struct DescribeLayerPlane;

impl OnAim for DescribeLayerPlane {
    type Args = (Hgdi, Index, GlInt, DataLength, Va);
    type Kept = (u32, i32);

    fn split((dc, index, plane, _, _): (Hgdi, Index, GlInt, DataLength, Va)) -> (Hgdi, (u32, i32)) {
        (dc, (index.0, plane.0))
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, (index, plane): (u32, i32)) -> Result<Answer, Halt> {
        Ok(reply(state.driver.seen(aim).described((index, state.driver.list), plane)))
    }
}

/// wglGetLayerPaletteEntries と wglSetLayerPaletteEntries。いつも 0。
#[derive(Debug)]
pub struct LayerPaletteEntries;

impl OnAim for LayerPaletteEntries {
    type Args = (Hgdi, GlInt, Index, Number, Va);
    type Kept = i32;

    fn split((dc, plane, _, _, _): (Hgdi, GlInt, Index, Number, Va)) -> (Hgdi, i32) {
        (dc, plane.0)
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, plane: i32) -> Result<Answer, Halt> {
        Ok(reply(state.driver.seen(aim).palette(plane)))
    }
}

/// wglRealizeLayerPalette。いつも 0。
#[derive(Debug)]
pub struct RealizeLayerPalette;

impl OnAim for RealizeLayerPalette {
    type Args = (Hgdi, GlInt, Bool32);
    type Kept = i32;

    fn split((dc, plane, _): (Hgdi, GlInt, Bool32)) -> (Hgdi, i32) {
        (dc, plane.0)
    }

    fn answer(state: &mut Wgl<'_>, aim: Aim, plane: i32) -> Result<Answer, Halt> {
        LayerPaletteEntries::answer(state, aim, plane)
    }
}
