//! ゲストの作った源の上の大きさの変換 (IWICBitmapScaler)。
//!
//! 全て Windows 実機 (guest/wicguestscale.golden) で測った。F は GetPixelFormat、T は QueryInterface(IWICBitmapSourceTransform)、
//! U は QueryInterface([`IID_CONVERTING`])、S は GetSize、P は CopyPalette、Q は QueryInterface(IWICPlanarBitmapSourceTransform)。
//! - 初期化は T F U の後で源の参照を足し、0 の大きさと二度目の初期化を断る。次の F の後で大きすぎる大きさを、その次の F の後で
//!   知らない補間を断る。参照を足した後の失敗は、返してから答える。
//! - 8 ビットの青緑赤と灰色の形式はここで S Q。他の形式は S F S (索引なら P) Q。大きさは一度目の S で、形式は S の前の最後の F。
//! - CopyPixels は源を一行ずつ読む。行の幅と大きさは、8 ビットの青緑赤と灰色の形式は読む左端から源の右端まで、他は源の一行を 4 の
//!   倍数にしたもの。途中で断られたら、作り終えた出力の行だけを書く。初めの行で断られた後は何も使い回さない。
//! - 二行目より後で断られた後に Windows が残す行は補間ごとに違い、測れていないので、次の CopyPixels は止まる。
//! - GetResolution は出力先をそのまま源に渡す。CopyPalette は PALETTEUNAVAILABLE。
//! - 源が T に答えると (guest/wicshrunk.golden)、源とそのインターフェイスに参照を足し、頼まれた大きさを GetClosestSize に渡して
//!   F を聞く。どちらかが失敗すれば二つの参照を返して上の道に移る。0 の大きさと二度目の初期化を断り、答えの大きさが頼まれた
//!   大きさなら Q を尋ねて、そのまま写す物 ([`super::direct`]) になる。違えば答えの大きさを源の大きさとして上と同じに確かめ、S の代わりに
//!   その大きさを使う。写しは行ごとに F を聞いて、そのインターフェイスの CopyPixels で読む。

use sake_windowscodecs_core::grid::{Grid, to_right};
use std::rc::Rc;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{self, Method};
use sake::win::state;
use sake_image::{Format, Held, Interpolation, Palette, Rect, ScaleRefused, Scaler, Size};
use sake_save::Save;

use super::create::dropped;
use super::direct::{Direct, TURNED_COPY};
use super::{ADD_REF, COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, IID_CONVERTING, IID_PLANAR, IID_TRANSFORM, RELEASE};
use super::{alone, asked, failed, format_in, queried, rect_bytes, size_in, sized};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::loads::inked;
use crate::objects::{Halt, Object, made, object, object_mut, palette_at, read_many};
use crate::scaler::{State, interpolation, scaler_case};
use crate::source::{Buffer, pasted, row_len, words_at};
use sake_windowscodecs_core::buffer::{aligned, scaled};
use sake_windowscodecs_core::rect::clipped;
use sake_windowscodecs_core::refusal::Refusal;

/// 初期化で呼んでいる方法の名前。
const API: &str = "IWICBitmapScaler::Initialize";
/// IWICBitmapSourceTransform::GetClosestSize。
const CLOSEST_SIZE: u32 = 4;
/// 写しで呼んでいる方法の名前。
const COPY: &str = "IWICBitmapSource::CopyPixels";

/// ゲストの作った源の上の、初期化した大きさの変換。
#[derive(Debug, Save)]
pub struct Scaled {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    pub(super) source: u32,
    /// 計算。
    #[save(2)]
    scaler: Rc<Scaler>,
    /// 前の CopyPixels から残る源の行。
    #[save(3)]
    held: Held,
    /// 源が行の途中で断ったか。そのあと Windows の残す行は測れていないので、次の写しは止まる。
    #[save(4)]
    broken: bool,
    /// 行を読む、源の写しのインターフェイス (参照を一つ持つ)。源の CopyPixels を読むなら 0。
    #[save(5, absent = 0)]
    transform: u32,
}

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 作る物。
    #[save(1)]
    this: u32,
    /// 源。
    #[save(2)]
    source: u32,
    /// 頼まれた大きさ。
    #[save(3)]
    target: Size,
    /// 頼まれた補間の語。
    #[save(4)]
    mode: u32,
    /// 源の写しのインターフェイス。源が答えなければ 0。0 でなければ、尋ねて受けた参照を初期化の終わりに返す。
    #[save(5, absent = 0)]
    transform: u32,
    /// 写しのインターフェイスを使う道なら、その答えた大きさ。この道は、写しのインターフェイスの参照をもう一つ持つ。
    #[save(6, absent = None)]
    closest: Option<Size>,
    /// 源の参照を足したか (古い保存の続きは、足していないので終わりに足す)。
    #[save(7, absent = false)]
    held: bool,
}

