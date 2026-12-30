//! IWICBitmapLock と、ロックの取得と返し。

use crate::objects::{counting, releasing};
use sake_windowscodecs_core::object::releasing;
use sake_windowscodecs_core::object::calls as unknown;
use super::*;
use sake::win::step::Guest;
use sake_windowscodecs_core::lock::calls as locked;
use sake_windowscodecs_core::bitmap::calls::locking::{LockBitmap, Supplied, Wanted};
use sake::win::step::{Operation, Step, concluded};
use sake_winapi::invoke::Invoke;
pub(crate) use sake_windowscodecs_core::bitmap::Lock;
pub(super) use sake_windowscodecs_core::bitmap::Place;

/// IWICBitmapLock。並びは wincodec.h の宣言の順。
pub static IWICBITMAPLOCK: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapLock",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetSize", pure(locks) locked::get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetStride", pure(locks) locked::get_stride)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetDataPointer", pure(locks) locked::get_data_pointer)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetPixelFormat", pure(locks) locked::get_pixel_format)),
    ],
};

/// IWICBitmap::Lock の借りる状態。
pub(super) fn locking<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::locking::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::locking::State { objects: &mut windowscodecs.objects, guest: Guest::new(env, process) }
}

/// 呼んでいる方法の名前。
const API: &str = "IWICBitmap::Lock";

/// ゲストの関数を呼ばず、源も写さない頼みをその場で済ませる。
///
/// # 契約
/// - 前: `wanted` は [`Wanted::Fill`] と [`Wanted::Call`] でない @caller
/// - 拒む: 源を読めないか画素を置けなければその答え
/// - 後: 済んだ値 @test(sake::guests wicbitmap::the_default_host_matches_windows)
fn fulfilled(ctx: &mut Ctx<'_, '_, Windowscodecs>, wanted: Wanted) -> Result<Supplied, Halt> {
    Ok(match wanted {
        Wanted::Load { this } => {
            load(ctx, API, this)?;
            Supplied::Done
        }
        Wanted::Notice => {
            loads::bitmap(ctx)?;
            Supplied::Done
        }
        Wanted::Placed { format, size } => Supplied::Block(placed(ctx, format, size)?),
        Wanted::Copy { this, rect } => {
            let read = source::rows(ctx, API, this, rect)?;
            let format = bitmap_at(ctx, API, this)?.format;
            let block = placed(ctx, format, rect.size)?;
            let row = source::row_len(format, rect.size.width)?;
            for (line, y) in read.bytes.chunks(row.max(1)).zip(0..) {
                write(ctx, Va::new(grid(block).row(y)), line)?;
            }
            Supplied::Block(block)
        }
        Wanted::Return { at } => {
            ctx.heap_return(at, "据え付けの置き場")?;
            Supplied::Done
        }
        Wanted::Object(object) => Supplied::Made(made(ctx, *object)?),
        Wanted::Fill { .. } | Wanted::Call(_) => return Err(state("その場で済まない据え付けの頼み").into()),
    })
}

impl Carry<Windowscodecs> for Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<Supplied, N>, End> {
        match self {
            Self::Fill { this, source, rect, flags, out } => Ok(Carried::Later(replied(lazy::fill(ctx, source, this, lazy::Use::Lock { rect, flags, out }))?)),
            Self::Call(invoke) => Ok(match Carry::<Windowscodecs>::carry(invoke, ctx, keep)? {
                Carried::Now(returned, keep) => Carried::Now(Supplied::Returned(returned), keep),
                Carried::Later(reply) => Carried::Later(reply),
            }),
            wanted @ (Self::Load { .. } | Self::Notice | Self::Placed { .. } | Self::Copy { .. } | Self::Return { .. } | Self::Object(_)) => {
                let done = fulfilled(ctx, wanted);
                carried_on(done, keep)
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Supplied, End> {
        <Invoke as Carry<Windowscodecs>>::received(arrived).map(Supplied::Returned)
    }
}

/// 写し終えたビットマップの Lock。その場で済む頼みだけが出る。
///
/// # 契約
/// - 前: `this` は写し終えたビットマップ @caller
/// - 拒む: [`LockBitmap`] の拒むもの
/// - 後: [`LockBitmap`] の答え @test(sake::guests wiclazy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 据え付けた後で書けずに止まる
pub(crate) fn lock_filled(ctx: &mut Ctx<'_, '_, Windowscodecs>, args: (ComObject, Va, Flags, Va)) -> Result<Reply, Halt> {
    let mut step = LockBitmap::start(locking(ctx), args);
    loop {
        match step {
            Ok(Step::Done(answer)) => return Ok(concluded(ctx, API, Ok(answer))?),
            Ok(Step::Ask(wanted, next)) => {
                let supplied = fulfilled(ctx, wanted)?;
                step = LockBitmap::resume(locking(ctx), next, supplied);
            }
            Err(halt) => return Ok(concluded(ctx, API, Err(halt))?),
        }
    }
}

/// 消した据え付けを外す: 書き戻し、別のブロックを返す。
///
/// # 契約
/// - 拒む: 据え付けたビットマップが無ければ `End`
/// - 後: ビットマップの据え付けが一つ減る。別のブロックに書いた画素は、自分のブロックのビットマップへ写す @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &Lock) -> Result<(), End>)]
pub(crate) fn unlock(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, lock: &Lock) -> Result<(), End> {
    let bitmap = bitmap_mut(ctx, api, lock.bitmap)?;
    bitmap.locks = bitmap.locks.unlocked();
    let pixels = bitmap.pixels;
    if lock.place == Place::Inside {
        return Ok(());
    }
    if let (Place::Back(rect), Pixels::Held(held)) = (lock.place, pixels) {
        match written_back(ctx, lock, rect, held) {
            Ok(()) => {}
            Err(Halt::End(end)) => return Err(end),
            Err(Halt::Answer(_)) => return Err(state("据え付けの書き戻し")),
        }
    }
    returned(ctx, lock.at)
}

/// 別のブロックに書いた画素を、ビットマップの矩形 `rect` へ写す。
///
/// # 契約
/// - 拒む: 読み書きできなければその答え
/// - 後: 矩形の画素だけが変わる @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &Lock, Rect, Held) -> Result<(), Halt>)]
pub(super) fn written_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, lock: &Lock, rect: Rect, held: Held) -> Result<(), Halt> {
    let row = source::row_len(lock.format, rect.size.width)?;
    let end = source::row_len(lock.format, end_column(rect))?;
    let from = Grid { at: lock.at, stride: lock.stride };
    for (line, y) in (0..rect.size.height).zip(rect.y..) {
        let read = read_many(ctx, Va::new(from.row(line)), row)?;
        let mut target = read_many(ctx, Va::new(grid(held).row(y)), end)?;
        sake_image::paste_row(lock.format, &read, sake_image::Columns { x: rect.x, width: rect.size.width }, &mut target).ok_or(state("据え付けの行"))?;
        write(ctx, Va::new(grid(held).row(y)), &target)?;
    }
    Ok(())
}

/// 据え付けの方法の借りる状態。
fn locks<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> locked::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    locked::State { locks: windowscodecs, guest: Guest::new(env, process) }
}

impl locked::Holds for Windowscodecs {
    fn held(&self, at: u32) -> Option<locked::Held> {
        let Some(Object::Lock(lock)) = self.objects.kind_ref(at) else { return None };
        Some(locked::Held { size: (lock.size.width, lock.size.height), stride: lock.stride, bytes: lock.bytes, at: lock.at, format: guid_of(lock.format) })
    }
}
