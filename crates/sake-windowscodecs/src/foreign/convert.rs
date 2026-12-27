//! ゲストの作った源の上の、形式の変換器。
//!
//! 全て Windows 実機 (guest/wicguestconv.golden) で測った。
//! - 初期化は QueryInterface(IWICBitmapSourceTransform)、GetPixelFormat、GetSize の順に聞く。変換があれば、続けて
//!   QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetPixelFormat、GetSize、(索引の源なら) CopyPalette を聞く。大きさはこのとき決まる。
//! - 初めの形式か大きさで断れば、源の参照を一つ持って、もう一度初期化できる。後で断れば、参照を二つ持ったまま使えない。
//!   できた変換器は源の参照を三つ持つ。
//! - 同じ形式への変換は、大きさの他は源の方法そのもの。
//! - 変換のある写しは、矩形の位置を確かめずに、源を 1 行ずつ、源の全体の幅の行 (4 バイトに揃える) の置き場に読む。

use sake_num::{Absent, OrAbsent};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{self, Method};
use sake::win::state;
use sake_image::{Container, Converting, Dither, Errors, Format, Order, Palette, Size, clear_below};
use sake_save::Save;

use std::rc::Rc;

use super::{COPY_PALETTE, COPY_PIXELS, GET_PIXEL_FORMAT, GET_RESOLUTION, IID_CONVERTING, IID_TRANSFORM};
use sake_windowscodecs_core::grid::Grid;
use sake_windowscodecs_core::pulled::{Pull, Wanted};
use sake_windowscodecs_core::{turned, words};
use super::create::dropped;
use super::sample;
use super::{Call, alone, asked, failed, format_in, passed, queried, rect_bytes, size_in, sized, told_size};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::converter::{self, Asked, Converter, Ready, Shown};
use crate::factory::format_at;
use crate::format::guid_of;
use crate::objects::{Halt, Object, drop_reference, given, made, object, object_mut, palette_at, write};
use sake_windowscodecs_core::buffer::{Lines, wide_enough};
use sake_windowscodecs_core::holds::Kind;
use sake_windowscodecs_core::rect::extent;
use sake_windowscodecs_core::refusal::Refusal;
use crate::source::{self, Buffer};
use crate::frame;
use sake::win::api::unsupported;

mod steps;
mod inked;
mod running;

pub use steps::{Init, Plan, Resume, Run, Step};
pub(super) use inked::{colors_read};
use inked::{converting_from, inked_ready, sample_colors, sampling};
pub(super) use running::{answered};
use running::{finished, read_back};

/// 呼んでいる方法の名前。
const API: &str = "IWICFormatConverter::Initialize";

/// 初期化を始める。
///
/// # 契約
/// - 拒む: 初期化した後は WINCODEC_ERR_WRONGSTATE、0〜100 でないしきい値は E_INVALIDARG。源の表を読めなければ access violation
/// - 後: 源のインターフェイスを尋ねる @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, source: u32, format: Va, asked: Asked) -> Result<Reply, Halt> {
    open(ctx, this)?;
    clear_below(asked.threshold).ok_or(Refusal::InvalidArgument)?;
    queried(ctx, source, IID_TRANSFORM, super::Step::Convert(Step::Transform(Init { this, source, format, asked, chosen: 0 })))
}

