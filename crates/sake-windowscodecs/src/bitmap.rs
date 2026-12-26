//! IWICBitmap とその据え付け (IWICBitmapLock)。
//!
//! 全て Windows 実機 (guest/wicbitmap.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 画素はプロセスのヒープのブロックに持つ。CreateBitmapFromSource の作り方で、源を初めて使うときに全て写すもの
//!   ([`Pixels::Pending`]) と、写さずに毎回源を読むもの ([`Pixels::View`]) もある。
//! - 書く据え付けは一つだけで、その間は CopyPixels も断る。ただし [`Pixels::View`] の CopyPixels は源を読むので断らない。
//! - 始まりがバイトの途中の据え付けと [`Pixels::View`] の据え付けは別のブロックに写しを作る。書く据え付けなら、外すときに
//!   ビットマップの画素へ書き戻す ([`Pixels::View`] の書き込みは捨てる)。
//! - WICCreateBitmapFromSection のビットマップ ([`Pixels::Section`]) は、共有メモリの読むだけの見え方を画素にする。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_image::{Format, Palette, Rect, Size};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::format::guid_of;
use super::foreign::{lazy, view};
use super::loads;
use super::needs;
use super::objects::{Halt, Object, add_ref, drop_reference, given, made, object, object_mut, palette_at, query_interface, read_many, release, replied, retain, settled, write};
use sake_windowscodecs_core::buffer::{aligned, span};
use sake_windowscodecs_core::lock::{Access, Locks};
use sake_windowscodecs_core::rect::inside;
use sake_windowscodecs_core::refusal::Refusal;
use super::source::{self, Rows, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, Flags, Offset};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;

/// IWICBitmap。並びは wincodec.h の宣言の順。
pub static IWICBITMAP: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmap",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::Lock", lock)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetPalette", set_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetResolution", set_resolution)),
    ],
};

/// IWICBitmapLock。並びは wincodec.h の宣言の順。
pub static IWICBITMAPLOCK: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapLock",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetSize", lock_get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetStride", lock_get_stride)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetDataPointer", lock_get_data_pointer)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapLock::GetPixelFormat", lock_get_pixel_format)),
    ],
};

/// ヒープのブロックに並べた画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// ブロックの先頭。
    #[save(1)]
    pub at: u32,
    /// 行の幅。
    #[save(2)]
    pub stride: u32,
}

