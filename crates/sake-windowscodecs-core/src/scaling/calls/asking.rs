//! ゲストの作った源の上の大きさの変換を、源に尋ねながら初期化する。
//!
//! 全て Windows 実機 (guest/wicguestscale.golden・guest/wicshrunk.golden) で測った。F は GetPixelFormat、T は
//! QueryInterface(IWICBitmapSourceTransform)、U は QueryInterface(形式の変換の決定を尋ねるインターフェイス)、S は GetSize、
//! P は CopyPalette、Q は QueryInterface(IWICPlanarBitmapSourceTransform)。
//! - 初期化は T F U の後で源の参照を足し、0 の大きさと二度目の初期化を断る。次の F の後で大きすぎる大きさを、その次の F の後で
//!   知らない補間を断る。参照を足した後の失敗は、返してから答える。
//! - 8 ビットの青緑赤と灰色の形式はここで S Q。他の形式は S F S (索引なら P) Q。大きさは一度目の S で、形式は S の前の最後の F。
//! - 源が T に答えると、源とそのインターフェイスに参照を足し、頼まれた大きさを GetClosestSize に渡して F を聞く。どちらかが失敗すれば
//!   二つの参照を返して上の道に移る。0 の大きさと二度目の初期化を断り、答えの大きさが頼まれた大きさなら Q を尋ねて、そのまま写す物に
//!   なる。違えば答えの大きさを源の大きさとして上と同じに確かめ、S の代わりにその大きさを使う。

use std::rc::Rc;

use sake_image::{Format, Held, Interpolation, Scaler, Size};
use sake_num::guid;
use sake_save::Save;
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::{Next, State, Stepped, Supplied, Wanted};
use crate::answering::{Stop, foreign};
use crate::buffer::scaled;
use crate::cases::WindowscodecsCase;
use crate::foreign::{Direct, Links, Scaled};
use crate::format::format_of;
use crate::guestly::{alone, method, size_in};
use crate::object::Object;
use crate::refusal::{Refusal, code};
use crate::scaling::{State as Scaler_, interpolation, native, scaler_refused};

mod replies;
mod sizing;

pub(super) use replies::answered;
pub(super) use sizing::built;

/// IUnknown::QueryInterface の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown::AddRef の番号。
const ADD_REF: u32 = 1;
/// IUnknown::Release の番号。
const RELEASE: u32 = 2;
/// IWICBitmapSource::GetSize の番号。
const GET_SIZE: u32 = 3;
/// IWICBitmapSource::GetPixelFormat の番号。
const GET_PIXEL_FORMAT: u32 = 4;
/// IWICBitmapSource::CopyPalette の番号。
const COPY_PALETTE: u32 = 6;
/// IWICBitmapSourceTransform::GetClosestSize の番号。
const CLOSEST_SIZE: u32 = 4;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IWICPlanarBitmapSourceTransform。
const IID_PLANAR: [u8; 16] = guid(0x3AFF_9CCE_BE95_4303_B927_E7D1_6FF4_A613);
/// IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16_811B_6A43_4EC9_B713_3D5A_0C13_B940);
/// 形式の変換器が、変換を決めた後で源に尋ねるインターフェイス (CI の windows-2025 で IID を測った)。
const IID_CONVERTING: [u8; 16] = guid(0x7543_696A_BC8D_46B0_5F81_8D95_7289_72BE);

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 作る物。
    pub(super) this: u32,
    /// 源。
    pub(super) source: u32,
    /// 頼まれた大きさ。
    pub(super) target: Size,
    /// 頼まれた補間の語。
    pub(super) mode: u32,
    /// 源の写しのインターフェイス。源が答えなければ 0。0 でなければ、尋ねて受けた参照を初期化の終わりに返す。
    transform: u32,
    /// 写しのインターフェイスを使う道なら、その答えた大きさ。この道は、写しのインターフェイスの参照をもう一つ持つ。
    closest: Option<Size>,
    /// 源の参照を足したか。
    held: bool,
}

impl Start {
    /// 何も尋ねていない初期化。
    pub(super) const fn new(this: u32, source: u32, target: Size, mode: u32) -> Start {
        Start { this, source, target, mode, transform: 0, closest: None, held: false }
    }

    /// 初期化を断る前に返す参照を、返す順に。
    fn taken(self) -> Vec<u32> {
        let asked = (self.transform != 0).then_some(self.transform);
        let source = self.held.then_some(self.source);
        let attached = self.closest.map(|_| self.transform);
        [asked, source, attached].into_iter().flatten().collect()
    }
}

/// 形式を聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Known {
    start: Start,
    format: Format,
}

/// 大きさを聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Measured {
    known: Known,
    size: Size,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    palette: u32,
}

/// パレットの物を消した後で作る大きさの変換。
#[derive(Clone, Debug, Save)]
pub struct Built {
    measured: Measured,
    colors: Option<sake_image::Palette>,
}

