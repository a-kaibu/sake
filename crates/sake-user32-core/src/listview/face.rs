//! 画面に出した一覧と見出しの絵と大きさ、描くときに親へ送る知らせ (Windows 実機 guest/listshow.golden)。
//!
//! - 見出しは一覧のクライアントの上の端に、幅はクライアントと同じ、高さは文字の高さに 4 を足して置く。
//! - 列の見出しは二重の浮いた縁の面で、文字は左右の端から 6、上下の真ん中。列の後ろの残りは、右の縁の無い同じ面。
//! - 一覧は WM_PAINT で親に NM_CUSTOMDRAW (CDDS_PREPAINT) を送り、項目の無い一覧は初めの描画だけ LVN_GETEMPTYTEXT を送る。

use sake_gdi32_core::look::Smoothing;
use sake_geom::{Point, Rect, Size};
use sake_num::Clamped;

use crate::color::Color;
use sake_raster::gdi::region::Area;
use crate::look::{Draw, Ink, edge};

use super::notice::Sender;

#[cfg(test)]
mod tests;

/// LVCFMT_RIGHT。
const LVCFMT_RIGHT: u32 = 1;
/// LVCFMT_CENTER。
const LVCFMT_CENTER: u32 = 2;
/// 見出しの文字の左右の余白。
const MARGIN: i64 = 6;
/// HDS_HIDDEN。
const HDS_HIDDEN: u32 = 0x0008;
/// HDS_BUTTONS。
const HDS_BUTTONS: u32 = 0x0002;

/// NM_CUSTOMDRAW。
const NM_CUSTOMDRAW: u32 = 0xFFFF_FFF4;
/// CDDS_PREPAINT。
const PREPAINT: u32 = 1;
/// NMLVCUSTOMDRAW の語の数。
const CUSTOM_WORDS: usize = 26;
/// LVN_GETEMPTYTEXTA。
const EMPTY_A: u32 = 0xFFFF_FF60;
/// LVN_GETEMPTYTEXTW。
const EMPTY_W: u32 = 0xFFFF_FF5F;
/// NMLVDISPINFO の長さ (NMHDR と LVITEM)。
pub const EMPTY_TEXT: usize = 72;
/// NMLVDISPINFO の pszText の位置。
pub const EMPTY_POINTER: usize = 32;
/// LVN_GETEMPTYTEXT の入れ物の文字数。
const EMPTY_ROOM: u32 = 80;

/// 一覧の描画で変わらないメッセージ: 画面に出した一覧も受ける、状態の絵を変えないもの。
///
/// # 契約
/// - 後: 枠と位置と入力の問い、描画、項目と列を読むだけのメッセージは真 @test(only_reading_keeps_the_picture)
#[must_use]
pub const fn keeps_picture(message: u32) -> bool {
    matches!(
        message,
        // WM_CREATE, WM_DESTROY, WM_MOVE, WM_SIZE (見出しは WM_WINDOWPOSCHANGED で置き直し済み), WM_SETFOCUS, WM_KILLFOCUS, WM_PAINT,
        // WM_ERASEBKGND
        0x0001..=0x0003 | 0x0005 | 0x0007 | 0x0008 | 0x000F | 0x0014
            // WM_SHOWWINDOW, WM_SETCURSOR, WM_GETFONT, WM_WINDOWPOSCHANGING, WM_WINDOWPOSCHANGED, WM_CONTEXTMENU,
            // WM_STYLECHANGING, WM_STYLECHANGED, WM_NOTIFY (見出しの描く前の知らせ)
            | 0x0018 | 0x0020 | 0x0031 | 0x0046 | 0x0047 | 0x004E | 0x007B..=0x007D
            // WM_NCCREATE..WM_NCPAINT, WM_GETDLGCODE, WM_UAHDESTROYWINDOW, WM_MOUSEMOVE, WM_PARENTNOTIFY
            | 0x0081..=0x0085 | 0x0087 | 0x0090 | 0x0200 | 0x0210
            // WM_CAPTURECHANGED, WM_IME_SETCONTEXT, WM_IME_NOTIFY
            | 0x0215 | 0x0281 | 0x0282
            // LVM_GETIMAGELIST, LVM_GETITEMCOUNT, LVM_GETITEMA, LVM_GETNEXTITEM, LVM_GETITEMRECT, LVM_GETSTRINGWIDTHA, LVM_GETHEADER
            | 0x1002 | 0x1004 | 0x1005 | 0x100C | 0x100E | 0x1011 | 0x101F
            // LVM_GETCOLUMNA, LVM_GETITEMSTATE, LVM_GETITEMTEXTA, LVM_GETSELECTEDCOUNT, LVM_GETEXTENDEDLISTVIEWSTYLE,
            // LVM_GETCOLUMNORDERARRAY, LVM_GETSELECTIONMARK, LVM_GETITEMW, LVM_GETSTRINGWIDTHW, LVM_GETITEMTEXTW
            | 0x1019 | 0x102C | 0x102D | 0x1032 | 0x105F | 0x1037 | 0x103B | 0x1042 | 0x104B | 0x1057 | 0x1073
    )
}