/// ビットマップの画素の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Pixels {
    /// 自分のブロック。
    #[save(1)]
    Held(#[save(1)] Held),
    /// 初めて使うときに全て写す源 (参照を一つ持つ)。
    #[save(2)]
    Pending(#[save(1)] u32),
    /// 毎回読む源 (参照を一つ持つ)。
    #[save(3)]
    View(#[save(1)] u32),
    /// 共有メモリの見え方の中 (読むだけ)。
    #[save(4)]
    Section {
        /// 画素。
        #[save(1)]
        held: Held,
        /// 見え方の先頭。
        #[save(2)]
        view: u32,
    },
    /// ゲストの作った源を毎回読む (源の参照を一つ持つ)。
    #[save(9)]
    Guest(#[save(1)] u32),
}

/// ビットマップ。
#[derive(Clone, Debug, Save)]
pub(crate) struct Bitmap {
    /// 大きさ。
    #[save(1)]
    pub(super) size: Size,
    /// 画素の形式。
    #[save(2)]
    pub(super) format: Format,
    /// 横と縦の解像度 (double の小さい桁の語から)。
    #[save(3)]
    pub(super) resolution: [u32; 4],
    /// パレット。
    #[save(4)]
    pub(super) palette: Option<Palette>,
    /// 今の据え付け。
    #[save(5)]
    pub(super) locks: Locks,
    /// 画素の在りか。
    #[save(6)]
    pub(super) pixels: Pixels,
}

impl Bitmap {
    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: 源を持つビットマップならその一つ @test(sake::guests wicwrap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    pub(super) fn holds(&self) -> Vec<u32> {
        match self.pixels {
            // ゲストの作った源への参照は、Release がゲストを呼んで返す。
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Guest(_) => Vec::new(),
            Pixels::Pending(source) | Pixels::View(source) => vec![source],
        }
    }

    /// ゲストの作った源を毎回読むなら、その源。
    ///
    /// # 契約
    /// - 後: 他の在りかは `None` @test(sake::guests wicview::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    pub(super) const fn guest(&self) -> Option<u32> {
        match self.pixels {
            Pixels::Guest(source) => Some(source),
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::View(_) => None,
        }
    }

    /// CopyPixels ができるか。
    ///
    /// # 契約
    /// - 拒む: 書く据え付けの間は `AlreadyLocked`
    /// - 後: 読むだけの据え付けの間もできる @test(sake::guests wicbitmap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (拒む)
    pub(super) const fn readable(&self) -> Result<(), Refusal> {
        match self.locks {
            Locks::Free | Locks::Shared(_) => Ok(()),
            Locks::Exclusive => Err(Refusal::AlreadyLocked),
        }
    }
}

/// 据え付け。
#[derive(Clone, Debug, Save)]
pub(crate) struct Lock {
    /// 据え付けたビットマップ (参照を一つ持つ)。
    #[save(1)]
    bitmap: u32,
    /// 矩形の大きさ。
    #[save(2)]
    size: Size,
    /// 画素の形式。
    #[save(3)]
    format: Format,
    /// 行の幅。
    #[save(4)]
    stride: u32,
    /// 画素の先頭。
    #[save(5)]
    at: u32,
    /// 置き場のバイト数。
    #[save(6)]
    bytes: u32,
    /// 置き場。
    #[save(7)]
    place: Place,
}

/// 据え付けの置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Place {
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

impl Lock {
    /// 据え付けたビットマップ。
    ///
    /// # 契約
    /// - 後: 参照を一つ持つポインタ @test(sake::guests wicbitmap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    pub(super) const fn bitmap(&self) -> u32 {
        self.bitmap
    }
}

/// `this` のビットマップを、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: ビットマップでなければ `NotWicObject` で止まる
/// - 後: ビットマップを貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Bitmap, End>)]
fn bitmap_mut<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c mut Bitmap, End> {
    if let Object::Bitmap(bitmap) = object_mut(ctx, api, this)? { Ok(bitmap) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// `this` のビットマップ。
///
/// # 契約
/// - 拒む: ビットマップでなければ `NotWicObject` で止まる
/// - 後: ビットマップを貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn bitmap_at<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Bitmap, End> {
    if let Object::Bitmap(bitmap) = object(ctx, api, this)? { Ok(bitmap) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// 番地 `at` から `stride` おきの行の、`y` 行目の番地。
///
/// # 契約
/// - 後: 32 ビットの番地の計算 @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも
const fn row_at(held: Held, y: u32) -> u32 {
    held.at.wrapping_add(held.stride.wrapping_mul(y))
}

/// 自分のブロックのビットマップの矩形を読む。遅れて写すものは先に写す。
///
/// # 契約
/// - 前: `rect` はビットマップに収まる空でない矩形 @caller
/// - 拒む: 書く据え付けの間は `AlreadyLocked`、遅れて写せなければその答え
/// - 後: 詰めた行の画素 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 遅れて写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Rows, Halt>)]
pub(super) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect) -> Result<Rows, Halt> {
    let bitmap = bitmap_at(ctx, api, this)?;
    bitmap.readable()?;
    let format = bitmap.format;
    let held = loaded(ctx, api, this)?;
    loads::bitmap(ctx)?;
    let row = source::row_len(format, rect.size.width)?;
    let first = u64::from(rect.x).wrapping_mul(u64::from(format.bits()));
    // 始まりの画素を含むバイトから、終わりの画素を含むバイトまでを読む。
    let across = u32::try_from(first / 8).map_err(|_| Refusal::ValueOverflow)?;
    // 一画素が一バイトより小さければ、バイトの中の位置が残る。
    let inner = 8_u32.checked_div(u32::from(format.bits())).and_then(|each| rect.x.checked_rem(each)).absent(Absent::DividedByZero, 0);
    let long = source::row_len(format, rect.size.width.saturating_add(inner))?;
    let mut bytes = Vec::new();
    for y in rect.y..rect.y.saturating_add(rect.size.height) {
        let line = read_many(ctx, Va::new(row_at(held, y).wrapping_add(across)), long)?;
        let start = bytes.len();
        bytes.resize(start.saturating_add(row), 0);
        bytes.get_mut(start..).and_then(|target| sake_image::copy_row(format, &line, sake_image::Columns { x: inner, width: rect.size.width }, target)).ok_or(state("ビットマップの行"))?;
    }
    Ok(Rows { bytes, whole: first % 8 == 0 })
}

/// 自分のブロックの在りか。遅れて写すものは今写す。
///
/// # 契約
/// - 拒む: 源を読めなければその答えで、源を持ったまま残る。源を毎回読むビットマップは持ち主が先に分けるので `Internal`
/// - 後: 画素は自分のブロックにある @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<Held, Halt>)]
fn loaded(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Held, Halt> {
    load(ctx, api, this)?;
    match bitmap_at(ctx, api, this)?.pixels {
        Pixels::Held(held) | Pixels::Section { held, .. } => Ok(held),
        Pixels::Pending(_) | Pixels::View(_) | Pixels::Guest(_) => Err(state("ビットマップの画素").into()),
    }
}

/// 遅れて写すビットマップの画素・パレット・解像度を今写し、源の参照を返す。ほかのビットマップには何もしない。
///
/// # 契約
/// - 拒む: 源を読めなければその答えで、源を持ったまま残る
/// - 後: 遅れて写すものは残らない @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), Halt>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    let bitmap = bitmap_at(ctx, api, this)?;
    let Pixels::Pending(under) = bitmap.pixels else { return Ok(()) };
    let whole = bitmap.size.full();
    let copy = copied(ctx, api, under, whole)?;
    *bitmap_mut(ctx, api, this)? = copy;
    drop_reference(ctx, api, under)?;
    Ok(())
}

/// 源の矩形を写した新しいビットマップ (まだ物にしていない)。
///
/// # 契約
/// - 前: `rect` は源の大きさに収まる空でない矩形 @caller
/// - 拒む: 源を読めなければその答え。索引の形式の源にパレットが無ければ `PaletteUnavailable`、画素を置けなければ `OutOfMemory`
/// - 後: 行の幅は 4 の倍数で、解像度は源のもの。パレットは索引の形式だけ写す @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Bitmap, Halt>)]
pub(super) fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32, rect: Rect) -> Result<Bitmap, Halt> {
    let facts = source::facts(ctx, api, under)?;
    let palette = carried(ctx, api, under)?;
    let read = source::rows(ctx, api, under, rect)?;
    let row = source::row_len(facts.format, rect.size.width)?;
    let pixels = Pixels::Held(placed(ctx, facts.format, rect.size)?);
    let bitmap = Bitmap { size: rect.size, format: facts.format, resolution: facts.resolution, palette, locks: Locks::Free, pixels };
    if let Pixels::Held(held) = bitmap.pixels {
        for (line, y) in read.bytes.chunks(row.max(1)).zip(0..) {
            write(ctx, Va::new(row_at(held, y)), line)?;
        }
    }
    Ok(bitmap)
}

/// 源から引き継ぐパレット。
///
/// # 契約
/// - 拒む: 索引の形式の源にパレットが無ければ `PaletteUnavailable`
/// - 後: 索引の形式ならそのパレット、ほかの形式は `None` @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 遅れて写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<Option<Palette>, Halt>)]
pub(super) fn carried(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, under: u32) -> Result<Option<Palette>, Halt> {
    if matches!(source::facts(ctx, api, under)?.format, Format::Index(_)) { source::palette(ctx, api, under).map(Some) } else { Ok(None) }
}

/// 大きさ `size` の 0 の画素のブロック。
///
/// # 契約
/// - 拒む: 全体が 2^32 バイト以上なら `ValueOverflow`、ブロックを取れなければ `OutOfMemory`
/// - 後: 行の幅が 4 の倍数の 0 のブロック @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Format, Size) -> Result<Held, Halt>)]
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, format: Format, size: Size) -> Result<Held, Halt> {
    let stride = aligned(format.row_bytes(size.width))?;
    held(ctx, stride, u64::from(stride).wrapping_mul(u64::from(size.height)))
}

/// 行の幅 `stride` の、`bytes` バイトの 0 のブロック。
///
/// # 契約
/// - 拒む: 2^32 バイト以上なら `ValueOverflow`、ブロックを取れなければ `OutOfMemory`
/// - 後: 0 のブロック @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u64) -> Result<Held, Halt>)]
pub(super) fn held(ctx: &mut Ctx<'_, '_, Windowscodecs>, stride: u32, bytes: u64) -> Result<Held, Halt> {
    let bytes = u32::try_from(bytes).map_err(|_| Refusal::ValueOverflow)?;
    let at = ctx.heap_alloc_zeroed(bytes)?.ok_or(Refusal::OutOfMemory)?;
    Ok(Held { at, stride })
}

/// 消したビットマップのブロックを返す。
///
/// # 契約
/// - 拒む: 持っていたブロックが使っているブロックでなければ `Internal`
/// - 後: 自分のブロックはヒープに戻る @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープは使っていない番地に何もしない。止まるので続きは無い
///
/// 篩型で絞らない: 物はどれでも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &Bitmap) -> Result<(), End>)]
pub(super) fn discard(ctx: &mut Ctx<'_, '_, Windowscodecs>, bitmap: &Bitmap) -> Result<(), End> {
    match bitmap.pixels {
        Pixels::Held(held) => returned(ctx, held.at),
        Pixels::Section { view, .. } => needs::unmap(ctx, view),
        Pixels::Pending(_) | Pixels::View(_) | Pixels::Guest(_) => Ok(()),
    }
}

/// 自分で取ったブロックを返す。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `Internal`
/// - 後: ブロックはヒープに戻る @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープは使っていない番地に何もしない。止まるので続きは無い
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> Result<(), End>)]
fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, at: u32) -> Result<(), End> {
    ctx.heap_return(at, "ビットマップのブロック")
}

