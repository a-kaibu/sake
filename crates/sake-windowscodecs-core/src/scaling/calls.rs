//! IWICBitmapScaler::Initialize。
//!
//! 全て Windows 実機 (guest/wicscaler.golden・guest/wicguestscale.golden・guest/wicshrunk.golden) で測った。
//! - 一度だけ初期化でき、断った初期化は何も残さない。知らない補間を断ったときだけは、答えるはずだった形式を GetPixelFormat が答える。
//! - 索引の源のパレットは初期化のときに写し、源の画素と解像度は後から読む。
//! - ゲストの作った源は尋ねながら初期化する ([`asking`])。

use std::rc::Rc;

use sake_image::{Container, Format, Held, Palette, Scaler, Shrink, Size};
use sake_save::Save;
use sake_winapi::args::{ComObject, EnumNumber, Span};
use sake_winapi::error::WinError;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::answering::{Stop, foreign, settled};
use crate::object::Object;
use crate::refusal::Refusal;
use crate::scaling::{Interpolation, Scaling, State as Scaler_, interpolation, scaler_refused};
use crate::source::{Outside, facts, looked_up, reads_guest, streamed};

mod asking;
#[cfg(test)]
mod tests;

pub use asking::{Known, Measured, Start};

/// 初期化の途中で殻に頼むこと。
#[derive(Debug)]
pub enum Wanted {
    /// ゲストの方法を呼ぶ。
    Call(Invoke),
    /// WIC の物の源のパレット。遅れて写すビットマップは先に写す。
    SourcePalette(u32),
    /// 空のパレットの物を作る。そのポインタを返す。
    NewPalette,
    /// パレットの物を消す。
    DropPalette(u32),
    /// CMYK の色の変換を使い始める。
    Inked,
}

/// [`Wanted`] の済み方。
#[derive(Debug)]
pub enum Supplied {
    /// 呼んだ方法の戻り。
    Returned(Returned),
    /// 源のパレット。持たなければ失敗の HRESULT。
    Palette(Result<Palette, u32>),
    /// 作った物のポインタ。
    Made(u32),
    /// 済んだ。
    Done,
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// ゲストの源に尋ねた。
    Asked(asking::Asked),
    /// WIC の物の源のパレットを聞いた。
    Colored(Start),
    /// 色の変換を使い始めた。
    Inked(Plan),
    /// パレットの物を消した。
    Dropped(asking::Built),
}

/// 色の変換を使い始めた後で作る大きさの変換。
#[derive(Clone, Debug, Save)]
pub struct Plan {
    this: u32,
    source: u32,
    target: Size,
    mode: u32,
    format: Format,
    palette: Option<Palette>,
    size: Size,
}

pub use crate::guestly::Lent as State;

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 拒みの答え。
fn refused(refusal: Refusal) -> Stepped {
    Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?))
}

/// 途中の止まり方の答え。
fn stopped(stop: Stop) -> Stepped {
    Ok(Step::Done(settled(Err(stop))?))
}

/// WIC の物の源の上の初期化。
fn begin(state: &mut State<'_>, start: Start) -> Stepped {
    let ready = match state.objects.kind_ref(start.this) {
        Some(Object::Scaler(state)) => state.ready().is_ok(),
        Some(Object::GuestScaler(_) | Object::GuestDirectScaler(_)) => true,
        _ => return Err(foreign()),
    };
    if start.source == 0 {
        return refused(Refusal::InvalidArgument);
    }
    let facts = match looked_up(state.objects, state.listed, start.source) {
        Ok(facts) => facts,
        Err(Outside { stop, first }) => {
            let answer = settled(Err(stop))?;
            return Ok(Step::Done(if first { Answer::fail(WinError::SUCCESS, answer.value) } else { answer }));
        }
    };
    if start.target.width == 0 || start.target.height == 0 {
        return refused(Refusal::InvalidArgument);
    }
    if ready {
        return refused(Refusal::WrongState);
    }
    if let Err(refusal) = crate::buffer::scaled(facts.format.bits(), start.target) {
        return refused(refusal);
    }
    if matches!(facts.format, Format::Index(_)) {
        return Ok(Step::Ask(Wanted::SourcePalette(start.source), Next::Colored(start)));
    }
    planned(state, start, None)
}

/// 源のパレットまで分かった後。
fn planned(state: &mut State<'_>, start: Start, palette: Option<Palette>) -> Stepped {
    let facts = facts(state.objects, start.source).map_err(|unread| match Stop::from(unread) {
        Stop::Halted(halt) => halt,
        Stop::Refused(_) => foreign(),
    })?;
    let plan = Plan { this: start.this, source: start.source, target: start.target, mode: start.mode, format: facts.format, palette, size: facts.size };
    if facts.format == Format::Cmyk32 {
        return Ok(Step::Ask(Wanted::Inked, Next::Inked(plan)));
    }
    scaled_by(state, &plan)
}

