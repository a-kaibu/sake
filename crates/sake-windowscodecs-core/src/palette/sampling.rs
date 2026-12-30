//! IWICPalette::InitializeFromBitmap。
//! ゲストの作った源に聞くことと、源の画素を読んで色を選ぶことは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicpalette.golden・guest/wicoptimal.golden・guest/wicguestpal.golden) で測った。失敗した初期化は前の中身を残す。

use sake_core::end::Broken;
use sake_image::{Format, Palette};
use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::answering::{Stop, foreign, given, stepped};
use crate::object::Object;
pub use crate::object::calls::State;
use crate::refusal::Refusal;
use crate::source::{guest_source, own_facts};

#[cfg(test)]
mod tests;

/// 色を採る呼び出しの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sample {
    /// 源。
    pub source: u32,
    /// 色の数。
    pub count: u32,
    /// 透明な黒を含めるか。
    pub transparent: bool,
}

/// 殻への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Wanted {
    /// ゲストの作った源に聞きながら色を採って、パレット `this` に入れる。呼び出しの答えは殻が決める。
    Guest {
        /// パレット。
        this: u32,
        /// 源と色の数。
        sample: Sample,
    },
    /// WIC の物の源の全ての画素を読んで色を採る。
    Colors {
        /// 源と色の数。
        sample: Sample,
        /// 源が CMYK か。
        inked: bool,
    },
}

/// [`Wanted`] の済み方。
#[derive(Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 採ったパレット。`Err` は断りの HRESULT。
    Colors(Result<Palette, u32>),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 答えは殻が決める。
    Forwarded,
    /// 色をパレット `this` に入れる。
    Filled(u32),
}

/// `this` のパレット。NULL は E_INVALIDARG。
fn palette<'a>(state: &'a mut State<'_>, this: u32) -> Result<&'a mut Palette, Stop> {
    given(this)?;
    match state.objects.kind_mut(this) {
        Some(Object::Palette(palette)) => Ok(palette),
        _ => Err(foreign().into()),
    }
}

/// 引数を確かめて、色を頼む。
fn begun(state: &mut State<'_>, this: u32, sample: Sample) -> Result<Step<Wanted, Next>, Stop> {
    if sample.source == 0 || !(2..=256).contains(&sample.count) {
        return Err(Refusal::InvalidArgument.into());
    }
    if guest_source(state.objects, sample.source) {
        palette(state, this)?;
        return Ok(Step::Ask(Wanted::Guest { this, sample }, Next::Forwarded));
    }
    palette(state, this)?;
    let inked = own_facts(state.objects, sample.source)?.format == Format::Cmyk32;
    Ok(Step::Ask(Wanted::Colors { sample, inked }, Next::Filled(this)))
}

/// IWICPalette::InitializeFromBitmap。
pub struct InitializeFromBitmap;

impl Operation for InitializeFromBitmap {
    type Args = (ComObject, Va, DataLength, Bool32);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: パレットでない物と、絵の源でない物は止まる
    /// - 後: 源の NULL と、2〜256 でない色の数は E_INVALIDARG。他は色を頼む。絵の拒みでパレットの中身は前のまま @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicoptimal::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::sampling::tests::the_count_is_checked_before_the_colors)
    fn start(mut state: State<'_>, (this, bitmap, count, transparent): Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        let sample = Sample { source: bitmap.get(), count: count.0, transparent: transparent.0 != 0 };
        stepped(begun(&mut state, this.0, sample))
    }

    fn resume(state: State<'_>, next: Next, Supplied::Colors(colors): Supplied) -> Result<Step<Wanted, Next>, Halt> {
        match (next, colors) {
            (Next::Filled(this), Ok(colors)) => {
                let Some(Object::Palette(held)) = state.objects.kind_mut(this) else { return Err(foreign()) };
                *held = colors;
                Ok(Step::Done(Answer::new(0)))
            }
            (Next::Filled(_), Err(refused)) => Ok(Step::Done(Answer::new(refused))),
            (Next::Forwarded, _) => Err(Halt::Broken(Broken::State("殻が答える呼び出しが戻った"))),
        }
    }
}
