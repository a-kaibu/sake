//! アイコンの絵を DC に描く DrawIconEx (user32) と、シェルが取り出すフォルダーのアイコン。
//!
//! Windows 実機 (guest/seldir.golden、808) で測った規則:
//! - DI_NORMAL は、AND の面が 1 の画素に元の色を残し、0 の画素を黒にしてから、XOR の面が 1 の画素を反転する。DI_MASK は AND の面を、
//!   DI_IMAGE は XOR の面を、1 を白・0 を黒にして写す。どれも面の外は切り、答えは TRUE で最後のエラーは変えない。
//! - 幅と高さの 0 はアイコンの大きさ。
//! - NULL の DC は ERROR_INVALID_HANDLE、NULL と壊したアイコンは ERROR_INVALID_CURSOR_HANDLE で、どちらも 0。DC を先に見る。
//!
//! フォルダーのアイコンの絵は Windows の版ごとに違うので、sake の絵 ([`folder_pixel`]) を持つ。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use super::User;
use super::cursor::{Cursor, Hcursor, Mono};
use sake_user32_core::icon::mono_bit;
use super::icons::{Standing, standing};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Coord, Extent, Flags, Hbrush, Hdc, Hicon, Index};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Rgb;
use sake_user32_core::stretched::{Cells, DRAWN, Side, folded, source};

#[cfg(kani)]
mod proofs;

/// アイコンを描く関数。
pub static APIS: [Api; 2] = [row!(User32, "DrawIconEx", portable draw_icon_ex), row!(User32, "DrawIcon", portable draw_icon)];

/// 関数の名前。
const API: &str = "DrawIconEx";
/// ExtractIconA の取り出すアイコンの幅と高さ (SM_CXICON・SM_CYICON)。
const FOLDER_SIDE: u32 = 32;
/// 黒。
const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
/// 白。
const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };

/// 共有でないアイコンの絵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Picture {
    /// CreateIcon の白黒の面。
    Mono(Mono),
    /// シェルのフォルダーの絵。
    Folder,
    /// モジュールの資源のアイコンの組 (モジュールの番地と名前)。描ける像 (32x32 の白黒) を ExtractIconA が読んでいればその面。
    Resource(u32, sake::pe::Key, Option<Mono>),
    /// ExtractIconA がファイルから取り出したアイコン。描ける像 (32x32 の白黒) ならその面。
    Extracted(Option<Mono>),
    /// CreateIconIndirect の面。
    Indirect(Cursor),
    /// 標準のアイコンの CopyIcon の写し (標準のアイコンの番号のハンドル)。絵を描くのを Windows で測っていない。
    Stock(Hcursor),
}

impl Picture {
    /// 幅と高さ。
    ///
    /// # 契約
    /// - 拒む: 面を読んでいない資源やファイルのアイコンと CreateIconIndirect のアイコン (絵を描くのを Windows で測っていない) は `None`
    /// - 後: 白黒の面はその大きさ、フォルダーは 32 と 32 @test(sake::guests seldir::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<(u32, u32)>)]
    const fn size(&self) -> Option<(u32, u32)> {
        match self {
            Picture::Mono(mono) | Picture::Resource(_, _, Some(mono)) | Picture::Extracted(Some(mono)) => Some(mono.size),
            Picture::Folder => Some((FOLDER_SIDE, FOLDER_SIDE)),
            Picture::Resource(_, _, None) | Picture::Extracted(None) | Picture::Indirect(_) | Picture::Stock(_) => None,
        }
    }
}

/// 描く面 (DrawIconEx の旗 DI_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// DI_NORMAL。
    Normal,
    /// DI_MASK。
    Mask,
    /// DI_IMAGE。
    Image,
}

/// 旗 `flags` の描く面。
///
/// # 契約
/// - 拒む: 1・2・3 の他の旗 (Windows で測っていない) は `None`
/// - 後: 1 は AND の面、2 は XOR の面、3 は両方 @kani(user_icon_part)
#[flux_rs::spec(fn(u32) -> Option<Part>)]
const fn part_of(flags: u32) -> Option<Part> {
    match flags {
        1 => Some(Part::Mask),
        2 => Some(Part::Image),
        3 => Some(Part::Normal),
        _ => None,
    }
}

/// 白黒のアイコンの、AND の面 `and` と XOR の面 `xor` の画素を、元の色 `old` の上に描いた色。
///
/// # 契約
/// - 後: 面の一つだけなら、その 1 が白、0 が黒。両方なら、`and` が 1 の画素は元の色、0 の画素は黒で、`xor` が 1 なら反転 @kani(user_icon_pixel)
#[flux_rs::spec(fn(Part, bool, bool, Rgb) -> Rgb)]
const fn mono_pixel(part: Part, and: bool, xor: bool, old: Rgb) -> Rgb {
    match (part, and, xor) {
        (Part::Mask, true, _) | (Part::Image, _, true) | (Part::Normal, false, true) => WHITE,
        (Part::Mask, false, _) | (Part::Image, _, false) | (Part::Normal, false, false) => BLACK,
        (Part::Normal, true, false) => old,
        (Part::Normal, true, true) => Rgb { red: !old.red, green: !old.green, blue: !old.blue },
    }
}