/// 参照を返す呼び出しの残りと、終えたときの答え。
#[derive(Clone, Debug, Save)]
pub struct Releasing {
    rest: Vec<u32>,
    code: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Asked {
    /// T を尋ねた。
    Transform(Start),
    /// 一度目の形式を聞いた。
    First(Start),
    /// U を尋ねた。
    Converting(Start),
    /// 源に参照を足した。
    Held(Start),
    /// 二度目の形式を聞いた。
    Second(Start),
    /// 三度目の形式を聞いた。
    Third(Start),
    /// 一度目の大きさを聞いた。
    Size(Known),
    /// 形式をもう一度聞いた。
    Again(Measured),
    /// 大きさをもう一度聞いた。
    Resized(Measured),
    /// パレットの物を作った。
    Made(Measured),
    /// パレットを聞いた。
    Palette(Measured),
    /// Q を尋ねた。
    Planar(Measured),
    /// 写しのインターフェイスを答えた源に参照を足した。
    Found(Start),
    /// 写しのインターフェイスに参照を足した。
    Attached(Start),
    /// GetClosestSize を聞いた。
    Closest(Start),
    /// 大きさの後で形式を聞いた。
    Fitted(Start),
    /// 写しのインターフェイスの道をやめて、源の参照を返した。
    Leaving(Start),
    /// 写しのインターフェイスの参照を返した。
    Left(Start),
    /// そのまま写す物にする前に Q を尋ねた。
    Shrunk(Start),
    /// CMYK の色の変換を使い始めた。
    Converted(Box<(Start, Scaler)>),
    /// 参照を返している。
    Releasing(Releasing),
    /// パレットの物を消して、失敗の答えを返す。
    Refusing {
        /// 引数。
        start: Start,
        /// 答え。
        code: u32,
    },
}

const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// 源の `slot` 番目の方法を呼ぶ。`args` は this の後の引数。
fn call(state: &mut State<'_>, object: u32, slot: u32, args: impl IntoIterator<Item = Argument>, next: Asked) -> Stepped {
    let args = std::iter::once(Argument::Value(object)).chain(args).collect();
    Ok(Step::Ask(Wanted::Call(method(&mut state.guest, object, slot, args)?), Next::Asked(next)))
}

/// 源のインターフェイス `iid` を尋ねる。源が WIC の物なら、尋ねずに無いと答えたのと同じに進む。
fn queried(mut state: State<'_>, source: u32, iid: [u8; 16], next: Asked) -> Stepped {
    if state.objects.kind_ref(source).is_some() {
        return answered(state, next, Supplied::Returned(Returned { value: E_NOINTERFACE, blocks: Vec::new() }));
    }
    call(&mut state, source, QUERY_INTERFACE, [Argument::Block(iid.to_vec()), Argument::Block(vec![0; 4])], next)
}

/// 初期化を始める: 写しのインターフェイスを尋ねる。
pub(super) fn first(state: State<'_>, start: Start) -> Stepped {
    queried(state, start.source, IID_TRANSFORM, Asked::Transform(start))
}

fn formatted(state: &mut State<'_>, source: u32, next: Asked) -> Stepped {
    call(state, source, GET_PIXEL_FORMAT, [Argument::Block(vec![0; 16])], next)
}

fn sized(state: &mut State<'_>, source: u32, next: Asked) -> Stepped {
    call(state, source, GET_SIZE, [Argument::Block(vec![0; 4]), Argument::Block(vec![0; 4])], next)
}

/// 返す参照を順に返してから `code` を答える。
fn series(state: &mut State<'_>, mut rest: Vec<u32>, code: u32) -> Stepped {
    if rest.is_empty() {
        return Ok(Step::Done(Answer::new(code)));
    }
    let object = rest.remove(0);
    call(state, object, RELEASE, [], Asked::Releasing(Releasing { rest, code }))
}

/// 初期化を `code` で断る: 受けた参照を返してから答える。
fn abandoned(state: &mut State<'_>, start: Start, code: u32) -> Stepped {
    series(state, start.taken(), code)
}

/// 初期化の拒みは、受けた参照を返してから答える。
fn declined(state: &mut State<'_>, start: Start, refusal: Refusal) -> Stepped {
    abandoned(state, start, code(refusal))
}

/// 答えになる拒みは受けた参照を返してから答え、止まる訳はそのまま止まる。
fn given_up(state: &mut State<'_>, start: Start, stop: Stop) -> Stepped {
    match stop {
        Stop::Refused(refusal) => declined(state, start, refusal),
        Stop::Halted(halt) => Err(halt),
    }
}

/// 呼んだ方法の戻り。
fn returned(supplied: Supplied) -> Result<Returned, Halt> {
    if let Supplied::Returned(returned) = supplied { Ok(returned) } else { Err(foreign()) }
}

/// GetPixelFormat の答え。知らない形式は止まる。
fn format_in(returned: &Returned) -> Result<Format, Halt> {
    let guid = returned.blocks.first().and_then(|bytes| bytes.first_chunk()).ok_or_else(foreign)?;
    format_of(*guid).ok_or(Halt::Refused(WindowscodecsCase::UnmeasuredFormat.into()))
}

/// 補間の語 `mode` で形式 `format` を変換するときの答える形式。知らない補間は最近傍と数える。
fn answering(mode: u32, format: Format) -> Result<Format, Stop> {
    let mode = match interpolation(mode) {
        Ok(mode) => mode,
        // 受けない補間は、初期化が断る。
        Err(Refusal::InvalidArgument) => Interpolation::Nearest,
        Err(refusal) => return Err(refusal.into()),
    };
    Scaler::answering(mode, format).map_err(scaler_refused)
}

/// 初期化できる引数と物か。
fn initializable(state: &State<'_>, start: Start) -> Result<Option<Refusal>, Halt> {
    if start.target.width == 0 || start.target.height == 0 {
        return Ok(Some(Refusal::InvalidArgument));
    }
    let ready = matches!(state.objects.kind_ref(start.this).ok_or_else(foreign)?, Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::Scaler(Scaler_::Ready(_)));
    Ok(ready.then_some(Refusal::WrongState))
}

/// 知らない補間で断った物は、形式だけは答える。
fn keep_format(state: &mut State<'_>, this: u32, mode: u32, format: Format) -> Result<Option<Stop>, Halt> {
    match answering(mode, format) {
        Ok(answered) => {
            *state.objects.kind_mut(this).ok_or_else(foreign)? = Object::Scaler(Scaler_::Refused(answered));
            Ok(None)
        }
        Err(stop) => Ok(Some(stop)),
    }
}
