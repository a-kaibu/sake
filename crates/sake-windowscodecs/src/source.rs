//! 絵の源 (IWICBitmapSource): 大きさ・形式・解像度・パレットと、源をたどって読む画素。
//!
//! 全て Windows 実機 (guest/wicedge.golden・guest/wicconvert.golden・guest/wicwrap.golden) で測った。
//! - 変換器・切り抜き・向きの変換は画素を持たず、CopyPixels のたびに源を読む。源の画素や解像度を後から変えると、その値が見える。
//! - CopyPixels の拒み方は物ごとに違う ([`copied`])。拒んだときは何も書かない。
//! - 8 ビット未満の形式で行の終わりがバイトの途中なら、写しはバイトごとで、変換は終わりのバイトの残りのビットを変えない。

use std::rc::Rc;

use sake_image::{Format, Held, Palette, Rect, Shrink, Size};

use super::incoming::copy;
use sake_windowscodecs_core::source::{self as table, Unread, calls, palettes, pixels};
use sake_windowscodecs_core::source::pixels::{scaled_out, turned_out};
pub(super) use sake_windowscodecs_core::source::pixels::CopyPixels;
pub(super) use sake_windowscodecs_core::source::palettes::CopyPalette;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep, Operation, Step, concluded, ended};
use sake_save::Save;
use sake_winapi::invoke::Invoke;
use super::foreign::lazy;
use super::objects::counting;
use super::Windowscodecs;
use super::bitmap::{self, Pixels};
use super::cases::WindowscodecsCase;
use super::converter::converted;
use super::foreign;
use super::frame;
use super::objects::{Facts, Halt, Object, object, object_mut, read, settled, replied, carried};
use sake_image::Container;
use sake_windowscodecs_core::rect::Words;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::grid::Grid;
use super::scaler::State;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake::win::state;

mod rows;
mod copying;

pub(super) use rows::{Rows, row_len, rows};
pub(super) use copying::{Buffer, laid, pasted, words_at};
use copying::guest;

/// [`table::facts`] の答えを、呼ばれた関数の止まり方にする。
fn told<T>(api: &'static str, found: Result<T, Unread>) -> Result<T, Halt> {
    match found {
        Ok(value) => Ok(value),
        Err(Unread::Refused(refusal)) => Err(refusal.into()),
        Err(Unread::Foreign) => Err(unsupported(api, WindowscodecsCase::ForeignSource).into()),
        Err(Unread::Stranger) => Err(unsupported(api, WindowscodecsCase::NotWicObject).into()),
        Err(Unread::Missing) => Err(state("デコーダーの絵").into()),
    }
}

