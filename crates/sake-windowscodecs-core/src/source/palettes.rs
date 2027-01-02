//! IWICBitmapSource::CopyPalette と、源をたどって求めるパレット。ゲストの作った源を呼ぶことと、遅れて写す画素を写すことは殻で、
//! [`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicpalette.golden・guest/wicwrap.golden・guest/wicguest.golden・guest/wicguestconv.golden・
//! guest/wicturned.golden・guest/wiclazy.golden) で測った。

use sake_core::end::Broken;
use sake_image::Palette;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Objects, shot};
use crate::answering::foreign;
use crate::bitmap::Pixels;
use crate::cases::WindowscodecsCase;
use crate::converting::{Converter, Shown};
use crate::guestly::method;
use crate::object::Object;
use crate::refusal::{Refusal, code};
use crate::turning::Turning;

#[cfg(test)]
mod tests;

/// IWICBitmapSource の表の CopyPalette の位置。
const COPY_PALETTE: u32 = 6;

/// 源をたどった先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// そのパレット。
    Palette(Palette),
    /// 遅れて写すビットマップ。画素を写してからたどり直す。
    Pending(u32),
    /// 失敗の答え。
    Refused(Refusal),
}

/// パレットの物 `at` の中身。NULL は E_INVALIDARG。
fn given(objects: &Objects, at: u32) -> Result<Found, Halt> {
    if at == 0 {
        return Ok(Found::Refused(Refusal::InvalidArgument));
    }
    if let Object::Palette(palette) = objects.kind_ref(at).ok_or_else(foreign)? { Ok(Found::Palette(palette.clone())) } else { Err(foreign()) }
}

/// 源 `at` をたどって求めたパレット。
///
/// # Errors
///
/// 絵の源でない物か、ゲストの作った物。
///
/// # 契約
/// - 拒む: 絵の源でない物は `NotWicObject`、ゲストの作った物は `ForeignSource` で止まる
/// - 後: パレットを持たなければ PALETTEUNAVAILABLE、初期化していない物はその失敗の答え、遅れて写すビットマップに着けばその番地 @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::palettes::tests::wrappers_show_their_sources_palette)
pub fn found(objects: &Objects, at: u32) -> Result<Found, Halt> {
    let mut at = at;
    loop {
        let kept = |palette: &Option<Palette>| match palette {
            Some(palette) => Found::Palette(palette.clone()),
            None => Found::Refused(Refusal::PaletteUnavailable),
        };
        at = match objects.kind_ref(at).ok_or_else(foreign)? {
            Object::Bitmap(bitmap) => {
                return Ok(if matches!(bitmap.pixels, Pixels::Pending(_)) { Found::Pending(at) } else { kept(&bitmap.palette) });
            }
            Object::Converter(converter) => match converter.ready() {
                Ok(ready) => match &ready.palette {
                    Shown::Source(source) => *source,
                    Shown::Given(palette) => return given(objects, *palette),
                    Shown::Own(own) => return Ok(Found::Palette(own.clone())),
                    Shown::None => return Ok(Found::Refused(Refusal::PaletteUnavailable)),
                },
                Err(refusal) => return Ok(Found::Refused(refusal)),
            },
            Object::Clipper(Some(clipper)) => clipper.source,
            Object::Clipper(None) => return Ok(Found::Refused(Refusal::NotInitialized)),
            Object::Turner(turner) => match turner.ready() {
                Ok(turner) => turner.source,
                Err(refusal) => return Ok(Found::Refused(refusal)),
            },
            Object::Decoder(_) => return Ok(kept(&shot(objects, at).map_err(|_| foreign())?.palette)),
            Object::Scaler(_) => return Ok(Found::Refused(Refusal::PaletteUnavailable)),
            Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => {
                return Err(Halt::Refused(WindowscodecsCase::ForeignSource.into()));
            }
            Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => return Err(foreign()),
        };
    }
}

/// 呼び出しの先。
enum Route {
    /// 源の CopyPalette をそのまま呼ぶ。`checked` なら出力先の NULL を先に断る。
    Forward {
        /// 源。
        source: u32,
        /// 出力先の NULL を断る。
        checked: bool,
    },
    /// ゲストの作った源の全体を写してから。
    Fill(u32),
    /// パレットを持たない。出力先の NULL が先。
    Unavailable,
    /// 自分でたどって書く。
    Own,
}