impl Start {
    /// 初期化を `code` で断る前に返す参照を、返す順に。
    ///
    /// # 契約
    /// - 後: 尋ねて受けた写しのインターフェイス、足した源、足した写しのインターフェイスの順 @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (並べるだけ)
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
    /// 引数。
    #[save(1)]
    start: Start,
    /// 源の形式。
    #[save(2)]
    format: Format,
}

/// 大きさを聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Measured {
    /// 形式まで。
    #[save(1)]
    known: Known,
    /// 源の大きさ。
    #[save(2)]
    size: Size,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    #[save(3)]
    palette: u32,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 大きさの変換。
    #[save(1)]
    this: u32,
    /// 写す矩形の語。
    #[save(2)]
    words: [i32; 4],
    /// 呼んだ側の置き場。
    #[save(3)]
    out: u32,
    /// 呼んだ側の行の幅。
    #[save(4)]
    stride: u32,
    /// 源の行を読むブロック。
    #[save(5)]
    block: u32,
    /// 読んだ行の数。
    #[save(6)]
    done: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// [`IID_TRANSFORM`] を尋ねた。
    #[save(1)]
    Transform(#[save(1)] Start),
    /// 一度目の形式を聞いた。
    #[save(2)]
    First(#[save(1)] Start),
    /// [`IID_CONVERTING`] を尋ねた。
    #[save(3)]
    Converting(#[save(1)] Start),
    /// 二度目の形式を聞いた。
    #[save(4)]
    Second(#[save(1)] Start),
    /// 三度目の形式を聞いた。
    #[save(5)]
    Third(#[save(1)] Start),
    /// 一度目の大きさを聞いた。
    #[save(6)]
    Size(#[save(1)] Known),
    /// 形式をもう一度聞いた。
    #[save(7)]
    Again(#[save(1)] Measured),
    /// 大きさをもう一度聞いた。
    #[save(8)]
    Resized(#[save(1)] Measured),
    /// パレットを聞いた。
    #[save(9)]
    Palette(#[save(1)] Measured),
    /// [`IID_PLANAR`] を尋ねた。
    #[save(10)]
    Planar(#[save(1)] Measured),
    /// 源の行を読んだ。
    #[save(11)]
    Read(#[save(1)] Reading),
    /// [`IID_CONVERTING`] の後で源に参照を足した。
    #[save(12)]
    Held(#[save(1)] Start),
    /// 写しのインターフェイスを答えた源に参照を足した。
    #[save(13)]
    Found(#[save(1)] Start),
    /// 写しのインターフェイスに参照を足した。
    #[save(14)]
    Attached(#[save(1)] Start),
    /// GetClosestSize を聞いた。
    #[save(15)]
    Closest(#[save(1)] Start),
    /// 大きさの後で形式を聞いた。
    #[save(16)]
    Fitted(#[save(1)] Start),
    /// 写しのインターフェイスの道をやめて、源の参照を返した。
    #[save(17)]
    Leaving(#[save(1)] Start),
    /// 写しのインターフェイスの参照を返した。
    #[save(18)]
    Left(#[save(1)] Start),
    /// 行を読む前に形式を聞いた。
    #[save(19)]
    Line(#[save(1)] Reading),
    /// 写しのインターフェイスに任せる物にする前に、[`IID_PLANAR`] を尋ねた。
    #[save(20)]
    Shrunk(#[save(1)] Start),
}

/// 源の一行を聞く幅が、読む左端から源の右端までの形式か。
///
/// # 契約
/// - 後: 8 ビットの青緑赤の形式と灰色 @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
const fn native(format: Format) -> bool {
    matches!(format, Format::Gray8 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32)
}

/// 初期化を始める。
///
/// # 契約
/// - 前: `this` は大きさの変換、`source` はゲストの作った源 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, target: Size, mode: u32) -> Result<Reply, Halt> {
    if !matches!(object(ctx, API, this)?, Object::Scaler(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_)) {
        return Err(unsupported(API, WindowscodecsCase::NotWicObject).into());
    }
    let start = Start { this, source, target, mode, transform: 0, closest: None, held: false };
    queried(ctx, source, IID_TRANSFORM, super::Step::Scale(Step::Transform(start)))
}

/// GetPixelFormat を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Scale(step))
}

/// Q を尋ねる。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn planar(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    queried(ctx, measured.known.start.source, IID_PLANAR, super::Step::Scale(Step::Planar(measured)))
}

/// 源を呼んで戻った続き。初期化の途中の拒みは、受けた参照を返してから答える。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。ほかは初期化と写しの拒み
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
///
/// 篩型で絞らない: ゲストの答えはどの値でも
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Read(reading) => read_back(ctx, reading, result),
        Step::Line(reading) => {
            if failed(result) {
                return finished(ctx, reading, result);
            }
            turned_line(ctx, reading, contents)
        }
        Step::Transform(start) => {
            if failed(result) {
                return formatted(ctx, start.source, Step::First(start));
            }
            let out = contents.get(1).and_then(|bytes| bytes.first_chunk()).ok_or(state("QueryInterface に渡した場所"))?;
            let start = Start { transform: u32::from_le_bytes(*out), held: true, ..start };
            called(ctx, start.source, ADD_REF, Step::Found(start))
        }
        Step::Found(start) => called(ctx, start.transform, ADD_REF, Step::Attached(start)),
        Step::Attached(start) => {
            let args = vec![Arg::Block(start.target.width.to_le_bytes().to_vec()), Arg::Block(start.target.height.to_le_bytes().to_vec())];
            asked(ctx, start.transform, CLOSEST_SIZE, args, super::Step::Scale(Step::Closest(start)))
        }
        Step::Closest(start) => {
            if failed(result) {
                return called(ctx, start.source, RELEASE, Step::Leaving(start));
            }
            let start = Start { closest: Some(size_in(contents)?), ..start };
            formatted(ctx, start.source, Step::Fitted(start))
        }
        Step::Leaving(start) => called(ctx, start.transform, RELEASE, Step::Left(start)),
        Step::Left(start) => formatted(ctx, start.source, Step::First(Start { closest: None, held: false, ..start })),
        Step::Fitted(start) if failed(result) => called(ctx, start.source, RELEASE, Step::Leaving(start)),
        Step::Fitted(start)
        | Step::First(start)
        | Step::Converting(start)
        | Step::Held(start)
        | Step::Second(start)
        | Step::Third(start)
        | Step::Shrunk(start) => settled(ctx, start, |ctx| asking(ctx, step, result, contents)),
        Step::Size(known) | Step::Again(Measured { known, .. }) | Step::Resized(Measured { known, .. }) | Step::Palette(Measured { known, .. }) | Step::Planar(Measured { known, .. }) => {
            settled(ctx, known.start, |ctx| asking(ctx, step, result, contents))
        }
    }
}

/// 初期化の一歩 `next` を行い、HRESULT で断るなら `start` の受けた参照を返してから断る。
///
/// # 契約
/// - 拒む: `next` の拒むもののうち、HRESULT でないもの
/// - 後: `next` の答え。拒みは [`abandoned`] @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `next` の通り
///
/// 篩型で絞らない: どの値でも
fn settled(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start, next: impl FnOnce(&mut Ctx<'_, '_, Windowscodecs>) -> Result<Reply, Halt>) -> Result<Reply, Halt> {
    match next(ctx) {
        Err(Halt::Answer(Reply::Return(code))) => abandoned(ctx, start, code),
        reply @ (Ok(_) | Err(_)) => reply,
    }
}

/// 初期化を `code` で断る: 受けた参照を返してから答える。
///
/// # 契約
/// - 拒む: スレッドが無ければ `End`
/// - 後: [`Start::taken`] の順の Release の後で `code` @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しの並びを作るために借りる
///
/// 篩型で絞らない: どの値でも
fn abandoned(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start, code: u32) -> Result<Reply, Halt> {
    Ok(series::methods(ctx, start.taken().into_iter().map(Method::release).collect(), code)?)
}

/// `object` の引数の無い方法 `slot` を呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation
/// - 後: 方法の呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn called(ctx: &mut Ctx<'_, '_, Windowscodecs>, object: u32, slot: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, object, slot, Vec::new(), super::Step::Scale(step))
}

/// 初期化の問いの答え。
///
/// # 契約
/// - 拒む: 源の答えの失敗と初期化の拒みは HRESULT
/// - 後: 次の呼び出しか S_OK @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を書き換えた後で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn asking(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Fitted(start) => {
            initializable(ctx, start)?;
            if start.closest == Some(start.target) {
                return queried(ctx, start.source, IID_PLANAR, super::Step::Scale(Step::Shrunk(start)));
            }
            formatted(ctx, start.source, Step::Second(start))
        }
        Step::Shrunk(start) => {
            alone(API, result)?;
            fitted(ctx, start)
        }
        Step::First(start) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            queried(ctx, start.source, IID_CONVERTING, super::Step::Scale(Step::Converting(start)))
        }
        Step::Converting(start) => {
            alone(API, result)?;
            called(ctx, start.source, ADD_REF, Step::Held(Start { held: true, ..start }))
        }
        Step::Held(start) => {
            initializable(ctx, start)?;
            formatted(ctx, start.source, Step::Second(start))
        }
        Step::Second(start) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            scaled(format_in(API, contents)?.bits(), start.target)?;
            formatted(ctx, start.source, Step::Third(start))
        }
        Step::Third(start) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            let format = format_in(API, contents)?;
            if let Err(refused) = interpolation(start.mode) {
                let answered = answering(start.mode, format)?;
                *object_mut(ctx, API, start.this)? = Object::Scaler(State::Refused(answered));
                return Err(refused.into());
            }
            let known = Known { start, format };
            match start.closest {
                Some(size) => sizing(ctx, Measured { known, size, palette: 0 }),
                None => sized(ctx, start.source, super::Step::Scale(Step::Size(known))),
            }
        }
        Step::Size(known) => {
            if failed(result) {
                // 初めの大きさで断られた物は、索引の形式でなければ、知らない補間を断ったときと同じく形式だけは答える。
                if !matches!(known.format, Format::Index(_)) {
                    let answered = answering(known.start.mode, known.format)?;
                    *object_mut(ctx, API, known.start.this)? = Object::Scaler(State::Refused(answered));
                }
                return Err(Halt::Answer(Reply::Return(result)));
            }
            sizing(ctx, Measured { known, size: size_in(contents)?, palette: 0 })
        }
        Step::Again(measured) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            if measured.known.start.closest.is_some() {
                return colored(ctx, measured);
            }
            sized(ctx, measured.known.start.source, super::Step::Scale(Step::Resized(measured)))
        }
        Step::Resized(measured) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            colored(ctx, measured)
        }
        Step::Palette(measured) => {
            if failed(result) {
                dropped(ctx, measured.palette)?;
                return Err(Halt::Answer(Reply::Return(result)));
            }
            planar(ctx, measured)
        }
        Step::Planar(measured) => {
            alone(API, result)?;
            ready(ctx, measured)
        }
        Step::Transform(_) | Step::Found(_) | Step::Attached(_) | Step::Closest(_) | Step::Leaving(_) | Step::Left(_) | Step::Read(_) | Step::Line(_) => Err(state("大きさの変換の初期化の段").into()),
    }
}

/// 初期化できる引数と物か。
///
/// # 契約
/// - 拒む: 0 の大きさは E_INVALIDARG、初期化した物は WINCODEC_ERR_WRONGSTATE
/// - 後: 何も変えない @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (拒む)
fn initializable(ctx: &Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<(), Halt> {
    if start.target.width == 0 || start.target.height == 0 {
        return Err(Refusal::InvalidArgument.into());
    }
    if matches!(object(ctx, API, start.this)?, Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::Scaler(State::Ready(_))) {
        return Err(Refusal::WrongState.into());
    }
    Ok(())
}

/// 写しのインターフェイスが頼まれた大きさを答えた: そのまま写す物になる。
///
/// # 契約
/// - 拒む: スレッドが無ければ `End`
/// - 後: 尋ねて受けた参照を返して S_OK。源と写しのインターフェイスの参照は物が持つ @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を書き換えた後で止まる
///
/// 篩型で絞らない: どの値でも
fn fitted(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<Reply, Halt> {
    let direct = Direct::fitted(start.source, start.transform, start.target);
    *object_mut(ctx, API, start.this)? = Object::GuestDirectScaler(direct);
    Ok(series::methods(ctx, vec![Method::release(start.transform)], S_OK)?)
}

/// 源の大きさが分かった後の問い。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation
/// - 後: GetPixelFormat か QueryInterface の呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: どの値でも
fn sizing(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    if native(measured.known.format) {
        return planar(ctx, measured);
    }
    formatted(ctx, measured.known.start.source, Step::Again(measured))
}

/// 索引の形式ならパレットを聞き、そうでなければ Q を尋ねる。
///
/// # 契約
/// - 拒む: 物を作れないか、表を読めなければ止まる
/// - 後: CopyPalette か QueryInterface の呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作る途中で止まる
///
/// 篩型で絞らない: どの値でも
fn colored(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    if !matches!(measured.known.format, Format::Index(_)) {
        return planar(ctx, measured);
    }
    let palette = made(ctx, Object::Palette(Palette::default()))?;
    let step = Step::Palette(Measured { palette, ..measured });
    asked(ctx, measured.known.start.source, COPY_PALETTE, vec![Arg::Value(palette)], super::Step::Scale(step))
}

/// 補間の語 `mode` で形式 `format` を変換するときの答える形式。知らない補間は最近傍と数える。
///
/// # 契約
/// - 拒む: 扱わない変換は `FloatScaler` で止まる
/// - 後: 答える形式 @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
fn answering(mode: u32, format: Format) -> Result<Format, Halt> {
    let mode = match interpolation(mode) {
        Ok(mode) => mode,
        // 受けない補間は、初期化が断る。
        Err(Refusal::InvalidArgument) => Interpolation::Nearest,
        Err(refusal) => return Err(refusal.into()),
    };
    Scaler::answering(mode, format).map_err(|refused| scaler_case(API, refused))
}

/// 聞き終えたもので大きさの変換を作り、源の参照を持つ。
///
/// # 契約
/// - 拒む: パレットの色が無ければ `PaletteUnavailable`、扱わない変換は `FloatScaler`・`HugeScaler` で止まる
/// - 後: 大きさの変換は初期化し、尋ねて受けた写しのインターフェイスを返して S_OK @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を書き換えた後で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn ready(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    let Measured { known: Known { start, format }, size, palette } = measured;
    let colors = if palette == 0 { None } else { Some(palette_at(ctx, API, palette)?) };
    dropped(ctx, palette)?;
    if colors.as_ref().is_some_and(|colors| colors.colors().is_empty()) {
        return Err(Refusal::PaletteUnavailable.into());
    }
    let mode = interpolation(start.mode)?;
    let scaler = Scaler::new(mode, format, colors.as_ref(), size, start.target).map_err(|refused: ScaleRefused| scaler_case(API, refused))?;
    if format == Format::Cmyk32 {
        inked(ctx)?;
    }
    let transform = if start.closest.is_some() { start.transform } else { 0 };
    *object_mut(ctx, API, start.this)? = Object::GuestScaler(Scaled { source: start.source, scaler: Rc::new(scaler), held: Held::default(), broken: false, transform });
    let mut methods = Vec::new();
    if start.transform != 0 {
        methods.push(Method::release(start.transform));
    }
    if !start.held {
        methods.push(Method::add_ref(start.source));
    }
    Ok(series::methods(ctx, methods, S_OK)?)
}

/// 物を消すときに参照を返すポインタを、返す順に。
///
/// # 契約
/// - 後: 源、持っていれば写しのインターフェイス @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 物はどれでも (写すだけ)
pub(super) fn held(scaled: &Scaled) -> Vec<u32> {
    let transform = (scaled.transform != 0).then_some(scaled.transform);
    core::iter::once(scaled.source).chain(transform).collect()
}

/// 大きさと形式。
///
/// # 契約
/// - 後: 頼まれた大きさと、答える形式 @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 物はどれでも (写すだけ)
pub(super) fn shown(scaled: &Scaled) -> (Size, Format) {
    (scaled.scaler.size(), scaled.scaler.format())
}

/// CopyPixels を始める: 引数を確かめ、読む行があれば一行目を読む。
///
/// # 契約
/// - 拒む: 出力先の NULL と絵からはみ出す矩形は E_INVALIDARG、行の幅と大きさの足りない置き場は [`Buffer::holds`] の答え、矩形を読めなければ access violation
/// - 後: 源の CopyPixels の呼び出しか、読まずに作った画素 @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読みの置き場を取る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, buffer: Buffer, out: u32) -> Result<Reply, Halt> {
    let Object::GuestScaler(scaled) = object(ctx, COPY, this)? else { return Err(state("大きさの変換").into()) };
    if scaled.broken {
        return Err(unsupported(COPY, WindowscodecsCase::BrokenScaler).into());
    }
    let (size, format) = shown(scaled);
    crate::objects::given(Va::new(out))?;
    let words = words_at(ctx, rect, size)?;
    let shown = clipped(words, size)?;
    buffer.holds(format, shown.size)?;
    let reading = Reading { this, words, out, stride: buffer.stride, block: 0, done: 0 };
    next(ctx, reading)
}

/// 次に読む源の行と、その読み方。
struct Row {
    /// 計算。
    scaler: Rc<Scaler>,
    /// 源。
    source: u32,
    /// 源の写しのインターフェイス (無ければ 0)。
    transform: u32,
    /// 読む矩形。
    at: Rect,
    /// 聞く行の幅 (大きさも同じ)。
    len: u32,
    /// 読みの置き場の行の間隔。
    step: u32,
    /// この写しで読む行の数。
    count: usize,
}

/// `reading` で次に読む行。読み終えていれば `None`。
///
/// # 契約
/// - 拒む: 大きさの変換でなければ `Internal`、大きすぎる行は桁あふれ
/// - 後: 何も変えない @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行の番号はどの値でも (無ければ `None`)
fn row(ctx: &Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<Option<Row>, Halt> {
    let Object::GuestScaler(scaled) = object(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    let (scaler, source, transform) = (Rc::clone(&scaled.scaler), scaled.source, scaled.transform);
    let rect = clipped(reading.words, scaler.size())?;
    let part = scaler.part(rect, &scaled.held).ok_or(Refusal::InvalidArgument)?;
    let reads = part.reads();
    let Some(at) = usize::try_from(reading.done).ok().and_then(|done| reads.get(done)).copied() else { return Ok(None) };
    let (len, step) = span(&scaler, at)?;
    let count = reads.len();
    drop(part);
    Ok(Some(Row { scaler, source, transform, at, len, step, count }))
}

/// 次に読む行を読むか、読み終えていれば画素を作る。
///
/// # 契約
/// - 拒む: 読みの置き場が大きすぎれば桁あふれ、取れなければ `OutOfMemory`
/// - 後: 源の CopyPixels の呼び出しか、S_OK @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading) -> Result<Reply, Halt> {
    let Some(Row { source, transform, at, len, step, count, .. }) = row(ctx, reading)? else { return finished(ctx, reading, S_OK) };
    let block = if reading.block == 0 {
        let count = u32::try_from(count).map_err(|_| Refusal::ValueOverflow)?;
        let bytes = Grid { at: 0, stride: step }.size(count).ok_or(Refusal::ValueOverflow)?;
        ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?
    } else {
        reading.block
    };
    let reading = Reading { block, ..reading };
    if transform != 0 {
        return formatted(ctx, source, Step::Line(reading));
    }
    let line = Grid { at: block, stride: step }.row(reading.done);
    let args = vec![Arg::Block(rect_bytes([at.x, at.y, at.size.width, at.size.height])), Arg::Value(len), Arg::Value(len), Arg::Value(line)];
    asked(ctx, source, COPY_PIXELS, args, super::Step::Scale(Step::Read(reading)))
}

/// 源の行の矩形 `at` を聞く行の幅 (大きさも同じ) と、読みの置き場の行の間隔。
///
/// # 契約
/// - 拒む: 大きすぎれば桁あふれ
/// - 後: 8 ビットの青緑赤と灰色は左端から源の右端まで、他は源の一行を 4 の倍数にしたもの @test(sake::guests wicguestscale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 矩形はどの値でも (拒む)
fn span(scaler: &Scaler, at: Rect) -> Result<(u32, u32), Halt> {
    let from = scaler.source_size();
    let format = scaler.source_format();
    let step = aligned(format.row_bytes(from.width))?;
    if !native(format) {
        return Ok((step, step));
    }
    let len = u32::try_from(row_len(format, to_right(from, at))?).map_err(|_| Refusal::ValueOverflow)?;
    Ok((len, step))
}

/// 形式を聞いた後で、写しのインターフェイスの CopyPixels で一行を読む。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation
/// - 後: 呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn turned_line(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let Some(Row { scaler, transform, at, len, step, .. }) = row(ctx, reading)? else { return Err(state("大きさの変換の行").into()) };
    let line = Grid { at: reading.block, stride: step }.row(reading.done);
    let Some(format) = contents.first() else { return Err(state("GetPixelFormat に渡した場所").into()) };
    let from = scaler.source_size();
    let args = vec![
        Arg::Block(rect_bytes([at.x, at.y, at.size.width, at.size.height])),
        Arg::Value(from.width),
        Arg::Value(from.height),
        Arg::Block(format.clone()),
        Arg::Value(0),
        Arg::Value(len),
        Arg::Value(len),
        Arg::Value(line),
    ];
    asked(ctx, transform, TURNED_COPY, args, super::Step::Scale(Step::Read(reading)))
}

/// 一行を読んで戻った続き。
///
/// # 契約
/// - 後: 失敗の答えはそのまま返し、読めた行だけを残す。成功なら次の行 @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn read_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
    if failed(result) {
        return finished(ctx, reading, result);
    }
    next(ctx, Reading { done: reading.done.saturating_add(1), ..reading })
}

/// 読んだ行から画素を作って書き、読みの置き場を返す。源が断っていれば、読めた行で作り終える出力の行だけを書く。
///
/// # 契約
/// - 拒む: 読み書きできなければ access violation の答え
/// - 後: 答え `result` @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, reading: Reading, result: u32) -> Result<Reply, Halt> {
    let Object::GuestScaler(scaled) = object_mut(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    let (scaler, mut held) = (Rc::clone(&scaled.scaler), std::mem::take(&mut scaled.held));
    let rect = clipped(reading.words, scaler.size())?;
    let part = scaler.part(rect, &held).ok_or(Refusal::InvalidArgument)?;
    let format = scaler.source_format();
    let step = aligned(format.row_bytes(scaler.source_size().width))?;
    let mut lines = Vec::new();
    let held_rows = Grid { at: reading.block, stride: step };
    for (at, y) in part.reads().iter().zip(0..reading.done) {
        let row = row_len(format, at.size.width)?;
        lines.push(read_many(ctx, Va::new(held_rows.row(y)), row)?);
    }
    if reading.block != 0 {
        ctx.heap_return(reading.block, "大きさの変換の置き場")?;
    }
    let done = if failed(result) { part.completed(lines.len()) } else { rect.size.height };
    let bytes = if done == 0 {
        Vec::new()
    } else {
        let shown = Rect { size: Size { height: done, ..rect.size }, ..rect };
        scaler.part(shown, &held).ok_or(Refusal::InvalidArgument)?.pixels(&mut held, lines)
    };
    let Object::GuestScaler(scaled) = object_mut(ctx, COPY, reading.this)? else { return Err(state("大きさの変換").into()) };
    if failed(result) {
        // 源が断った写しの後は、何も使い回さない。行の途中で断られたら、次の写しは止まる。
        scaled.broken = reading.done != 0;
    } else {
        scaled.held = held;
    }
    let answered = scaler.format();
    let row = row_len(answered, rect.size.width)?;
    let shown = Grid { at: reading.out, stride: reading.stride };
    for (line, y) in bytes.chunks(row.max(1)).zip(0_u32..) {
        pasted(ctx, Va::new(shown.row(y)), line, (answered, rect.size.width), false)?;
    }
    Ok(Reply::Return(result))
}
