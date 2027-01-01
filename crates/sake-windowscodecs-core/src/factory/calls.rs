//! 引数を取らずに物を一つ作る、工場の方法。物の区画を作るのは殻で、[`NewObject`] で頼む。

use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::guestly::pointed;
use crate::answering::{Stop, foreign, settled};
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 作る物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 空のパレット。
    Palette,
    /// 初期化の前の画素の形式の変換器。
    Converter,
    /// 初期化の前の大きさの変換器。
    Scaler,
    /// 初期化の前の切り取り。
    Clipper,
    /// 初期化の前の回転と反転。
    Turner,
    /// 初期化の前の流れ。
    Stream,
    /// 空の色のコンテキスト。
    ColorContext,
}

/// 参照 1 の `kind` の物を作り、そのポインタを返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewObject {
    /// 作る物。
    pub kind: Kind,
}

impl Ask for NewObject {
    type Reply = u32;
}

/// 物を作った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// ポインタの出力先。
    out: WordOut,
}

/// 工場の物を番地で引く。
pub trait Factories {
    /// 番地 `at` が工場か。
    fn is_factory(&self, at: u32) -> bool;
}

/// 工場の方法の借りる状態。
pub struct State<'a> {
    /// 工場の物。
    pub factories: &'a dyn Factories,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

fn start(state: &State<'_>, kind: Kind, (this, out): (ComObject, WordOut)) -> Result<Step<NewObject, Made>, Halt> {
    if !state.factories.is_factory(this.0) {
        return Err(foreign());
    }
    if out.at().get() == 0 {
        return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?));
    }
    Ok(Step::Ask(NewObject { kind }, Made { out }))
}

fn resume(state: &mut State<'_>, made: Made, address: u32) -> Result<Step<NewObject, Made>, Halt> {
    pointed(&mut state.guest, made.out, address)?;
    Ok(Step::Done(Answer::new(0)))
}

macro_rules! creations {
    ($($(#[$doc:meta])* $name:ident => $kind:ident;)*) => {
        $(
            $(#[$doc])*
            pub struct $name;

            impl Operation for $name {
                type Args = (ComObject, WordOut);
                type State<'a> = State<'a>;
                type Ask = NewObject;
                type Next = Made;

                fn start(state: State<'_>, args: Self::Args) -> Result<Step<NewObject, Made>, Halt> {
                    start(&state, Kind::$kind, args)
                }

                fn resume(mut state: State<'_>, made: Made, address: u32) -> Result<Step<NewObject, Made>, Halt> {
                    resume(&mut state, made, address)
                }
            }
        )*
    };
}

creations! {
    /// IWICImagingFactory::CreatePalette。
    CreatePalette => Palette;
    /// IWICImagingFactory::CreateColorContext。
    CreateColorContext => ColorContext;
    /// IWICImagingFactory::CreateFormatConverter。
    CreateFormatConverter => Converter;
    /// IWICImagingFactory::CreateBitmapScaler。
    CreateBitmapScaler => Scaler;
    /// IWICImagingFactory::CreateBitmapClipper。
    CreateBitmapClipper => Clipper;
    /// IWICImagingFactory::CreateBitmapFlipRotator。
    CreateBitmapFlipRotator => Turner;
    /// IWICImagingFactory::CreateStream。
    CreateStream => Stream;
}
