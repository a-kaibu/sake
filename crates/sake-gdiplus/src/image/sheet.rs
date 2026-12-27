//! 絵の画素の持ち方。
//!
//! 画素はゲストのメモリにあり、呼び元の画素をそのまま使う絵と、GDI+ が確保した画素を使う絵がある。写し (GdipCloneImage) は同じ画素を
//! 分け合い、どちらかを書くか貸し出そうとしたときに、その絵の分だけを新しく確保して分かれる (guest/gdipshare.golden)。

use sake_save::Save;
use sake_ordered::BTreeMap;

use sake::end::{Broken, End};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use sake::win::error::WinError;
use crate::Gdiplus;
use crate::image::Image;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::plane::packed_size;
pub(crate) use sake_gdiplus_rules::pixel::plane::Plane;
use sake_geom::{Point, Size};
use sake_gdiplus_rules::pixel::palette::Palette;
use crate::needs;
use sake::svc::files::FileKey;
use crate::objects;
use crate::status::{Answer, Status};

mod held;

pub(crate) use held::{leave_sheet, fresh_plane, pixel_block, open_sheet, sole_sheet};

/// GDI+ が画素を持つ絵の、幅と高さの最大。
const MOST_SIDE: u32 = 0x01ff_ffff;

/// ゲストのメモリの画素の番地。
pub(crate) trait Placed {
    /// 行 `y` の、横 `x` 番目の画素を含むバイトの番地と、そのバイトの中で前にある画素の数。
    fn place(&self, x: u32, y: u32) -> (Va, u32);

    /// [`Placed::place`] を画素の位置で受ける。
    fn placed(&self, at: Point<u32>) -> (Va, u32) {
        self.place(at.x, at.y)
    }
}

impl Placed for Plane {
    fn place(&self, x: u32, y: u32) -> (Va, u32) {
        let (at, before) = self.byte_of(Point { x, y });
        (Va::new(at), before)
    }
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
    /// 大きさを指定せずに描くと、画素の数と違う大きさになる解像度か。
    #[save(8, absent = false)]
    pub(crate) resized: bool,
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
pub(crate) fn sheet_at<'ctx>(ctx: &'ctx Ctx<'_, '_, Gdiplus>, key: u32) -> Result<&'ctx Sheet, End> {
    ctx.dll().sheets.held.get(&key).ok_or(lost())
}

/// 番号 `key` の画素を書き換えるために借りる。
///
/// # 契約
/// - 拒む: 表に無ければ内部の不変条件の違反
/// - 後: その画素 @test(sake::guests gdiplock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<&mut Sheet, End>)]
pub(crate) fn sheet_mut<'ctx>(ctx: &'ctx mut Ctx<'_, '_, Gdiplus>, key: u32) -> Result<&'ctx mut Sheet, End> {
    ctx.dll_mut().sheets.held.get_mut(&key).ok_or(lost())
}

/// ポインタ `handle` の絵の画素。
///
/// # 契約
/// - 拒む: [`objects::held_object`] と [`sheet_at`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は絵の画素 @test(sake::guests gdipbmp::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Plane, Palette, bool)) -> Result<u32, End>)]
pub(crate) fn add_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (plane, palette, owned): (Plane, Palette, bool)) -> Result<u32, End> {
    let sheets = &mut ctx.dll_mut().sheets;
    let key = sheets.made;
    let Some(next) = key.checked_add(1) else { return Err(unsupported(api, GdiplusCase::ObjectsRunOut)) };
    sheets.made = next;
    sheets.held.insert(key, Sheet { plane, palette, loan: None, busy: Status::WrongState, users: 1, owned, source: None, resized: false });
    Ok(key)
}

/// 番号 `key` の画素を分け合う絵を一つ増やす。
///
/// # 契約
/// - 拒む: 表に無いか、数が尽きれば内部の不変条件の違反
/// - 後: 数が一つ増える @test(sake::guests gdipshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<(), End>)]
pub(crate) fn share_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, key: u32) -> Result<(), End> {
    let sheet = sheet_mut(ctx, key)?;
    let Some(users) = sheet.users.checked_add(1) else { return Err(lost()) };
    sheet.users = users;
    Ok(())
}

