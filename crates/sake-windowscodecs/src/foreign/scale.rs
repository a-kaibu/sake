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

mod steps;
mod reading;
mod asking;

pub use steps::{Known, Measured, Reading, Scaled, Start, Step};
pub(super) use reading::{copy, held, shown};
use reading::{finished, read_back, turned_line};
use asking::asking;

/// 初期化で呼んでいる方法の名前。
const API: &str = "IWICBitmapScaler::Initialize";
/// IWICBitmapSourceTransform::GetClosestSize。
const CLOSEST_SIZE: u32 = 4;
/// 写しで呼んでいる方法の名前。
const COPY: &str = "IWICBitmapSource::CopyPixels";

/// 源の一行を聞く幅が、読む左端から源の右端までの形式か。
///
/// # 契約
/// - 後: 8 ビットの青緑赤の形式と灰色 @test(sake::guests wicguestscale::the_default_host_matches_windows)
const fn native(format: Format) -> bool {
    matches!(format, Format::Gray8 | Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Bgra32 | Format::Pbgra32)
}

/// 初期化を始める。
///
/// # 契約
/// - 前: `this` は大きさの変換、`source` はゲストの作った源 @caller
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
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
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Scale(step))
}

/// Q を尋ねる。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn planar(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    queried(ctx, measured.known.start.source, IID_PLANAR, super::Step::Scale(Step::Planar(measured)))
}

/// 源を呼んで戻った続き。初期化の途中の拒みは、受けた参照を返してから答える。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。ほかは初期化と写しの拒み
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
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
/// - 失敗: 変えうる ctx — `next` の通り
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
/// - 失敗: 変えうる ctx — 呼び出しの並びを作るために借りる
fn abandoned(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start, code: u32) -> Result<Reply, Halt> {
    Ok(series::methods(ctx, start.taken().into_iter().map(Method::release).collect(), code)?)
}

/// `object` の引数の無い方法 `slot` を呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation
/// - 後: 方法の呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn called(ctx: &mut Ctx<'_, '_, Windowscodecs>, object: u32, slot: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, object, slot, Vec::new(), super::Step::Scale(step))
}