/// `this` の CopyPalette の呼び出しの先。
fn route(objects: &Objects, this: u32) -> Result<Route, Halt> {
    let forward = |source, checked| Route::Forward { source, checked };
    Ok(match objects.kind_ref(this).ok_or_else(foreign)? {
        Object::Converter(Converter::Ready(ready)) if ready.outside.is_some() && ready.conversion.from() == ready.conversion.to() => forward(ready.source, false),
        Object::GuestClipper(clipper) => forward(clipper.source, false),
        Object::GuestTurner(turner) => forward(turner.source, false),
        Object::GuestDirect(direct) | Object::GuestDirectScaler(direct) => forward(direct.source, true),
        Object::GuestBitmap(lazy) => Route::Fill(lazy.source),
        Object::GuestScaler(_) => Route::Unavailable,
        Object::Factory | Object::Bitmap(_) | Object::Palette(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => Route::Own,
    })
}

/// 殻への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Wanted {
    /// ゲストの関数を呼ぶ。
    Call(Invoke),
    /// ゲストの作った源 `source` の全体を写してから CopyPalette を行う。呼び出しの答えは殻が決める。
    Fill {
        /// ビットマップ。
        this: u32,
        /// 源。
        source: u32,
        /// 出力先のパレット。
        out: u32,
    },
    /// 遅れて写すビットマップ `this` の画素を今写す。源が断れば、その答えで呼び出しを終える。
    Load {
        /// ビットマップ。
        this: u32,
    },
}

/// [`Wanted`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 済んだ。
    Done,
    /// ゲストの関数の戻り。
    Returned(Returned),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 源の答えをそのまま返す。
    Relayed,
    /// 源を写し終えた。
    Filled,
    /// 画素を写し終えた。
    Loaded {
        /// 呼ばれた物。
        this: u32,
        /// 出力先のパレット。
        out: u32,
    },
}

/// 借りる状態。
pub use crate::object::calls::State;

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 失敗の答えで終える。
const fn refused(refusal: Refusal) -> Stepped {
    Ok(Step::Done(Answer::new(code(refusal))))
}

/// `this` の源のパレットを、パレットの物 `out` に写す。
fn copied(state: State<'_>, this: u32, out: u32) -> Stepped {
    match found(state.objects, this)? {
        Found::Refused(refusal) => refused(refusal),
        Found::Pending(bitmap) => Ok(Step::Ask(Wanted::Load { this: bitmap }, Next::Loaded { this, out })),
        Found::Palette(palette) => {
            let Object::Palette(held) = state.objects.kind_mut(out).ok_or_else(foreign)? else { return Err(foreign()) };
            *held = palette;
            Ok(Step::Done(Answer::new(0)))
        }
    }
}

/// IWICBitmapSource::CopyPalette。
pub struct CopyPalette;

impl Operation for CopyPalette {
    type Args = (ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 絵の源でない物と、パレットでないポインタは `NotWicObject` で止まる。源の表を読めなければ access violation
    /// - 後: ゲストの作った源の上の物は源の方法をそのまま呼ぶか写してもらう。初期化していない切り抜きと向きの変換は出力先が NULL でも NOTINITIALIZED。他はパレットの NULL が E_INVALIDARG、源がパレットを持たなければ PALETTEUNAVAILABLE で、残りはパレットの中身を源のパレットにして S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::palettes::tests::wrappers_show_their_sources_palette)
    fn start(mut state: State<'_>, (this, out): Self::Args) -> Stepped {
        let (this, out) = (this.0, out.get());
        match route(state.objects, this)? {
            Route::Forward { source, checked } => {
                if checked && out == 0 {
                    return refused(Refusal::InvalidArgument);
                }
                let call = method(&mut state.guest, (source, state.word), COPY_PALETTE, vec![Argument::Value(source), Argument::Value(out)])?;
                Ok(Step::Ask(Wanted::Call(call), Next::Relayed))
            }
            Route::Fill(source) => Ok(Step::Ask(Wanted::Fill { this, source, out }, Next::Filled)),
            Route::Unavailable => refused(if out == 0 { Refusal::InvalidArgument } else { Refusal::PaletteUnavailable }),
            Route::Own => {
                if matches!(state.objects.kind_ref(this), Some(Object::Clipper(None) | Object::Turner(Turning::New | Turning::Refused(_)))) {
                    return refused(Refusal::NotInitialized);
                }
                if out == 0 {
                    return refused(Refusal::InvalidArgument);
                }
                copied(state, this, out)
            }
        }
    }

    /// # 契約
    /// - 拒む: [`CopyPalette::start`] と同じ
    /// - 後: 源の答えはそのまま返し、画素を写し終えたらたどり直す @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::palettes::tests::wrappers_show_their_sources_palette)
    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Relayed, Supplied::Returned(returned)) => Ok(Step::Done(Answer::new(returned.value))),
            (Next::Loaded { this, out }, Supplied::Done) => copied(state, this, out),
            _ => Err(Halt::Broken(Broken::State("CopyPalette の頼みと違う答えが届いた"))),
        }
    }
}
