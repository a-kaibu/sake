//! IWICBitmapLock と、ロックの取得と返し。

use super::*;
use sake::win::step::Guest;
use sake_windowscodecs_core::lock::calls;

/// 据え付け。
#[derive(Clone, Debug, Save)]
pub(crate) struct Lock {
    /// 据え付けたビットマップ (参照を一つ持つ)。
    #[save(1)]
    pub(super) bitmap: u32,
    /// 矩形の大きさ。
    #[save(2)]
    pub(super) size: Size,
    /// 画素の形式。
    #[save(3)]
    pub(super) format: Format,
    /// 行の幅。
    #[save(4)]
    pub(super) stride: u32,
    /// 画素の先頭。
    #[save(5)]
    pub(super) at: u32,
    /// 置き場のバイト数。
    #[save(6)]
    pub(super) bytes: u32,
    /// 置き場。
    #[save(7)]
    pub(super) place: Place,
}

impl Lock {
    /// 据え付けたビットマップ。
    ///
    /// # 契約
    /// - 後: 参照を一つ持つポインタ @test(sake::guests wicbitmap::the_default_host_matches_windows)
    pub(crate) const fn bitmap(&self) -> u32 {
        self.bitmap
    }
}

/// 据え付けの置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Place {
    /// ビットマップのブロックの中。
    #[save(1)]
    Inside,
    /// 読むだけの写しのブロック。
    #[save(2)]
    Copy,
    /// 外すときにビットマップの矩形へ書き戻すブロック。
    #[save(3)]
    Back(#[save(1)] Rect),
}

/// IWICBitmapLock。並びは wincodec.h の宣言の順。
pub static IWICBITMAPLOCK: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapLock",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetSize", pure(locks) calls::get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetStride", pure(locks) calls::get_stride)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetDataPointer", pure(locks) calls::get_data_pointer)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetPixelFormat", pure(locks) calls::get_pixel_format)),
    ],
};

/// IWICBitmap::Lock。
///
/// # 契約
/// - 拒む: ビットマップでない物なら `End`。矩形を読めないか出力先に書けなければ access violation
/// - 後: 出力先の NULL と読み書きの旗の無い語は E_INVALIDARG、矩形は CopyPixels と同じ規則、書く据え付けか書こうとする据え付けがあれば WINCODEC_ERR_ALREADYLOCKED。共有メモリのビットマップを書く据え付けは E_ACCESSDENIED。他は据え付けの物を書いて S_OK @test(sake::guests wicsection::the_default_host_matches_windows) @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows) @kani(wic_locks_exclude_writers)
/// - 失敗: 変えうる ctx — 据え付けた後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Flags, Va)) -> Result<Reply, End>)]
pub(crate) fn lock(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, rect, flags, out): (ComObject, Va, Flags, Va)) -> Result<Reply, End> {
    if view::source_of(ctx, this.0).is_some() {
        return replied(view::lock(ctx, this.0, rect, flags.0, out));
    }
    if let Some(source) = lazy::source_of(ctx, this.0) {
        let then = lazy::Use::Lock { rect: rect.get(), flags: flags.0, out: out.get() };
        return replied(given(out).and_then(|()| lazy::fill(ctx, source, this.0, then)));
    }
    settled(locked(ctx, this.0, rect, flags.0, out))
}

/// [`lock`] の中身。
///
/// # 契約
/// - 拒む: [`lock`] の拒むもの
/// - 後: 出力先に据え付けの物 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 据え付けた後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, u32, Va) -> Result<(), Halt>)]
pub(super) fn locked(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, flags: u32, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICBitmap::Lock";
    given(out)?;
    let access = Access::of(flags)?;
    let (size, format) = {
        let bitmap = bitmap_at(ctx, API, this)?;
        (bitmap.size, bitmap.format)
    };
    let rect = inside(source::words_at(ctx, rect, size)?, size)?;
    let locks = bitmap_at(ctx, API, this)?.locks.locked(access)?;
    load(ctx, API, this)?;
    if access.write && matches!(bitmap_at(ctx, API, this)?.pixels, Pixels::Section { .. }) {
        return Err(Refusal::AccessDenied.into());
    }
    if !matches!(bitmap_at(ctx, API, this)?.pixels, Pixels::View(_)) {
        loads::bitmap(ctx)?;
    }
    let row = format.row_bytes(rect.size.width);
    let first = column(format, rect.x);
    let lock = match bitmap_at(ctx, API, this)?.pixels {
        Pixels::Held(held) | Pixels::Section { held, .. } if first.aligned => {
            let across = u32::try_from(first.byte).map_err(|_| Refusal::ValueOverflow)?;
            let bytes = u32::try_from(Lines { row, stride: held.stride, height: rect.size.height }.span()).map_err(|_| Refusal::ValueOverflow)?;
            Lock { bitmap: this, size: rect.size, format, stride: held.stride, at: grid(held).shifted(across).row(rect.y), bytes, place: Place::Inside }
        }
        Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::View(_) | Pixels::Guest(_) => {
            let read = source::rows(ctx, API, this, rect)?;
            let block = placed(ctx, format, rect.size)?;
            let row = source::row_len(format, rect.size.width)?;
            for (line, y) in read.bytes.chunks(row.max(1)).zip(0..) {
                write(ctx, Va::new(grid(block).row(y)), line)?;
            }
            let bytes = grid(block).wrapped_area(rect.size.height);
            Lock { bitmap: this, size: rect.size, format, stride: block.stride, at: block.at, bytes, place: if access.write { Place::Back(rect) } else { Place::Copy } }
        }
    };
    bitmap_mut(ctx, API, this)?.locks = locks;
    retain(ctx, API, this)?;
    let addr = made(ctx, Object::Lock(lock))?;
    write(ctx, out, &addr.to_le_bytes())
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

/// ビットマップ `this` を `access` で据え付けて、写しのブロック `block` の据え付けの物を作る。
///
/// # 契約
/// - 拒む: 重ねられない据え付けは `AlreadyLocked`
/// - 後: 据え付けの物のポインタ。外すとブロックを返し、書いた画素は捨てる @test(sake::guests wicview::the_default_host_matches_windows)
pub(crate) fn attach(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, access: Access, size: Size, block: Held) -> Result<u32, Halt> {
    let bitmap = bitmap_at(ctx, api, this)?;
    let (format, locks) = (bitmap.format, bitmap.locks.locked(access)?);
    bitmap_mut(ctx, api, this)?.locks = locks;
    retain(ctx, api, this)?;
    let bytes = grid(block).wrapped_area(size.height);
    Ok(made(ctx, Object::Lock(Lock { bitmap: this, size, format, stride: block.stride, at: block.at, bytes, place: Place::Copy }))?)
}

/// 据え付けの方法の借りる状態。
fn locks<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { locks: windowscodecs, guest: Guest::new(env, process) }
}

impl calls::Holds for Windowscodecs {
    fn held(&self, at: u32) -> Option<calls::Held> {
        let Some(Object::Lock(lock)) = self.objects.kind_ref(at) else { return None };
        Some(calls::Held { size: (lock.size.width, lock.size.height), stride: lock.stride, bytes: lock.bytes, at: lock.at, format: guid_of(lock.format) })
    }
}
