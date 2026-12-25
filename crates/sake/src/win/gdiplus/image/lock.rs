//! 絵の画素をゲストに貸し出す GdipBitmapLockBits と、返す GdipBitmapUnlockBits。
//!
//! 頼まれた色の並びが絵と同じなら画素の番地をそのまま渡し、違えば確保したブロックか呼び元の置き場所との間で変換する。返すときの幅・
//! 色の並び・番地は、高さと左上の他は貸したときの記録でなく、呼び元の渡す記述から読む (guest/gdiplock.golden)。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::image::Image;
use crate::win::gdiplus::image::convert::Way;
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::palette::Palette;
use crate::win::gdiplus::image::sheet::{self, Loan, Plane};
use crate::win::gdiplus::image::turn::{self, Side};
use crate::win::gdiplus::needs;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;

/// 貸し出しの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipBitmapLockBits", lock_bits),
    api!(Gdiplus, "GdipBitmapUnlockBits", unlock_bits),
];

/// 読むための貸し出し (ImageLockModeRead)。
const READ: u32 = 1;
/// 書くための貸し出し (ImageLockModeWrite)。
const WRITE: u32 = 2;
/// 呼び元の置き場所を使う貸し出し (ImageLockModeUserInputBuf)。
const MINE: u32 = 4;
/// 貸し出しの印の最大。これより上のビットは拒む。
const MOST_FLAGS: u32 = 0xffff;
/// 記述の終わりの語の、GDI+ がブロックを確保した印。
const MADE: u32 = 0x1_0000;

/// ゲストに渡す記述 (`BitmapData`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lent {
    /// 幅。
    width: u32,
    /// 高さ。
    height: u32,
    /// 行の幅。
    stride: u32,
    /// 色の並びの番号。
    format: u32,
    /// 始めの行の番地。
    scan0: u32,
    /// 貸し出しの印と [`MADE`]。
    kept: u32,
}

impl Lent {
    /// ゲストのメモリの語の並びから。
    ///
    /// # 契約
    /// - 後: 語の並びの順の欄
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn([u32; 6]) -> Lent)]
    const fn of([width, height, stride, format, scan0, kept]: [u32; 6]) -> Lent {
        Lent { width, height, stride, format, scan0, kept }
    }

    /// ゲストのメモリの語の並び。
    ///
    /// # 契約
    /// - 後: [`Lent::of`] の逆
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(Lent) -> [u32; 6])]
    const fn words(self) -> [u32; 6] {
        [self.width, self.height, self.stride, self.format, self.scan0, self.kept]
    }

    /// 記述の画素を、並び `format` とみなした片側。番号の色は並びの初めのパレットで決まる。
    ///
    /// # 契約
    /// - 後: 左上から始まる、記述の大きさの画素 @test(sake::guests gdiplock::the_default_host_matches_windows)
    fn side(self, format: PixelFormat) -> Side {
        let plane = Plane { format, width: self.width, height: self.height, stride: self.stride, scan0: self.scan0 };
        Side { plane, corner: (0, 0), palette: Palette::of(format) }
    }
}

/// 幅と高さが正で、`plane` に収まる長方形 `words` (左, 上, 幅, 高さ) の、貸し出しと幅。
///
/// # 契約
/// - 拒む: 長方形の値が負か、大きさが 0 か、画素の外に出れば `None`
/// - 後: 左上・高さと、幅。長方形は画素の中にある @kani(gdiplus_texture_parts) @test(sake::guests gdiplock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はゲストの値でどの値でも
#[flux_rs::spec(fn(&Plane, [u32; 4]) -> Option<(Loan, u32)>)]
pub(super) fn inside(plane: &Plane, words: [u32; 4]) -> Option<(Loan, u32)> {
    let [x, y, width, height] = words;
    let (right, bottom) = (x.checked_add(width)?, y.checked_add(height)?);
    if width == 0 || height == 0 || right > plane.width || bottom > plane.height { None } else { Some((Loan { x, y, height }, width)) }
}