/// 変換器 `this` がまだ初期化できること。
///
/// # 契約
/// - 拒む: 変換器でなければ `End`、初期化した後は WINCODEC_ERR_WRONGSTATE
/// - 後: 何も変えない @test(sake::guests wicguestconv::the_default_host_matches_windows)
fn open(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Result<(), Halt> {
    let Object::Converter(state) = object(ctx, API, this)? else { return Err(unsupported(API, WindowscodecsCase::NotWicObject).into()) };
    state.open()?;
    Ok(())
}

/// 変換器を `next` にして、源の参照を `holds` 個増やしてから `code` を返す。
///
/// # 契約
/// - 拒む: 初期化した後は WINCODEC_ERR_WRONGSTATE
/// - 後: 源の AddRef を呼んでから `code` @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しの並びを作るために借りる
fn kept(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, next: Converter, (source, holds): (u32, usize), code: u32) -> Result<Reply, Halt> {
    open(ctx, this)?;
    *object_mut(ctx, API, this)? = Object::Converter(next);
    Ok(series::methods(ctx, core::iter::repeat_with(|| Method::add_ref(source)).take(holds).collect(), code)?)
}

/// 初めの形式か大きさで断る。
///
/// # 契約
/// - 後: 源の参照を一つ持ち、`code` を返す @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: [`kept`] の通り
fn refused(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, code: u32) -> Result<Reply, Halt> {
    dropped(ctx, init.chosen)?;
    kept(ctx, init.this, Converter::RefusedOutside(init.source), (init.source, 1), code)
}

/// 変換を決めた後で断る。
///
/// # 契約
/// - 後: 源の参照を二つ持ち、`code` を返す @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: [`kept`] の通り
fn broken(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, code: u32) -> Result<Reply, Halt> {
    dropped(ctx, init.chosen)?;
    kept(ctx, init.this, Converter::BrokenOutside(init.source), (init.source, 2), code)
}

/// [`broken`] を、途中の拒み `halt` の答えで行う。HRESULT でない答えはそのまま返す。
///
/// # 契約
/// - 拒む: HRESULT の答えでなければ `halt`
/// - 後: [`broken`] @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: [`kept`] の通り
fn broke(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, halt: Halt) -> Result<Reply, Halt> {
    match halt {
        Halt::Answer(Reply::Return(code)) => broken(ctx, init, code),
        Halt::Answer(reply) => Err(Halt::Answer(reply)),
        Halt::End(end) => Err(Halt::End(end)),
    }
}

/// GetPixelFormat を聞く。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: GetPixelFormat の呼び出し @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn formatted(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], super::Step::Convert(step))
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 行を書く途中で止まる。読みの置き場は返す
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Transform(init) => {
            alone(API, result)?;
            formatted(ctx, init.source, Step::Format(init))
        }
        Step::Format(init) => {
            if failed(result) {
                return refused(ctx, init, result);
            }
            let first = format_in(API, contents)?;
            sized(ctx, init.source, super::Step::Convert(Step::Size(init, first)))
        }
        Step::Size(init, first) => {
            if failed(result) {
                return refused(ctx, init, result);
            }
            let size = size_in(contents)?;
            let to = match format_at(ctx, API, init.format) {
                Ok(to) => to,
                Err(halt) => return broke(ctx, init, halt),
            };
            if first == to {
                return finished(ctx, init, size, (first, to), None);
            }
            // CMYK の源は、bgra32 にする準備をする。
            if first == Format::Cmyk32 {
                return formatted(ctx, init.source, Step::Inked(init, to));
            }
            if !sampling(init, to) {
                return converting_from(ctx, init, first, to);
            }
            if init.asked.threshold > 0.0 {
                return formatted(ctx, init.source, Step::Clear(init, first, to));
            }
            sample_colors(ctx, Resume { init, size, first, to, clear: false })
        }
        Step::Clear(init, first, to) => {
            if failed(result) {
                return broken(ctx, init, result);
            }
            // 大きさは色を読む側が聞き直し、変換器の大きさは後の GetSize で決まる。
            let clear = converter::clears(format_in(API, contents)?);
            sample_colors(ctx, Resume { init, size: Size { width: 0, height: 0 }, first, to, clear })
        }
        Step::Inked(init, to) => {
            if failed(result) {
                return broken(ctx, init, result);
            }
            let from = format_in(API, contents)?;
            sized(ctx, init.source, super::Step::Convert(Step::Measured(init, from, to)))
        }
        Step::Measured(init, from, to) => {
            if failed(result) {
                return broken(ctx, init, result);
            }
            let size = size_in(contents)?;
            queried(ctx, init.source, IID_TRANSFORM, super::Step::Convert(Step::Turned(Resume { init, size, first: from, to, clear: init.asked.threshold > 0.0 })))
        }
        Step::Turned(resume) => {
            alone(API, result)?;
            if sampling(resume.init, resume.to) {
                return sample_colors(ctx, resume);
            }
            inked_ready(ctx, resume)
        }
        Step::Bitmap(init, first, to) => {
            alone(API, result)?;
            match converter::dithered(ctx, first, to, init.asked) {
                Ok(_) => formatted(ctx, init.source, Step::Again(Plan { init, to })),
                Err(halt) => broke(ctx, init, halt),
            }
        }
        Step::Again(plan) => {
            if failed(result) {
                return broken(ctx, plan.init, result);
            }
            let from = format_in(API, contents)?;
            sized(ctx, plan.init.source, super::Step::Convert(Step::Sized(plan, from)))
        }
        Step::Sized(plan, from) => {
            if failed(result) {
                return broken(ctx, plan.init, result);
            }
            let size = size_in(contents)?;
            if !matches!(from, Format::Index(_)) {
                return finished(ctx, plan.init, size, (from, plan.to), None);
            }
            let palette = made(ctx, Object::Palette(Palette::default()))?;
            let step = super::Step::Convert(Step::Palette { plan, from, size, palette });
            asked(ctx, plan.init.source, COPY_PALETTE, vec![Arg::Value(palette)], step)
        }
        Step::Palette { plan, from, size, palette } => {
            let colors = palette_at(ctx, API, palette);
            drop_reference(ctx, API, palette)?;
            if failed(result) {
                return broken(ctx, plan.init, result);
            }
            let colors = colors?;
            if colors.colors().is_empty() {
                return broke(ctx, plan.init, Refusal::PaletteUnavailable.into());
            }
            finished(ctx, plan.init, size, (from, plan.to), Some(&colors))
        }
        Step::Row(run) => read_back(ctx, run, result),
    }
}