/// 消した据え付けを外す: 書き戻し、別のブロックを返す。
///
/// # 契約
/// - 拒む: 据え付けたビットマップが無ければ `End`
/// - 後: ビットマップの据え付けが一つ減る。別のブロックに書いた画素は、自分のブロックのビットマップへ写す @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き戻す途中で止まる
///
/// 篩型で絞らない: 物はどれでも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &Lock) -> Result<(), End>)]
pub(super) fn unlock(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, lock: &Lock) -> Result<(), End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 物はどれでも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &Lock, Rect, Held) -> Result<(), Halt>)]
fn written_back(ctx: &mut Ctx<'_, '_, Windowscodecs>, lock: &Lock, rect: Rect, held: Held) -> Result<(), Halt> {
    let row = source::row_len(lock.format, rect.size.width)?;
    let end = source::row_len(lock.format, rect.x.saturating_add(rect.size.width))?;
    let from = Held { at: lock.at, stride: lock.stride };
    for (line, y) in (0..rect.size.height).zip(rect.y..) {
        let read = read_many(ctx, Va::new(row_at(from, line)), row)?;
        let mut target = read_many(ctx, Va::new(row_at(held, y)), end)?;
        sake_image::paste_row(lock.format, &read, sake_image::Columns { x: rect.x, width: rect.size.width }, &mut target).ok_or(state("据え付けの行"))?;
        write(ctx, Va::new(row_at(held, y)), &target)?;
    }
    Ok(())
}

