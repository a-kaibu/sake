//! ゲストの作った源 (IWICBitmapSource) の上の、切り抜きと向きの変換。
//!
//! 全て Windows 実機 (guest/wicguest.golden) で測った。
//! - 源の方法は、実機の順にゲストを呼ぶ。答えを待つ間の残りは続き ([`Step`]) に持つので、どこで保存しても続きから動く。
//! - 大きさと形式を聞くのは初期化のときで、形式と切り抜きの大きさはそのとき決まる。解像度とパレットは、聞かれるたびに呼んだ側の
//!   出力先のまま源に尋ね、源の答えをそのまま返す。
//! - 画素は持たない。そのままの向きと切り抜きは源の CopyPixels そのもので、他の向きは [`plan`] の順に読む。

pub mod convert;
pub mod create;
pub mod direct;
pub mod lazy;
pub mod sample;
pub mod scale;
pub mod view;

use sake_windowscodecs_core::grid::{Grid, column};
use sake::win::args::ComObject;
use sake_image::{Format, Size, Turn};
use sake_save::Save;

use sake_windowscodecs_core::turned::{self, Piece, Plan, Slab, Space, Way};
use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::format::{format_of, guid_of};
use super::source::Buffer;
use super::objects::{Halt, Object, given, object, object_mut, write};
use sake_windowscodecs_core::rect::{self, clipped};
use sake_windowscodecs_core::refusal::Refusal;
use super::transform::{Clipper, Turning};
use sake::win::callback::{Callback, Then};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{S_OK, guid};
use sake::win::series::{self, Method};
use sake::win::state;

mod steps;
mod calls;
mod turning;
mod answers;

pub use steps::{Copying, Sizing, Start, Step, Turner};
use calls::{asked, failed, format_in, passed, queried, size_in, sized};
use turning::{begin, copied_from, read_back, rect_bytes};
pub(super) use answers::{Call, answered, held};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IWICBitmapSource の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// IUnknown の Release。
const RELEASE: u32 = 2;
/// GetSize。
const GET_SIZE: u32 = 3;
/// GetPixelFormat。
const GET_PIXEL_FORMAT: u32 = 4;
/// GetResolution。
const GET_RESOLUTION: u32 = 5;
/// CopyPalette。
const COPY_PALETTE: u32 = 6;
/// CopyPixels。
const COPY_PIXELS: u32 = 7;

/// 向きの変換が源に尋ねる、向きを変えた写しのインターフェイス (IWICPlanarBitmapSourceTransform)。
const IID_PLANAR: [u8; 16] = guid(0x3AFF9CCE_BE95_4303_B927_E7D16FF4A613);
/// IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16811B_6A43_4EC9_B713_3D5A0C13B940);
/// IWICBitmap。
const IID_BITMAP: [u8; 16] = guid(0x00000121_A8F2_4877_BA0A_FD2B6645FB94);

/// 形式の変換器が、変換を決めた後で源に尋ねるインターフェイス (CI の windows-2025 で IID を測った)。
const IID_CONVERTING: [u8; 16] = guid(0x7543696A_BC8D_46B0_5F81_8D95728972BE);

/// ゲストの作った源の上の、切り抜きの初期化。
///
/// # 契約
/// - 拒む: 矩形を読めないか源の表を読めなければ access violation
/// - 後: 源の大きさを聞く @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 引数を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, Va) -> Result<Reply, Halt>)]
pub(super) fn clip(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, rect: Va) -> Result<Reply, Halt> {
    // 矩形は NULL でないので、大きさを使わない。
    let words = super::source::words_at(ctx, rect, Size { width: 0, height: 0 })?;
    sized(ctx, source, Step::Clip { this, source, words })
}