/// 計算を作って、大きさの変換を初期化する。
fn scaled_by(state: &mut State<'_>, plan: &Plan) -> Stepped {
    let decoded = match state.objects.kind_ref(plan.source) {
        Some(Object::Decoder(decoding)) => Some(decoding.file.container),
        _ => None,
    };
    let mode = interpolation(plan.mode);
    let shrink = if decoded == Some(Container::Jpeg) && mode != Ok(Interpolation::HighQualityCubic) { Shrink::closest(plan.size, plan.target) } else { Shrink::Whole };
    let direct = matches!(decoded, Some(Container::Jpeg | Container::Png)) && shrink.size(plan.size) == plan.target;
    let known = match mode {
        Ok(known) => known,
        // 受けない補間は、下で断る。
        Err(Refusal::InvalidArgument) => Interpolation::Nearest,
        Err(refusal) => return refused(refusal),
    };
    let scaler = match Scaler::new(known, plan.format, plan.palette.as_ref(), shrink.size(plan.size), plan.target) {
        Ok(scaler) => scaler,
        Err(why) => return stopped(scaler_refused(why)),
    };
    if let Err(refusal) = mode {
        *state.objects.kind_mut(plan.this).ok_or_else(foreign)? = Object::Scaler(Scaler_::Refused(scaler.format()));
        return refused(refusal);
    }
    let kind = state.objects.kind_ref(plan.source).ok_or_else(foreign)?.kind();
    let scaling = Scaling { source: plan.source, kind, converts: scaler.format() != plan.format, shrink, scaler: Rc::new(scaler), direct, held: Held::default() };
    for held in scaling.holds() {
        state.objects.add_ref(held, foreign())?;
    }
    *state.objects.kind_mut(plan.this).ok_or_else(foreign)? = Object::Scaler(Scaler_::Ready(scaling));
    Ok(Step::Done(Answer::new(0)))
}

/// IWICBitmapScaler::Initialize。
pub struct InitializeScaler;

impl Operation for InitializeScaler {
    type Args = (ComObject, ComObject, Span, Span, EnumNumber);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 大きさの変換でない物と、WIC の物でない源は `NotWicObject` で、扱わない変換は `FloatScaler`・`HugeScaler` で止まる
    /// - 後: 源の NULL は E_INVALIDARG、初期化していない源はその源の答え (大きさの変換なら WINCODEC_ERR_COMPONENTNOTFOUND)、0 の大きさは E_INVALIDARG、初期化した後は WINCODEC_ERR_WRONGSTATE、大きすぎれば桁あふれ、パレットの無い索引の源は WINCODEC_ERR_PALETTEUNAVAILABLE、知らない補間は E_INVALIDARG の順に断る。他は源の参照を持って S_OK。ゲストの作った源は尋ねながら初期化する @test(sake::guests wicscaler::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake_windowscodecs_core::scaling::calls::tests::a_guest_source_is_asked_until_it_is_scaled)
    fn start(mut state: State<'_>, (this, under, width, height, mode): Self::Args) -> Stepped {
        let target = Size { width: width.0, height: height.0 };
        let start = Start::new(this.0, under.0, target, mode.0);
        let guest_source = under.0 != 0 && (state.objects.kind_ref(under.0).is_none() || reads_guest(state.objects, under.0));
        // ゲームの流れの JPEG の絵は、Windows が変換の入口で縮めて解読するので、絵を読む物として扱い、写すときに流れを読む。
        if !guest_source || streamed(state.objects, under.0) == Some(Container::Jpeg) {
            return begin(&mut state, start);
        }
        if !matches!(state.objects.kind_ref(this.0), Some(Object::Scaler(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_))) {
            return Err(foreign());
        }
        asking::first(state, start)
    }

    /// # 契約
    /// - 拒む: 源の表を読めなければ access violation
    /// - 後: 次の頼みか、始めの方法の答え @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake_windowscodecs_core::scaling::calls::tests::a_guest_source_is_asked_until_it_is_scaled)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Asked(asked), supplied) => asking::answered(state, asked, supplied),
            (Next::Colored(start), Supplied::Palette(Ok(palette))) => {
                if palette.colors().is_empty() {
                    return refused(Refusal::PaletteUnavailable);
                }
                planned(&mut state, start, Some(palette))
            }
            (Next::Colored(_), Supplied::Palette(Err(answer))) => Ok(Step::Done(Answer::new(answer))),
            (Next::Inked(plan), Supplied::Done) => scaled_by(&mut state, &plan),
            (Next::Dropped(built), Supplied::Done) => asking::built(state, built),
            _ => Err(foreign()),
        }
    }
}