/// フォルダーの絵の (`x`, `y`) の色。絵の無い所は `None`。
///
/// # 契約
/// - 拒む: フォルダーの形の外は `None`
/// - 後: 形の縁は濃い黄、見出しの札と奥の板は中の黄、手前の板は明るい黄 @kani(user_folder_pixel)
#[flux_rs::spec(fn(u32, u32) -> Option<Rgb>)]
const fn folder_pixel(x: u32, y: u32) -> Option<Rgb> {
    const EDGE: Rgb = Rgb { red: 0xB8, green: 0x86, blue: 0x2B };
    const BACK: Rgb = Rgb { red: 0xE8, green: 0xB9, blue: 0x4A };
    const FRONT: Rgb = Rgb { red: 0xFF, green: 0xDC, blue: 0x7C };
    let tab = x >= 2 && x <= 13 && y >= 5 && y <= 8;
    let body = x >= 2 && x <= 29 && y >= 8 && y <= 27;
    if !tab && !body {
        return None;
    }
    if x == 2 || x == 29 || y == 5 || y == 27 || (tab && x == 13 && y < 8) || (y == 8 && x >= 13) {
        return Some(EDGE);
    }
    Some(if y < 12 { BACK } else { FRONT })
}

/// 絵 `picture` の (`x`, `y`) を元の色 `old` の上に描いた色。
///
/// # 契約
/// - 拒む: 面の外の位置と、面を読んでいない資源やファイルのアイコンと、CreateIconIndirect のアイコンなら `None`
/// - 後: 白黒の面は [`mono_pixel`]、フォルダーは [`folder_pixel`] (絵の無い所は元の色) @test(sake::guests seldir::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Picture, Part, (u32, u32), Rgb) -> Option<Rgb>)]
fn drawn(picture: &Picture, part: Part, (x, y): (u32, u32), old: Rgb) -> Option<Rgb> {
    match picture {
        Picture::Mono(mono) | Picture::Resource(_, _, Some(mono)) | Picture::Extracted(Some(mono)) => {
            let [and, xor] = &mono.planes;
            let bit = |plane: &[u8]| mono_bit(plane, mono.size.0, sake_geom::Point { x, y });
            Some(mono_pixel(part, bit(and)?, bit(xor)?, old))
        }
        Picture::Folder => Some(folder_pixel(x, y).absent(Absent::Declined, old)),
        Picture::Resource(_, _, None) | Picture::Extracted(None) | Picture::Indirect(_) | Picture::Stock(_) => None,
    }
}

/// DrawIcon の、元の区間 `cells` の画素を畳んで描いた色。白黒の面は面ごとに論理積をとる。
///
/// # 契約
/// - 拒む: 絵の無い画素は `None`
/// - 後: 白黒の面は AND と XOR をそれぞれ畳んで [`mono_pixel`] で描き、他の絵は区間の最初の画素の [`drawn`] @test(sake::guests drawsize::the_default_host_matches_windows)
fn stretched(picture: &Picture, cells: Cells, old: Rgb) -> Option<Rgb> {
    let (Picture::Mono(mono) | Picture::Resource(_, _, Some(mono)) | Picture::Extracted(Some(mono))) = picture else { return drawn(picture, Part::Normal, (cells.columns.start, cells.lines.start), old) };
    let [and, xor] = &mono.planes;
    let plane = |plane: &[u8]| folded(cells.clone(), |x, y| mono_bit(plane, mono.size.0, sake_geom::Point { x, y }));
    Some(mono_pixel(Part::Normal, plane(and)?, plane(xor)?, old))
}

/// シェルのフォルダーの、共有でない新しいアイコンを作る (shell32 の ExtractIconA)。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 次の奇数のハンドル @test(sake::guests seldir::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
pub fn extract_folder(user: &mut User) -> Option<Hcursor> {
    user.cursors.create_icon(Picture::Folder)
}

/// 32x32 の白黒の面 (AND と XOR、行は 4 バイト) の絵。
fn mono32([and, xor]: [Vec<u8>; 2]) -> Mono {
    Mono { size: (32, 32), planes: [and, xor] }
}

/// モジュール `module` の資源のアイコンの組 `name` から、共有でない新しいアイコンを作る (shell32 の ExtractIconA)。`planes` は描ける
/// 像 (32x32 の白黒) の AND と XOR の面。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 次の奇数のハンドル @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests iconnumbers::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
pub fn extract_resource(user: &mut User, module: u32, name: sake::pe::Key, planes: Option<[Vec<u8>; 2]>) -> Option<Hcursor> {
    user.cursors.create_icon(Picture::Resource(module, name, planes.map(mono32)))
}