/// 文字の高さ `text_height` のフォントの見出しの高さ。
///
/// # 契約
/// - 後: 文字の高さに 4 を足す @test(a_header_is_four_pixels_taller_than_the_text) @test(sake::guests listshow::the_default_host_matches_windows)
#[must_use]
pub const fn header_height(text_height: i32) -> u32 {
    text_height.unsigned_abs().saturating_add(4)
}

/// 一覧のクライアント `client` の上の端の、高さ `height` の見出しの長方形。
///
/// # 契約
/// - 後: 左右と上は `client`、下は上から `height` @test(a_header_lies_along_the_top_of_the_client)
#[must_use]
pub const fn header_rect(client: Rect<i32>, height: u32) -> Rect<i32> {
    Rect { left: client.left, top: client.top, right: client.right, bottom: client.top.saturating_add_unsigned(height) }
}

/// 置いた見出しの様式。
///
/// # 契約
/// - 後: HDS_HIDDEN を下ろして HDS_BUTTONS を立てる @test(a_laid_header_shows_buttons)
#[must_use]
pub const fn laid_style(style: u32) -> u32 {
    (style & !HDS_HIDDEN) | HDS_BUTTONS
}

/// 見出しの一つの列。
#[derive(Clone, Copy, Debug)]
pub struct Heading<'a> {
    /// 列の幅。
    pub width: u32,
    /// LVCFMT_*。
    pub format: u32,
    /// 文字 (ANSI)。
    pub text: &'a [u8],
    /// 文字の幅。
    pub extent: u32,
    /// `text` が列に入らずに省いたものか。
    pub cut: bool,
}

/// 幅 `width` の見出しの列の、文字に使える幅。
///
/// # 契約
/// - 後: 列の幅から左右の 6 画素ずつを引いた幅 @test(a_cut_heading_is_clipped_to_its_face)
#[must_use]
pub fn heading_room(width: u32) -> i64 {
    i64::from(width).saturating_sub(MARGIN.saturating_mul(2))
}