/// IWICBitmap::Lock。
///
/// # 契約
/// - 拒む: ビットマップでない物なら `End`。矩形を読めないか出力先に書けなければ access violation
/// - 後: 出力先の NULL と読み書きの旗の無い語は E_INVALIDARG、矩形は CopyPixels と同じ規則、書く据え付けか書こうとする据え付けがあれば WINCODEC_ERR_ALREADYLOCKED。共有メモリのビットマップを書く据え付けは E_ACCESSDENIED。他は据え付けの物を書いて S_OK @test(sake::guests wicsection::the_default_host_matches_windows) @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows) @kani(wic_locks_exclude_writers)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え付けた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え付けた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, u32, Va) -> Result<(), Halt>)]
fn locked(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, rect: Va, flags: u32, out: Va) -> Result<(), Halt> {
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
    let first = u64::from(rect.x).wrapping_mul(u64::from(format.bits()));
    let lock = match bitmap_at(ctx, API, this)?.pixels {
        Pixels::Held(held) | Pixels::Section { held, .. } if first % 8 == 0 => {
            let across = u32::try_from(first / 8).map_err(|_| Refusal::ValueOverflow)?;
            let bytes = u32::try_from(span(row, held.stride, rect.size.height)).map_err(|_| Refusal::ValueOverflow)?;
            Lock { bitmap: this, size: rect.size, format, stride: held.stride, at: row_at(held, rect.y).wrapping_add(across), bytes, place: Place::Inside }
        }
        Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::View(_) | Pixels::Guest(_) => {
            let read = source::rows(ctx, API, this, rect)?;
            let block = placed(ctx, format, rect.size)?;
            let row = source::row_len(format, rect.size.width)?;
            for (line, y) in read.bytes.chunks(row.max(1)).zip(0..) {
                write(ctx, Va::new(row_at(block, y)), line)?;
            }
            let bytes = block.stride.wrapping_mul(rect.size.height);
            Lock { bitmap: this, size: rect.size, format, stride: block.stride, at: block.at, bytes, place: if access.write { Place::Back(rect) } else { Place::Copy } }
        }
    };
    bitmap_mut(ctx, API, this)?.locks = locks;
    retain(ctx, API, this)?;
    let addr = made(ctx, Object::Lock(lock))?;
    write(ctx, out, &addr.to_le_bytes())
}