/// ファイルから取り出した、共有でない新しいアイコンを作る (shell32 の ExtractIconA)。`planes` は描ける像の AND と XOR の面。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 次の奇数のハンドル @test(sake::guests iconnumbers::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests iconnumbers::the_default_host_matches_windows)
pub fn extract_file(user: &mut User, planes: Option<[Vec<u8>; 2]>) -> Option<Hcursor> {
    user.cursors.create_icon(Picture::Extracted(planes.map(mono32)))
}

/// 描くアイコン `handle` の絵。アイコンでない値は 0 と ERROR_INVALID_CURSOR_HANDLE の答え。
///
/// # 契約
/// - 拒む: CreateIcon と CopyIcon で作ったものでないアイコン (描く絵を Windows で測っていない) は `api` の `Unsupported`
/// - 後: 作ったアイコンの絵 @test(sake::guests drawicon::the_default_host_matches_windows)
fn picture_of(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hcursor) -> Result<Result<Picture, Reply>, End> {
    match standing(ctx.dll(), handle) {
        Standing::Created => Ok(Ok(ctx.dll().cursors.picture(handle).cloned().ok_or(sake::win::state("作ったアイコンが表に無い"))?)),
        Standing::Nothing => ctx.fail(WinError::INVALID_CURSOR_HANDLE, FALSE).map(Err),
        Standing::Stock | Standing::Loaded | Standing::Held | Standing::Made | Standing::Cursor => Err(unsupported(api, User32Case::UnmeasuredIconPicture)),
    }
}

/// `DrawIcon(dc, x, y, icon)`。
///
/// # 契約
/// - 拒む: [`picture_of`] の拒むアイコンは `Unsupported`
/// - 後: 32x32 に [`source`] の区間で引き伸ばして DI_NORMAL と同じに描き TRUE。NULL の DC は 0 と ERROR_INVALID_HANDLE、アイコンでない値は 0 と ERROR_INVALID_CURSOR_HANDLE @test(sake::guests drawicon::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Coord, Coord, Hicon)) -> Result<Reply, End>)]
fn draw_icon(ctx: &mut Ctx<'_, '_, User>, (dc, x, y, icon): (Hdc, Coord, Coord, Hicon)) -> Result<Reply, End> {
    const API: &str = "DrawIcon";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let picture = match picture_of(ctx, API, Hcursor(icon.0))? {
        Ok(picture) => picture,
        Err(reply) => return Ok(reply),
    };
    let Some((width, height)) = picture.size() else { return Err(unsupported(API, User32Case::UnmeasuredIconPicture)) };
    super::needs::merge(ctx, API, Hgdi(dc.0), ((x.0, y.0), (DRAWN, DRAWN)), |(x, y), old| {
        stretched(&picture, Cells { columns: source(x, Side(width)), lines: source(y, Side(height)) }, old)
    })?;
    Ok(Reply::Return(TRUE))
}

/// `DrawIconEx(DC, x, y, アイコン, 幅, 高さ, 段, ブラシ, 旗)`。
///
/// # 契約
/// - 拒む: [`part_of`] の拒む旗、0 でない段とブラシ、共有のアイコンとカーソルとクラスの使うアイコン、アイコンの大きさと違う大きさ、フォルダーの DI_NORMAL でない旗、色の番号の面 (どれも Windows で測っていない) は `Unsupported`
/// - 後: 絵を描いて TRUE (最後のエラーは変えない)。NULL の DC は 0 と ERROR_INVALID_HANDLE、アイコンでない値は 0 と ERROR_INVALID_CURSOR_HANDLE @test(sake::guests seldir::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 切り抜きの長方形の幾つかを描いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Hdc, Coord, Coord, Hicon, Extent, Extent, Index, Hbrush, Flags)) -> Result<Reply, End>)]
fn draw_icon_ex(ctx: &mut Ctx<'_, '_, User>, (dc, x, y, icon, width, height, step, brush, flags): (Hdc, Coord, Coord, Hicon, Extent, Extent, Index, Hbrush, Flags)) -> Result<Reply, End> {
    let (dc, x, y, icon, width, height, step, brush, flags) = (dc.0, x.0, y.0, icon.0, width.0.cast_unsigned(), height.0.cast_unsigned(), step.0, brush.0, flags.0);
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let picture = match picture_of(ctx, API, Hcursor(icon))? {
        Ok(picture) => picture,
        Err(reply) => return Ok(reply),
    };
    let form = || unsupported(API, User32Case::UnmeasuredDrawIcon);
    let part = part_of(flags).ok_or_else(form)?;
    let size = picture.size().ok_or_else(|| unsupported(API, User32Case::UnmeasuredIconPicture))?;
    let sized = |asked: u32, own: u32| asked == 0 || asked == own;
    if step != 0 || brush != 0 || !sized(width, size.0) || !sized(height, size.1) || (picture == Picture::Folder && part != Part::Normal) {
        return Err(form());
    }
    super::needs::merge(ctx, API, Hgdi(dc), ((x, y), size), |at, old| drawn(&picture, part, at, old))?;
    Ok(Reply::Return(TRUE))
}