/// 大きさ `size` の見出しに、列 `headings` を文字の高さ `text_height` で描くもの。
///
/// # 契約
/// - 拒む: 左寄せ・右寄せ・中央の他の書式は `None` @test(a_cut_heading_is_clipped_to_its_face)
/// - 後: 省いた文字は左端から、列の面の内側だけに描く (guest/listellipsis.golden) @test(a_cut_heading_is_clipped_to_its_face)
/// - 後: 列ごとの面と文字、後ろの残りの面 @test(the_faces_cover_the_header) @test(sake::guests listshow::the_default_host_matches_windows)
#[must_use]
pub fn heading_ops<B>(size: Size<u32>, headings: &[Heading<'_>], text_height: u32) -> Option<Vec<Draw<B>>> {
    let (width, height) = (i64::from(size.width), i64::from(size.height));
    let down = height.saturating_sub(i64::from(text_height)) / 2;
    let mut ops = Vec::new();
    let mut left = 0_i64;
    for heading in headings {
        let right = left.saturating_add(i64::from(heading.width));
        face(&mut ops, Area { left, top: 0, right, bottom: height });
        if !heading.text.is_empty() {
            if heading.format > LVCFMT_CENTER {
                return None;
            }
            let extent = i64::from(heading.extent);
            let start = left.saturating_add(MARGIN);
            let at = match heading.format {
                _ if heading.cut => start,
                LVCFMT_RIGHT => right.saturating_sub(MARGIN).saturating_sub(extent),
                LVCFMT_CENTER => start.saturating_add(heading_room(heading.width).saturating_sub(extent) / 2),
                _ => start,
            };
            if heading.cut {
                ops.push(Draw::Within(crate::look::nested(Area { left, top: 0, right, bottom: height }, 2)));
            }
            ops.push(Draw::Text(Point { x: at, y: down }, heading.text.to_vec(), Ink::System(Color::ButtonText), Smoothing::Font));
            if heading.cut {
                ops.push(Draw::Within(Area { left: 0, top: 0, right: width, bottom: height }));
            }
        }
        left = right;
    }
    if left < width {
        // 右の縁の 2 画素は見出しの外に出して描かない。
        face(&mut ops, Area { left, top: 0, right: width.saturating_add(2), bottom: height });
    }
    Some(ops)
}

/// 浮いた二重の縁の面。
fn face<B>(ops: &mut Vec<Draw<B>>, area: Area) {
    edge(ops, area, Color::Hilight3d, Color::DarkShadow3d);
    let inner = crate::look::nested(area, 1);
    edge(ops, inner, Color::Light3d, Color::Shadow3d);
    ops.push(Draw::Fill(crate::look::nested(area, 2), Ink::System(Color::Face3d)));
}

/// NM_CUSTOMDRAW (CDDS_PREPAINT) を送るときの描く先。
#[derive(Clone, Copy, Debug)]
pub struct Canvas {
    /// 描く DC。
    pub dc: u32,
    /// クライアントの大きさ。
    pub client: Size<u32>,
    /// 見出しの高さ。
    pub header: u32,
    /// 更新の領域を囲む長方形。
    pub update: Area,
}

/// 項目を描く前の NMLVCUSTOMDRAW。
///
/// # 契約
/// - 後: 描く前の段と、更新の領域の見出しの下の長方形。項目の欄は 0 @test(a_prepaint_names_the_dc_and_the_area_below_the_header) @test(sake::guests listshow::the_default_host_matches_windows)
#[must_use]
pub fn prepaint_bytes(list: &Sender<'_>, canvas: Canvas) -> Vec<u8> {
    let Canvas { dc, client, header, update } = canvas;
    let across = |at: i64| u32::clamped(at.max(0).min(i64::from(client.width)));
    let (left, right) = (across(update.left), across(update.right));
    let top = u32::clamped(update.top.max(i64::from(header)));
    let bottom = u32::clamped(update.bottom.min(i64::from(client.height)));
    let mut words = vec![list.hwnd, list.id, NM_CUSTOMDRAW, PREPAINT, dc, left, top, right, bottom];
    words.resize(CUSTOM_WORDS, 0);
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 描く前の見出し。
#[derive(Clone, Copy, Debug)]
pub struct HeaderCanvas {
    /// 見出しのウィンドウ。
    pub header: u32,
    /// 描く DC。
    pub dc: u32,
    /// クライアントの大きさ。
    pub client: Size<u32>,
}

/// 大きさ `client` の見出しが DC `dc` に描く前に一覧へ送る NMCUSTOMDRAW の語。項目の欄 (itemSpec、状態、利用者の値) は 0。
///
/// # 契約
/// - 後: 描く前の段と見出しのクライアントの長方形 @test(a_header_prepaint_names_the_header) @test(sake::guests listgrow::the_default_host_matches_windows)
#[must_use]
pub const fn header_prepaint(at: HeaderCanvas) -> [u32; 12] {
    let HeaderCanvas { header, dc, client } = at;
    [header, 0, NM_CUSTOMDRAW, PREPAINT, dc, 0, 0, client.width, client.height, 0, 0, 0]
}

/// 項目の無い一覧の文字を問う NMLVDISPINFO と、後ろの入れ物。pszText の番地は送るときに入れる。
///
/// # 契約
/// - 後: LVIF_TEXT と 80 文字の入れ物 @test(an_empty_text_question_has_room_for_eighty_characters) @test(sake::guests listshow::the_default_host_matches_windows)
#[must_use]
pub fn empty_text_bytes(list: &Sender<'_>) -> Vec<u8> {
    let (code, unit) = if list.unicode { (EMPTY_W, 2) } else { (EMPTY_A, 1) };
    let words = [list.hwnd, list.id, code, 1, 0, 0, 0, 0, 0, EMPTY_ROOM, 0, 0];
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.resize(EMPTY_TEXT.saturating_add(sake_num::host_len(EMPTY_ROOM).saturating_mul(unit)), 0);
    bytes
}