/// ビットマップ `this` を `access` で据え付けて、写しのブロック `block` の据え付けの物を作る。
///
/// # 契約
/// - 拒む: 重ねられない据え付けは `AlreadyLocked`
/// - 後: 据え付けの物のポインタ。外すとブロックを返し、書いた画素は捨てる @test(sake::guests wicview::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作る途中で止まる
///
/// 篩型で絞らない: 引数はどの値でも (受け取って処理するだけ)
pub(super) fn attach(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, access: Access, size: Size, block: Held) -> Result<u32, Halt> {
    let bitmap = bitmap_at(ctx, api, this)?;
    let (format, locks) = (bitmap.format, bitmap.locks.locked(access)?);
    bitmap_mut(ctx, api, this)?.locks = locks;
    retain(ctx, api, this)?;
    let bytes = block.stride.wrapping_mul(size.height);
    Ok(made(ctx, Object::Lock(Lock { bitmap: this, size, format, stride: block.stride, at: block.at, bytes, place: Place::Copy }))?)
}

/// IWICBitmap::SetPalette。
///
/// # 契約
/// - 拒む: ビットマップでない物と、パレットでないポインタなら `End`
/// - 後: NULL は E_INVALIDARG。他はパレットの写しを持って S_OK (据え付けの間でもよい) @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 遅れて写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(crate) fn set_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, palette): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IWICBitmap::SetPalette";
    if let Some(source) = lazy::source_of(ctx, this.0) {
        return replied(lazy::fill(ctx, source, this.0, lazy::Use::SetPalette(palette.0)));
    }
    settled(palette_at(ctx, API, palette.0).and_then(|palette| {
        load(ctx, API, this.0)?;
        bitmap_mut(ctx, API, this.0)?.palette = Some(palette);
        Ok(())
    }))
}

/// IWICBitmap::SetResolution。
///
/// # 契約
/// - 拒む: ビットマップでない物なら `End`
/// - 後: どの値でも横と縦の解像度にして S_OK (据え付けの間でもよい) @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 遅れて写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End>)]
pub(crate) fn set_resolution(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, x0, x1, y0, y1): (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End> {
    const API: &str = "IWICBitmap::SetResolution";
    if let Some(source) = lazy::source_of(ctx, this.0) {
        return replied(lazy::fill(ctx, source, this.0, lazy::Use::Resolution([x0.0, x1.0, y0.0, y1.0])));
    }
    settled(load(ctx, API, this.0).and_then(|()| {
        bitmap_mut(ctx, API, this.0)?.resolution = [x0.0, x1.0, y0.0, y1.0];
        Ok(())
    }))
}

/// `this` の据え付け。
///
/// # 契約
/// - 拒む: 据え付けでなければ `NotWicObject` で止まる
/// - 後: 据え付けの写し @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn lock_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Lock, End> {
    if let Object::Lock(lock) = object(ctx, api, this)? { Ok(lock.clone()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// IWICBitmapLock::GetSize。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は矩形の幅と高さを書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn lock_get_size(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, width, height): (ComObject, Va, Va)) -> Result<Reply, End> {
    let lock = lock_at(ctx, "IWICBitmapLock::GetSize", this.0)?;
    settled(given(width).and(given(height)).and_then(|()| {
        write(ctx, width, &lock.size.width.to_le_bytes())?;
        write(ctx, height, &lock.size.height.to_le_bytes())
    }))
}

/// IWICBitmapLock::GetStride。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は行の幅を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn lock_get_stride(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let lock = lock_at(ctx, "IWICBitmapLock::GetStride", this.0)?;
    settled(given(out).and_then(|()| write(ctx, out, &lock.stride.to_le_bytes())))
}

/// IWICBitmapLock::GetDataPointer。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は置き場のバイト数と先頭を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @kani(wic_buffers_hold_the_rows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn lock_get_data_pointer(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, size, data): (ComObject, Va, Va)) -> Result<Reply, End> {
    let lock = lock_at(ctx, "IWICBitmapLock::GetDataPointer", this.0)?;
    settled(given(size).and(given(data)).and_then(|()| {
        write(ctx, size, &lock.bytes.to_le_bytes())?;
        write(ctx, data, &lock.at.to_le_bytes())
    }))
}

/// IWICBitmapLock::GetPixelFormat。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `End`。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は形式の GUID を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn lock_get_pixel_format(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let lock = lock_at(ctx, "IWICBitmapLock::GetPixelFormat", this.0)?;
    settled(given(out).and_then(|()| write(ctx, out, &guid_of(lock.format))))
}
