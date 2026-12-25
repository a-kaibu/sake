//! 絵の画素の持ち方。
//!
//! 画素はゲストのメモリにあり、呼び元の画素をそのまま使う絵と、GDI+ が確保した画素を使う絵がある。写し (GdipCloneImage) は同じ画素を
//! 分け合い、どちらかを書くか貸し出そうとしたときに、その絵の分だけを新しく確保して分かれる (guest/gdipshare.golden)。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use std::collections::BTreeMap;

use sake::end::{Broken, End};
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use sake::win::error::WinError;
use crate::Gdiplus;
use crate::image::Image;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use crate::needs;
use sake::svc::files::FileKey;
use crate::objects;
use crate::status::{Answer, Status};

/// GDI+ が画素を持つ絵の、幅と高さの最大。
const MOST_SIDE: u32 = 0x01ff_ffff;

/// ゲストのメモリに並ぶ画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Plane {
    /// 色の並び。
    #[save(1)]
    pub(crate) format: PixelFormat,
    /// 幅。
    #[save(2)]
    pub(crate) width: u32,
    /// 高さ。
    #[save(3)]
    pub(crate) height: u32,
    /// 行の幅 (バイト)。下から上へ並ぶ画素では負の数。
    #[save(4)]
    pub(crate) stride: u32,
    /// 始めの行の番地。
    #[save(5)]
    pub(crate) scan0: u32,
}

impl Plane {
    /// 行 `y` の、横 `x` 番目の画素を含むバイトの番地と、そのバイトの中で前にある画素の数。
    ///
    /// # 契約
    /// - 後: 番地は 32 ビットで回る。画素が 8 ビット以上なら前にある画素は無い @kani(gdiplus_pixel_places)
    ///
    /// 篩型で絞らない: 位置はどの値でも (番地は 32 ビットで回る)
    pub(crate) fn place(&self, x: u32, y: u32) -> (Va, u32) {
        let bits = self.format.bits();
        let (bytes, before) = if bits < 8 { (x / self.format.in_byte(), x % self.format.in_byte()) } else { (x.wrapping_mul(bits / 8), 0) };
        (Va::new(self.scan0.wrapping_add(y.wrapping_mul(self.stride)).wrapping_add(bytes)), before)
    }

    /// 並んだ `count` 個の画素の占めるバイト数。
    ///
    /// # 契約
    /// - 後: 端のバイトを切り上げた数 @kani(gdiplus_pixel_places)
    ///
    /// 篩型で絞らない: 数はどの値でも (64 ビットで数える)
    pub(crate) fn span(&self, count: u32) -> usize {
        let bits = self.format.bits();
        if bits < 8 { host_len(count.div_ceil(self.format.in_byte().get())) } else { host_len(count).saturating_mul(host_len(bits / 8)) }
    }
}

/// 幅 `width`、高さ `height` の画素を上から並べるときの、行の幅と全体のバイト数。
///
/// # 契約
/// - 拒む: 行のビット数か全体のバイト数が 32 ビットの正の整数に収まらなければ `None` @kani(gdiplus_pixel_places) @test(sake::guests gdipbusy::the_default_host_matches_windows)
/// - 後: 行の幅は、画素の入る最小の 4 の倍数
///
/// 篩型で絞らない: 大きさはゲストの値でどの値でも
pub(crate) fn packed_size(format: PixelFormat, width: u32, height: u32) -> Option<(u32, u32)> {
    let bits = i32::try_from(width).ok()?.checked_mul(format.bits().cast_signed())?.checked_add(31)?;
    let stride = (bits / 32).checked_mul(4)?;
    let size = stride.checked_mul(i32::try_from(height).ok()?)?;
    Some((stride.cast_unsigned(), size.cast_unsigned()))
}

/// 貸し出している長方形の左上と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Loan {
    /// 左端。
    #[save(1)]
    pub(crate) x: u32,
    /// 上端。
    #[save(2)]
    pub(crate) y: u32,
    /// 高さ。
    #[save(3)]
    pub(crate) height: u32,
}

/// ファイルか流れから読んだ絵の、画素の他の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Source {
    /// `GdipGetImageFlags` の答え。
    #[save(1)]
    pub(crate) flags: u32,
    /// 絵が参照を持つ流れ。
    #[save(2)]
    pub(crate) stream: u32,
    /// 持っている参照の数。
    #[save(3)]
    pub(crate) holds: u32,
    /// ファイルから読んだ絵が開いたまま持つファイル。
    #[save(4, absent = None)]
    pub(crate) file: Option<FileKey>,
}