/// ゲストの作った源の上の、向きの変換の初期化。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: 源のインターフェイスを尋ね始める @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, u32) -> Result<Reply, Halt>)]
pub(super) fn turn(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, options: u32) -> Result<Reply, Halt> {
    let start = Start { this, source, turn: Turn::of_options(options), options, transform: 0 };
    queried(ctx, source, IID_PLANAR, Step::Planar(start))
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の答えの失敗はそのまま返す。源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguest::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Step, u32, &[Vec<u8>]) -> Result<Reply, Halt>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    const API: &str = "IWICBitmapSource";
    match step {
        Step::Clip { this, source, words } => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            let rect = clipped(words, size_in(contents)?)?;
            let held = object_mut(ctx, API, this)?;
            if !matches!(held, Object::Clipper(None)) {
                return Err(Refusal::WrongState.into());
            }
            *held = Object::GuestClipper(Clipper { source, rect });
            Ok(series::methods(ctx, vec![Method::add_ref(source)], result)?)
        }
        Step::Planar(start) => {
            alone(API, result)?;
            queried(ctx, start.source, IID_TRANSFORM, Step::Transform(start))
        }
        Step::Transform(start) => {
            if failed(result) {
                return formatted(ctx, start);
            }
            let out = contents.get(1).and_then(|bytes| bytes.first_chunk()).ok_or(state("QueryInterface に渡した場所"))?;
            direct::found(ctx, start, u32::from_le_bytes(*out))
        }
        Step::Format(start) => {
            if failed(result) {
                return direct::settled(ctx, start, false, result);
            }
            let format = format_in(API, contents)?;
            if start.turn.swaps() && format.bits() >= 8 {
                return queried(ctx, start.source, IID_BITMAP, Step::Bitmap(start, format));
            }
            sized(ctx, start.source, Step::Sized(start, format))
        }
        Step::Direct(step) => direct::returned(ctx, step, result, contents),
        Step::Bitmap(start, format) => {
            alone(API, result)?;
            sized(ctx, start.source, Step::Sized(start, format))
        }
        Step::Sized(start, format) => {
            if failed(result) {
                return direct::settled(ctx, start, false, result);
            }
            let size = start.turn.size(size_in(contents)?);
            became(ctx, start.this, Object::GuestTurner(Turner { source: start.source, turn: start.turn, format, size }))?;
            direct::settled(ctx, start, true, result)
        }
        Step::Sizing(sizing) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            begin(ctx, sizing, size_in(contents)?)
        }
        Step::Read(copying) => read_back(ctx, copying, result),
        Step::Convert(step) => convert::returned(ctx, step, result, contents),
        Step::Create(step) => create::returned(ctx, step, result, contents),
        Step::Sample(step) => sample::returned(ctx, step, result, contents),
        Step::Scale(step) => scale::returned(ctx, step, result, contents),
        Step::View(locking) => view::returned(ctx, locking, result),
    }
}

/// まだ初期化していない向きの変換 `this` を `turned` にする。
///
/// # 契約
/// - 拒む: 向きの変換でないか初期化した後なら WINCODEC_ERR_WRONGSTATE
/// - 後: 物は `turned` @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
fn became(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, turned: Object) -> Result<(), Halt> {
    let held = object_mut(ctx, "IWICBitmapSource", this)?;
    if !matches!(held, Object::Turner(Turning::New | Turning::Refused(_))) {
        return Err(Refusal::WrongState.into());
    }
    *held = turned;
    Ok(())
}

/// 画素を読む道の初期化: 源の形式を聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<Reply, Halt> {
    asked(ctx, start.source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], Step::Format(start))
}

/// 向きの変換の GetResolution: 出力先を確かめ、縦横を入れ替えるなら出力先も入れ替えて源に尋ねる。
///
/// # 契約
/// - 拒む: 出力先の NULL は E_INVALIDARG
/// - 後: 源の GetResolution の呼び出し @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn resolved(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, swaps: bool, (across, down): (Va, Va)) -> Result<Reply, Halt> {
    given(across)?;
    given(down)?;
    let (across, down) = if swaps { (down, across) } else { (across, down) };
    passed(ctx, source, GET_RESOLUTION, vec![Arg::Value(across.get()), Arg::Value(down.get())])
}

/// 源がほかのインターフェイスに答えないこと。
///
/// # 契約
/// - 拒む: 答えれば `ForeignInterface` で止まる
/// - 後: どの失敗の答えも、無いのと同じ @test(sake::guests wicguest::the_default_host_matches_windows)
fn alone(api: &'static str, result: u32) -> Result<(), Halt> {
    if failed(result) { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::ForeignInterface).into()) }
}

/// 切り抜きと向きの変換の GetSize。
///
/// # 契約
/// - 拒む: 出力先の NULL は E_INVALIDARG、書けなければ access violation
/// - 後: 初期化のときの大きさ @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Size, Va, Va) -> Result<(), Halt>)]
fn told_size(ctx: &mut Ctx<'_, '_, Windowscodecs>, size: Size, width: Va, height: Va) -> Result<(), Halt> {
    given(width)?;
    given(height)?;
    write(ctx, width, &size.width.to_le_bytes())?;
    write(ctx, height, &size.height.to_le_bytes())
}