/// 番地 `this` の絵の源の大きさ・形式・解像度。
///
/// # 契約
/// - 拒む: [`table::facts`] の断り
/// - 後: [`table::facts`] の答え @test(sake::guests wicedge::the_default_host_matches_windows)
pub(super) fn facts(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Facts, Halt> {
    told(api, table::facts(&ctx.dll().objects, this))
}

/// CopyPixels の引数を受ける: [`table::asked`] の答え。
///
/// # 契約
/// - 拒む: [`table::asked`] の断り
/// - 後: 写す矩形。写さないなら `None` @test(sake::guests wicedge::the_default_host_matches_windows)
pub(super) fn asked(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, words: Words, buffer: Buffer) -> Result<Option<Rect>, Halt> {
    told(api, table::asked(&ctx.dll().objects, this, words, buffer))
}

pub(super) fn streamed(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> Option<Container> {
    table::streamed(&ctx.dll().objects, this)
}

pub(super) fn locks(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    table::locks(&ctx.dll().objects, this)
}

/// 源のパレット。
///
/// # 契約
/// - 拒む: パレットを持たなければ PALETTEUNAVAILABLE。初期化していない物は [`facts`] と同じ
/// - 後: 源をたどって求めたパレット。遅れて写すビットマップは先に写す @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<Palette, Halt>)]
pub(super) fn palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Palette, Halt> {
    match palettes::found(&ctx.dll().objects, this).map_err(|halt| ended(api, halt))? {
        palettes::Found::Palette(palette) => Ok(palette),
        palettes::Found::Refused(refusal) => Err(refusal.into()),
        palettes::Found::Pending(bitmap) => {
            bitmap::load(ctx, api, bitmap)?;
            palette(ctx, api, this)
        }
    }
}

/// 大きさ・形式・解像度の行が借りる状態。
pub(super) fn sourced<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { objects: &windowscodecs.objects, guest: Guest::new(env, process) }
}

impl Carry<Windowscodecs> for palettes::Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<palettes::Supplied, N>, End> {
        match self {
            Self::Call(invoke) => Ok(match Carry::<Windowscodecs>::carry(invoke, ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(palettes::Supplied::Returned(returned), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
            Self::Fill { this, source, out } => Ok(Carried::Later(replied(lazy::fill(ctx, source, this, lazy::Use::Palette(out)))?)),
            Self::Load { this } => {
                let loaded = bitmap::load(ctx, keep.api(), this).map(|()| palettes::Supplied::Done);
                carried(loaded, keep)
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<palettes::Supplied, End> {
        <Invoke as Carry<Windowscodecs>>::received(arrived).map(palettes::Supplied::Returned)
    }
}

/// 写し終えたビットマップの CopyPalette。頼みは出ない。
///
/// # 契約
/// - 前: `this` は写し終えたビットマップ @caller
/// - 拒む: [`CopyPalette`] の拒むもの
/// - 後: [`CopyPalette`] の答え @test(sake::guests wiclazy::the_default_host_matches_windows)
pub(super) fn copy_palette_filled(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: ComObject, out: Va) -> Result<Reply, End> {
    const API: &str = "IWICBitmapSource::CopyPalette";
    let outcome = match CopyPalette::start(counting(ctx), (this, out)) {
        Ok(Step::Done(answer)) => Ok(answer),
        Ok(Step::Ask(..)) => return Err(sake::win::state("写し終えたビットマップの CopyPalette が頼みを出した")),
        Err(halt) => Err(halt),
    };
    concluded(ctx, API, outcome)
}

/// CopyPixels の頼みのうち、ゲストを呼ばないものを行う。`Err` は呼び出しの全体の答え。
fn fulfilled(ctx: &mut Ctx<'_, '_, Windowscodecs>, wanted: pixels::Wanted) -> Result<Result<pixels::Supplied, Reply>, Halt> {
    const API: &str = "IWICBitmapSource::CopyPixels";
    match wanted {
        pixels::Wanted::Call(_) => Err(state("CopyPixels のゲストの呼び出し").into()),
        pixels::Wanted::Alloc(size) => Ok(Ok(pixels::Supplied::Block(ctx.heap_alloc_zeroed(size)?))),
        pixels::Wanted::Turn(copying) => {
            let process = ctx.process();
            let (_, _, _, env) = ctx.layers();
            if let Err(halt) = turned_out(&mut Guest::new(env, process), copying) {
                if copying.block != 0 {
                    ctx.heap_return(copying.block, "向きの変換の置き場")?;
                }
                return Ok(Err(concluded(ctx, API, Err(halt))?));
            }
            Ok(Ok(pixels::Supplied::Done))
        }
        pixels::Wanted::Free(block) => {
            ctx.heap_return(block, "向きの変換の置き場")?;
            Ok(Ok(pixels::Supplied::Done))
        }
        pixels::Wanted::Scale { reading, result } => {
            let finished = scaled_out(&mut counting(ctx), reading, result);
            if reading.block != 0 {
                ctx.heap_return(reading.block, "大きさの変換の置き場")?;
            }
            match finished {
                Ok(value) => Ok(Ok(pixels::Supplied::Finished(value))),
                Err(halt) => Ok(Err(concluded(ctx, API, Err(halt))?)),
            }
        }
        pixels::Wanted::Elsewhere(call) => {
            let pixels::Call { this, rect, stride, size, out } = call;
            if let Some(reply) = guest(ctx, this, foreign::Call(rect, stride, size, out.get()))? {
                return Ok(Err(reply));
            }
            Ok(match copy::started(ctx, this, rect, Buffer { stride, size }, out)? {
                Some(reply) => Err(reply),
                None => Ok(pixels::Supplied::Own),
            })
        }
        pixels::Wanted::Copy { this, rect, format, stride, out } => {
            let rows = rows(ctx, API, this, rect)?;
            laid(ctx, &rows, (format, rect.size.width), (out, stride))?;
            Ok(Ok(pixels::Supplied::Done))
        }
    }
}

impl Carry<Windowscodecs> for pixels::Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<pixels::Supplied, N>, End> {
        if let Self::Call(invoke) = self {
            return Ok(match Carry::<Windowscodecs>::carry(invoke, ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(pixels::Supplied::Returned(returned), keep),
                Carried::Later(reply) => Carried::Later(reply),
            });
        }
        match fulfilled(ctx, self) {
            Ok(Ok(supplied)) => Ok(Carried::Now(supplied, keep)),
            Ok(Err(reply)) => Ok(Carried::Later(reply)),
            Err(halt) => Ok(Carried::Later(settled(Err(halt))?)),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<pixels::Supplied, End> {
        <Invoke as Carry<Windowscodecs>>::received(arrived).map(pixels::Supplied::Returned)
    }
}

/// 写し終えたビットマップの CopyPixels。
///
/// # 契約
/// - 前: `this` は写し終えたビットマップ @caller
/// - 拒む: [`CopyPixels`] の拒むもの
/// - 後: [`CopyPixels`] の答え @test(sake::guests wiclazy::the_default_host_matches_windows)
pub(super) fn copy_pixels_filled(ctx: &mut Ctx<'_, '_, Windowscodecs>, args: (ComObject, Va, DataLength, DataLength, Va)) -> Result<Reply, Halt> {
    const API: &str = "IWICBitmapSource::CopyPixels";
    let mut step = CopyPixels::start(counting(ctx), args);
    loop {
        match step {
            Ok(Step::Done(answer)) => return Ok(concluded(ctx, API, Ok(answer))?),
            Ok(Step::Ask(wanted, next)) => match fulfilled(ctx, wanted)? {
                Ok(supplied) => step = CopyPixels::resume(counting(ctx), next, supplied),
                Err(reply) => return Ok(reply),
            },
            Err(halt) => return Ok(concluded(ctx, API, Err(halt))?),
        }
    }
}