/// 絵が分け合う画素とパレット。
#[derive(Debug, Save)]
pub(crate) struct Sheet {
    /// 画素。
    #[save(1)]
    pub(crate) plane: Plane,
    /// パレット。
    #[save(2)]
    pub(crate) palette: Palette,
    /// 貸し出している長方形。
    #[save(3)]
    pub(crate) loan: Option<Loan>,
    /// 貸し出している間の答え。貸し出していない画素を一度でも返されると、WrongState から Win32Error に変わったままになる。
    #[save(4)]
    pub(crate) busy: Status,
    /// 分け合う絵の数。
    #[save(5)]
    users: u32,
    /// GDI+ が確保した画素か。
    #[save(6)]
    owned: bool,
    /// ファイルか流れから読んだ絵の値。
    #[save(7, absent = None)]
    pub(crate) source: Option<Source>,
}

/// 番号ごとの [`Sheet`]。
#[derive(Debug, Default, Save)]
pub(crate) struct Sheets {
    /// 番号と中身。
    #[save(1)]
    held: BTreeMap<u32, Sheet>,
    /// これまでに作った数。次の番号になる。
    #[save(2)]
    made: u32,
}

impl Sheets {
    /// 全て捨てる (GDI+ が終わるとき)。
    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }
}

/// 番号 `key` の画素が表に無いときの失敗。
pub(crate) const fn lost() -> End {
    End::Broken(Broken::State("絵の画素が表に無い"))
}

/// 番号 `key` の画素。
///
/// # 契約
/// - 拒む: 表に無ければ内部の不変条件の違反
/// - 後: その画素 @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(crate) fn sheet_at<'ctx>(ctx: &'ctx Ctx<'_, '_, Gdiplus>, key: u32) -> Result<&'ctx Sheet, End> {
    ctx.dll().sheets.held.get(&key).ok_or(lost())
}

/// 番号 `key` の画素を書き換えるために借りる。
///
/// # 契約
/// - 拒む: 表に無ければ内部の不変条件の違反
/// - 後: その画素 @test(sake::guests gdiplock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<&mut Sheet, End>)]
pub(crate) fn sheet_mut<'ctx>(ctx: &'ctx mut Ctx<'_, '_, Gdiplus>, key: u32) -> Result<&'ctx mut Sheet, End> {
    ctx.dll_mut().sheets.held.get_mut(&key).ok_or(lost())
}

/// ポインタ `handle` の絵の画素。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`sheet_at`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は絵の画素 @test(sake::guests gdipbmp::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
pub(crate) fn held_sheet<'ctx>(ctx: &'ctx Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<&'ctx Sheet, Status>, End> {
    match objects::held_object::<Image>(ctx, api, handle)? {
        Ok(image) => Ok(Ok(sheet_at(ctx, image.sheet)?)),
        Err(status) => Ok(Err(status)),
    }
}

/// 新しい画素 `plane` を表に加える。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut` の `End`
/// - 後: 一つの絵が使う、貸し出していない画素の番号 @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はこれまでに作った数
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Plane, Palette, bool)) -> Result<u32, End>)]
pub(crate) fn add_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (plane, palette, owned): (Plane, Palette, bool)) -> Result<u32, End> {
    let sheets = &mut ctx.dll_mut().sheets;
    let key = sheets.made;
    let Some(next) = key.checked_add(1) else { return Err(unsupported(api, GdiplusCase::ObjectsRunOut)) };
    sheets.made = next;
    sheets.held.insert(key, Sheet { plane, palette, loan: None, busy: Status::WrongState, users: 1, owned, source: None });
    Ok(key)
}

/// 番号 `key` の画素を分け合う絵を一つ増やす。
///
/// # 契約
/// - 拒む: 表に無いか、数が尽きれば内部の不変条件の違反
/// - 後: 数が一つ増える @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<(), End>)]
pub(crate) fn share_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, key: u32) -> Result<(), End> {
    let sheet = sheet_mut(ctx, key)?;
    let Some(users) = sheet.users.checked_add(1) else { return Err(lost()) };
    sheet.users = users;
    Ok(())
}

/// 番号 `key` の画素を分け合う絵を一つ減らす。
///
/// # 契約
/// - 拒む: 表に無ければ内部の不変条件の違反、[`needs::heap_free`] の拒むもの
/// - 後: 絵が無くなれば表から消し、GDI+ が確保した画素なら返す。色の並びを替えて貸し出したままのブロックは、GDI+ が終わるまで残る @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを返す途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<(), End>)]
pub(crate) fn leave_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, key: u32) -> Result<(), End> {
    let sheet = sheet_mut(ctx, key)?;
    if let Some(users) = sheet.users.checked_sub(1).filter(|users| *users != 0) {
        sheet.users = users;
        return Ok(());
    }
    let block = if sheet.owned { Some(sheet.plane.scan0) } else { None };
    let source = ctx.dll_mut().sheets.held.remove(&key).and_then(|sheet| sheet.source);
    if let Some(source) = source {
        for _ in 0..source.holds {
            needs::count_stream(ctx, "GdipDisposeImage", source.stream, false)?;
        }
        if let Some(file) = source.file {
            needs::close_file(ctx, file);
        }
    }
    match block {
        Some(block) => {
            needs::heap_free(ctx, block)?;
            ctx.dll_mut().pixels.remove(&block);
            Ok(())
        }
        None => Ok(()),
    }
}