/// `plane` の全体。
///
/// # 契約
/// - 後: 左上は (0, 0) で、幅は全て。高さは、行の幅との積が 31 ビットに収まる最大で止める @test(sake::guests gdipbusy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも
#[flux_rs::spec(fn(&Plane) -> (Loan, u32))]
fn whole_area(plane: &Plane) -> (Loan, u32) {
    let most = i32::MAX.cast_unsigned().checked_div(plane.stride.cast_signed().unsigned_abs());
    (Loan { x: 0, y: 0, height: most.map_or(plane.height, |most| plane.height.min(most)) }, plane.width)
}

/// 記述 `lent` を `out` へ書いて `status` を返す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 記述を書いて `status`。書けなければ access violation @test(sake::guests gdiplock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn give_lent(ctx: &mut Ctx<'_, '_, Gdiplus>, status: Status, (lent, out): (Lent, Va)) -> Result<Reply, End> {
    let words = lent.words().map(u32::to_le_bytes);
    Ok(ctx.write_or_raise(out, words.as_flattened())?.err().unwrap_or(status.reply()))
}

/// `GdipBitmapLockBits(絵, 長方形, 印, 色の並び, 記述)`。
///
/// # 契約
/// - 拒む: [`sheet::sole_sheet`] と [`turn::turn_area`] の拒むもの
/// - 後: 絵か記述が NULL なら InvalidParameter。他は、拒むときも先に [`sheet::sole_sheet`] で画素を分け、貸し出していれば WrongState (か Win32Error)、長方形が正しくないか、印が [`MOST_FLAGS`] を超えるか、絵と違う四色か GDI+ に無い並びなら InvalidParameter で記述に触れない。絵と同じ並びで、バイトの境から始まり、呼び元の置き場所を使わないなら、画素の番地と行の幅を渡す。他は呼び元の置き場所か確保したブロックを渡し、読む貸し出しなら変換して埋める (変換の無い並びなら、記述を書いた後に InvalidParameter で、貸し出さない)。ブロックの大きさが 31 ビットに収まらなければ ValueOverflow、確保できなければ OutOfMemory で、行の幅と番地には触れない @test(sake::guests gdiplock::the_default_host_matches_windows) @test(sake::guests gdipbusy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 変換の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, u32, u32, Va)) -> Result<Reply, End>)]
fn lock_bits(ctx: &mut Ctx<'_, '_, Gdiplus>, (bitmap, rect, flags, code, out): (u32, Va, u32, u32, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let key = match sheet::sole_sheet(ctx, "GdipBitmapLockBits", bitmap)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let sheet = sheet::sheet_at(ctx, key)?;
    if sheet.loan.is_some() {
        return Ok(sheet.busy.reply());
    }
    let (plane, palette) = (sheet.plane, sheet.palette.clone());
    let area = if rect.get() == 0 {
        Some(whole_area(&plane))
    } else {
        match ctx.read_or_raise::<[u32; 4]>(rect)? {
            Ok(words) => inside(&plane, words),
            Err(reply) => return Ok(reply),
        }
    };
    let format = PixelFormat::of(code).filter(|format| format.lends() || (*format == plane.format && format.has_size()));
    let (Some((loan, width)), Some(format), true) = (area, format, flags <= MOST_FLAGS) else { return Ok(Status::InvalidParameter.reply()) };
    let height = loan.height;
    let mut lent = match ctx.read_or_raise::<[u32; 6]>(out)? {
        Ok(words) => Lent { width, height, format: code, kept: flags, ..Lent::of(words) },
        Err(reply) => return Ok(reply),
    };
    let (start, before) = plane.place(loan.x, loan.y);
    if flags & MINE == 0 {
        if format == plane.format && before == 0 {
            sheet::sheet_mut(ctx, key)?.loan = Some(loan);
            return give_lent(ctx, Status::Ok, (Lent { stride: plane.stride, scan0: start.get(), ..lent }, out));
        }
        let Some((stride, size)) = sheet::packed_size(format, width, height) else { return give_lent(ctx, Status::ValueOverflow, (lent, out)) };
        let Some(scan0) = sheet::pixel_block(ctx, size)? else { return give_lent(ctx, Status::OutOfMemory, (lent, out)) };
        lent = Lent { stride, scan0, kept: flags | MADE, ..lent };
    }
    if flags & READ != 0 {
        let from = Side { plane, corner: (loan.x, loan.y), palette };
        match turn::turn_area(ctx, Way::Read, (&from, &lent.side(format)), (width, height))? {
            Ok(true) => {}
            Ok(false) => return give_lent(ctx, Status::InvalidParameter, (lent, out)),
            Err(reply) => return Ok(reply),
        }
    }
    sheet::sheet_mut(ctx, key)?.loan = Some(loan);
    give_lent(ctx, Status::Ok, (lent, out))
}

/// 記述 `lent` の画素を、番号 `key` の画素の `loan` から書き戻す。
///
/// # 契約
/// - 拒む: 記述の並びが GDI+ に無ければ `UnknownReturn`、記述の幅が絵の外に出れば `ReturnOutside`、[`turn::turn_area`] の拒むもの
/// - 後: 記述の幅と、貸したときの高さの分だけ変換して書いて Ok、変換の無い並びなら何も書かずに InvalidParameter。触れられなければ access violation の答え @test(sake::guests gdiplock::the_default_host_matches_windows) @test(sake::guests gdipbusy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 変換の途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, (Loan, Lent)) -> Result<Reply, End>)]
fn write_back(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, key: u32, (loan, lent): (Loan, Lent)) -> Result<Reply, End> {
    let Some(format) = PixelFormat::of(lent.format) else { return Err(unsupported(api, GdiplusCase::UnknownReturn)) };
    let sheet = sheet::sheet_at(ctx, key)?;
    let to = Side { plane: sheet.plane, corner: (loan.x, loan.y), palette: sheet.palette.clone() };
    let fits = |start: u32, length: u32, most: u32| start.checked_add(length).is_some_and(|end| end <= most);
    if !fits(loan.x, lent.width, to.plane.width) || !fits(loan.y, loan.height, to.plane.height) {
        return Err(unsupported(api, GdiplusCase::ReturnOutside));
    }
    Ok(match turn::turn_area(ctx, Way::Write, (&lent.side(format), &to), (lent.width, loan.height))? {
        Ok(true) => Status::Ok.reply(),
        Ok(false) => Status::InvalidParameter.reply(),
        Err(reply) => reply,
    })
}

/// `GdipBitmapUnlockBits(絵, 記述)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`write_back`] の拒むもの、記述の印に [`MADE`] があって番地が貸し出したブロックでなければ `UnknownReturn`
/// - 後: 絵か記述が NULL なら InvalidParameter。貸し出していなければ Win32Error で、その画素の貸し出している間の答えも Win32Error になる。他は貸し出しを終え、記述の印に書く印と、[`MADE`] か [`MINE`] があれば [`write_back`] の答え、無ければ書かずに Ok。[`MADE`] があればブロックを返す。分け合う写しからも返せる @test(sake::guests gdiplock::the_default_host_matches_windows) @test(sake::guests gdipbusy::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き戻す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn unlock_bits(ctx: &mut Ctx<'_, '_, Gdiplus>, (bitmap, data): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipBitmapUnlockBits";
    if data.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let key = match objects::held_object::<Image>(ctx, API, bitmap)? {
        Ok(image) => image.sheet,
        Err(status) => return Ok(status.reply()),
    };
    let sheet = sheet::sheet_mut(ctx, key)?;
    let Some(loan) = sheet.loan else {
        sheet.busy = Status::Win32Error;
        return Ok(Status::Win32Error.reply());
    };
    let lent = match ctx.read_or_raise::<[u32; 6]>(data)? {
        Ok(words) => Lent::of(words),
        Err(reply) => return Ok(reply),
    };
    let made = lent.kept & MADE != 0;
    if made && !ctx.dll().pixels.contains(&lent.scan0) {
        return Err(unsupported(API, GdiplusCase::UnknownReturn));
    }
    sheet::sheet_mut(ctx, key)?.loan = None;
    let apart = lent.kept & (MADE | MINE) != 0;
    let answer = if apart && lent.kept & WRITE != 0 { write_back(ctx, API, key, (loan, lent))? } else { Status::Ok.reply() };
    if made {
        needs::heap_free(ctx, lent.scan0)?;
        ctx.dll_mut().pixels.remove(&lent.scan0);
    }
    Ok(answer)
}