/// 並び `format`、幅 `width`、高さ `height` の画素のメモリを確保する。
///
/// # 契約
/// - 拒む: [`needs::heap_alloc`] の拒むもの
/// - 後: 上から 4 の倍数の行の幅で並ぶ、全て 0 の画素。並びに画素の大きさが無いか、幅か高さが 0 か [`MOST_SIDE`] を超えるか、[`packed_size`] が拒めば `None`。確保できなくても `None` で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY @test(sake::guests gdipshare::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保の途中で止まる
///
/// 篩型で絞らない: 大きさはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, PixelFormat, (u32, u32)) -> Result<Option<Plane>, End>)]
pub(crate) fn fresh_plane(ctx: &mut Ctx<'_, '_, Gdiplus>, format: PixelFormat, (width, height): (u32, u32)) -> Result<Option<Plane>, End> {
    let sides = 1..=MOST_SIDE;
    if !format.has_size() || !sides.contains(&width) || !sides.contains(&height) {
        return Ok(None);
    }
    let Some((stride, size)) = packed_size(format, width, height) else { return Ok(None) };
    Ok(pixel_block(ctx, size)?.map(|scan0| Plane { format, width, height, stride, scan0 }))
}

/// 画素のブロックを `size` バイト確保する。
///
/// # 契約
/// - 拒む: [`needs::heap_alloc`] の拒むもの
/// - 後: 全て 0 のブロック。確保できなければ `None` で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY @test(sake::guests gdiplock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保の途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<Option<u32>, End>)]
pub(crate) fn pixel_block(ctx: &mut Ctx<'_, '_, Gdiplus>, size: u32) -> Result<Option<u32>, End> {
    let Some(block) = needs::heap_alloc(ctx, size, true)? else {
        ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
        return Ok(None);
    };
    ctx.dll_mut().pixels.insert(block);
    Ok(Some(block))
}

/// ポインタ `handle` の絵に描くための、その絵だけが使う画素の並びとパレット。
///
/// # 契約
/// - 拒む: [`sole_sheet`] の拒むもの
/// - 後: [`sole_sheet`] の画素。貸し出していれば GenericError の答え @test(sake::guests gdipbusy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<(Plane, Palette), Reply>, End>)]
pub(crate) fn open_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<(Plane, Palette), Reply>, End> {
    let key = match sole_sheet(ctx, api, handle)? {
        Ok(key) => key,
        Err(reply) => return Ok(Err(reply)),
    };
    let sheet = sheet_at(ctx, key)?;
    Ok(if sheet.loan.is_some() { Err(Status::GenericError.reply()) } else { Ok((sheet.plane, sheet.palette.clone())) })
}

/// ポインタ `handle` の絵だけが使う画素の番号。写しと分け合っていれば、先に分ける。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、呼び元の画素が [`MOST_SIDE`] を超えれば `HugeImage`
/// - 後: 分け合っていなければ絵の画素の番号のまま。分け合っていれば、貸し出していない新しい画素 (上から並び、パレットは同じ) の番号に替わる。絵が NULL なら InvalidParameter、画素の大きさが無いか確保できなければ GenericError、元の画素に触れられなければ access violation の答え @test(sake::guests gdipshare::the_default_host_matches_windows) @test(sake::guests gdipbusy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<u32, Reply>, End>)]
pub(crate) fn sole_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<u32, Reply>, End> {
    let shared = match objects::held_object::<Image>(ctx, api, handle)? {
        Ok(image) => image.sheet,
        Err(status) => return Ok(Err(status.reply())),
    };
    let sheet = sheet_at(ctx, shared)?;
    if sheet.users == 1 {
        return Ok(Ok(shared));
    }
    let (from, palette) = (sheet.plane, sheet.palette.clone());
    if from.width > MOST_SIDE || from.height > MOST_SIDE {
        return Err(unsupported(api, GdiplusCase::HugeImage));
    }
    let Some(plane) = fresh_plane(ctx, from.format, (from.width, from.height))? else { return Ok(Err(Status::GenericError.reply())) };
    let copied = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut row = vec![0; plane.span(plane.width)];
        for y in 0..plane.height {
            memory.read(from.place(0, y).0, &mut row)?;
            memory.write(plane.place(0, y).0, &row)?;
        }
        Ok(())
    })?;
    if let Err(reply) = ctx.or_raise(copied) {
        return Ok(Err(reply));
    }
    let key = add_sheet(ctx, api, (plane, palette, true))?;
    leave_sheet(ctx, shared)?;
    match objects::held_mut::<Image>(ctx, api, handle)? {
        Ok(image) => {
            image.sheet = key;
            Ok(Ok(key))
        }
        Err(status) => Ok(Err(status.reply())),
    }
}
