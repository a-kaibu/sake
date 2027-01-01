//! テーマ無しの SysTabControl32 の見出しの位置と絵 (Windows 実機 guest/tabpaint.golden)。
//!
//! - 見出しは左の 2 画素目から隙間なく並び、幅は文字の幅 + 12 (48 に満たなければ 48)、高さは tmHeight + 5。
//! - 本体は見出しの下の端から下で、DrawEdge の EDGE_RAISED (BF_SOFT) の枠。中は塗らない。
//! - 選んでいない見出しは、下の 2 行を残して面の色で塗り、左右と上に同じ色の二重の枠を引く。上の角は一画素ずつ欠ける。
//! - 選んだ見出しは最後に描き、左右と上に 2 画素、下に 1 行広げる。その下の一行も、本体の枠の内側は面の色で塗る。
//! - タブがフォーカスを持てば、選んだ見出し (広げる前の形) を 1 画素縮めた点線の矩形を、面の色との排他的論理和で描く
//!   (guest/tabclick.golden の focus.pixels)。
//! - 文字は見出しの左から 6、上から 3 の所に左揃えで書く (選んだ見出しは 2 画素上)。

use sake_raster::geom::Size;

use crate::edge::{BOTTOM, LEFT, RIGHT, SOFT, TOP, edge};

pub mod body;
pub mod input;
pub mod owner;
#[cfg(test)]
mod tests;

/// 最初の見出しの左と、見出しの上。
const ORIGIN: i32 = 2;
/// 文字の幅に足す余白。
const PADDING: i32 = 12;
/// 選んだ見出しが左右と上へ広がる幅。
const GROWTH: i32 = 2;
/// 文字の左と上の余白。
const TEXT_LEFT: i32 = 6;
const TEXT_TOP: i32 = 3;
/// 見出しの上端から像の上端まで。
const IMAGE_TOP: i32 = 2;
/// 選んだ見出しの文字が上がる行数。
const RAISE: i32 = 2;
/// 本体の枠の幅。
const BODY_BORDER: i32 = 2;
/// EDGE_RAISED。
const RAISED: u8 = 5;
/// システムの色の番号: COLOR_BTNFACE・BTNSHADOW・BTNHIGHLIGHT・3DDKSHADOW・3DLIGHT。
const FACE: u8 = 15;
const SHADOW: u8 = 16;
const HIGHLIGHT: u8 = 20;
const DARK_SHADOW: u8 = 21;
const LIGHT: u8 = 22;

/// 描くもの一つ (座標はタブのクライアント)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// 矩形 (左・上・右・下) をシステムの色の番号で塗る。
    Fill([i32; 4], u8),
    /// フォーカスの点線の矩形 (左・上・右・下) を、システムの色の番号の色との排他的論理和で描く。
    Dots([i32; 4], u8),
    /// `index` 番目の見出しの文字を、左上の点に書く。
    Label {
        /// 見出しの位置。
        index: usize,
        /// 文字の左上。
        at: (i32, i32),
    },
    /// これより後の全てを、矩形 (左・上・右・下) の中だけに描く。
    Within([i32; 4]),
    /// `index` 番目の見出しの像の上から `height` 行を、左上の点に描く。
    Image {
        /// 見出しの位置。
        index: usize,
        /// 像の左上。
        at: (i32, i32),
        /// クライアントに入る行の数。
        height: i32,
    },
}

/// 見出しの像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icons<'a> {
    /// 像の一覧の像の幅。
    pub width: i32,
    /// 像の一覧の像の高さ。
    pub height: i32,
    /// 見出しごとに、像を持つか。
    pub shown: &'a [bool],
}

/// 左端が `left`、上端が `top` の見出し `index` の像と文字。像を持つ見出しは、像を左から [`TEXT_LEFT`] に置き、文字は像の右からさらに
/// [`TEXT_LEFT`] 空ける (guest/tabicon.golden)。
fn headed(out: &mut Vec<Draw>, client: i32, index: usize, (left, top): (i32, i32), icons: Option<Icons<'_>>) -> Option<()> {
    let start = left.checked_add(TEXT_LEFT)?;
    let text = match icons {
        Some(icons) if icons.shown.get(index) == Some(&true) => {
            // 像はクライアントの下で切れる (guest/tabicon.golden の short)。
            let height = icons.height.min(client.checked_sub(top)?);
            if height > 0 {
                out.push(Draw::Image { index, at: (start, top), height });
            }
            start.checked_add(icons.width)?.checked_add(TEXT_LEFT)?
        }
        Some(_) | None => start,
    };
    // 像の一覧のあるタブは行が 1 高く、像を持たない見出しも文字が 1 下がる (guest/tabicon.golden)。
    let below = TEXT_TOP.checked_sub(IMAGE_TOP)?.checked_add(i32::from(icons.is_some()))?;
    out.push(Draw::Label { index, at: (text, top.checked_add(below)?) });
    Some(())
}

/// 行の高さを決める字の高さ。像の一覧があれば、像の高さから 2 を引いたものと `tall` の大きい方 (guest/tabicon.golden の adjust)。
///
/// # 契約
/// - 拒む: 座標が 32 ビットを超えれば `None`
/// - 後: 上の高さ @proptest(tests::a_row_is_as_tall_as_the_text_or_the_picture) @test(sake::guests tabicon::the_default_host_matches_windows)
#[must_use]
pub fn row_font(tall: i32, icon: Option<i32>) -> Option<i32> {
    match icon {
        Some(height) => Some(height.checked_sub(2)?.max(tall)),
        None => Some(tall),
    }
}

/// 文字の幅 `widths` の見出しの長方形 (左・上・右・下)。`cell` は書体と余白の幅の下限と高さ ([`owner::cell`])。
///
/// # 契約
/// - 拒む: 座標が 32 ビットを超えれば `None`
/// - 後: 左の 2 画素目から隙間なく並ぶ、幅が文字の幅 + 12 と下限の大きい方の長方形 @test(items_touch_and_keep_the_narrowest_width) @test(sake::guests tabpaint::the_default_host_matches_windows) @test(sake::guests sheeticon::the_default_host_matches_windows)
#[must_use]
pub fn items(widths: &[i32], cell: owner::Cell) -> Option<Vec<[i32; 4]>> {
    let bottom = ORIGIN.checked_add(cell.height)?;
    let mut left = ORIGIN;
    widths.iter().map(|&width| {
        let right = left.checked_add(width.checked_add(PADDING)?.max(cell.narrowest))?;
        let item = [left, ORIGIN, right, bottom];
        left = right;
        Some(item)
    }).collect()
}

/// TCS_BUTTONS。
pub const TCS_BUTTONS: u32 = 0x0100;

/// ウィンドウの様式の書き換え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStyles {
    /// 今の様式。
    pub old: u32,
    /// 書く様式。
    pub new: u32,
}

impl TabStyles {
    /// TCS_BUTTONS だけを足すか。
    ///
    /// # 契約
    /// - 後: 上の形なら真 @test(only_adding_the_button_style_becomes_buttons) @test(sake::guests tabown::the_default_host_matches_windows)
    #[must_use]
    pub const fn becomes_buttons(self) -> bool {
        self.old != self.new && self.old | TCS_BUTTONS == self.new
    }
}

/// 作成で測った様式か: WS_CHILD と、WS_DISABLED・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_TABSTOP・WS_GROUP・TCS_MULTILINE・TCS_FOCUSONBUTTONDOWN・TCS_FOCUSNEVER のどれか。
///
/// TCS_OWNERDRAWFIXED は Common-Controls 6 の版でだけ測り ([`owner`])、そのタブは TCS_BUTTONS と TCS_BOTTOM も持てる。
///
/// # 契約
/// - 後: 他の様式のビットがなければ真 @test(only_the_measured_tab_styles) @test(sake::guests sheetinit::the_default_host_matches_windows) @test(sake::guests sheetwizard::the_default_host_matches_windows)
#[must_use]
pub const fn measured(style: u32) -> bool {
    /// WS_DISABLED | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_GROUP | WS_TABSTOP | TCS_MULTILINE | TCS_FOCUSONBUTTONDOWN | TCS_FOCUSNEVER。
    const OPTIONAL: u32 = 0x0E00_0000 | 0x0002_0000 | 0x0001_0000 | 0x0200 | 0x1000 | 0x8000;
    /// WS_CHILD。
    const CHILD: u32 = 0x4000_0000;
    /// TCS_OWNERDRAWFIXED。
    const OWNER_DRAWN: u32 = 0x2000;
    let drawn = if style & OWNER_DRAWN == 0 { OPTIONAL } else { OPTIONAL | OWNER_DRAWN | TCS_BUTTONS | body::TCS_BOTTOM };
    style & !drawn == CHILD
}

/// 見出し `items` が幅 `width` の一行に入るか。TCS_MULTILINE のタブは入らなければ折り返すが、その形は測っていない。
///
/// # 契約
/// - 後: 最後の見出しを広げても幅を超えなければ真 (見出しが無ければ真) @test(a_row_holds_the_headings_up_to_the_width) @test(sake::guests sheetinit::the_default_host_matches_windows)
#[must_use]
pub fn one_row(items: &[[i32; 4]], width: i32) -> bool {
    items.last().is_none_or(|last| last[2].checked_add(GROWTH).is_some_and(|right| right <= width))
}

/// クライアントの大きさが `client` のタブの絵。見出しは `items`、像は `icons` (像の一覧が無ければ `None`)、選んだものは `selected` 番目。
/// `focused` はタブがフォーカスを持つか。
///
/// # 契約
/// - 拒む: 見出しが無いか、`selected` が範囲の外か、最後の見出しを広げると幅に入らない (上下のつまみが出る) か、座標が 32 ビットを超えれば `None`
/// - 後: 本体の枠、タブの中への切り抜き、選んでいない見出しの並びの順、選んだ見出しの順の絵。`focused` なら終わりに点線 @test(every_fill_of_a_tab_stays_near_it) @test(sake::guests tabpaint::the_default_host_matches_windows)
#[must_use]
pub fn paint(client: Size<i32>, items: &[[i32; 4]], icons: Option<Icons<'_>>, selected: usize, focused: bool) -> Option<Vec<Draw>> {
    let Size { width, height } = client;
    let &[left, top, right, bottom] = items.get(selected)?;
    // 文字の上下の位置は、高さ 16 の像の一覧で測った。
    if icons.is_some_and(|icons| icons.height != 16) {
        return None;
    }
    if items.last()?[2].checked_add(GROWTH)? > width {
        return None;
    }
    let body = edge([0, bottom, width, height], RAISED, LEFT | TOP | RIGHT | BOTTOM | SOFT);
    let mut out: Vec<Draw> = body.fills.into_iter().map(|(rect, color)| Draw::Fill(rect, color)).collect();
    // 見出しはタブの中だけに描く。本体の枠は、低いタブでは上下が逆の矩形のまま外へも描く (guest/tabpaint.golden の short)。
    out.push(Draw::Within([0, 0, width, height]));
    for (index, &[left, top, right, bottom]) in items.iter().enumerate().filter(|(index, _)| *index != selected) {
        out.push(Draw::Fill([left, top, right, bottom.checked_sub(BODY_BORDER)?], FACE));
        frame(&mut out, [left, top, right, bottom])?;
        headed(&mut out, height, index, (left, top.checked_add(IMAGE_TOP)?), icons)?;
    }
    let grown = [left.checked_sub(GROWTH)?, top.checked_sub(GROWTH)?, right.checked_add(GROWTH)?, bottom.checked_add(1)?];
    let [from, above, to, below] = grown;
    out.push(Draw::Fill([from, above, to, below], FACE));
    let inside = width.checked_sub(BODY_BORDER)?;
    out.push(Draw::Fill([from.max(BODY_BORDER), below, to.min(inside), below.checked_add(1)?], FACE));
    frame(&mut out, grown)?;
    headed(&mut out, height, selected, (left, top.checked_add(IMAGE_TOP)?.checked_sub(RAISE)?), icons)?;
    if focused {
        let inside = [left.checked_add(1)?, top.checked_add(1)?, right.checked_sub(1)?, bottom.checked_sub(1)?];
        out.push(Draw::Dots(inside, FACE));
    }
    Some(out)
}

/// 見出しの無いことを表す選び。
pub const UNSELECTED: u32 = u32::MAX;

/// タブの見出しの数と選び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// 見出しの数。
    pub count: u32,
    /// 選んだ見出しの位置 (無ければ [`UNSELECTED`])。
    pub selected: u32,
}

/// 見出しが `count` 個で選びが `selected` のタブの `index` 番目の前に見出しを挿した後の選び。挿した場所以後の選んだ見出しは後ろへずれる
/// (guest/sheetpagelist.golden の inserted)。
///
/// # 契約
/// - 後: 見出しが無ければ選びのまま、選んだ見出しが同じものを指し続ける
///   @test(the_selection_follows_its_heading_when_inserting) @test(sake::guests sheetpagelist::the_default_host_matches_windows)
#[must_use]
pub const fn selection_after_insert(Choice { count, selected }: Choice, index: u32) -> u32 {
    if count != 0 && selected != UNSELECTED && index <= selected { selected.saturating_add(1) } else { selected }
}

/// 選びが `selected` のタブの `index` 番目の見出しを消した後の選び。選んだ見出しを消せば選びは無い。
///
/// # 契約
/// - 後: 消した見出しより後の選びは前へずれ、消した見出しの選びは [`UNSELECTED`]
///   @test(the_selection_follows_its_heading_when_deleting) @test(sake::guests sheetpagelist::the_default_host_matches_windows)
#[must_use]
pub const fn selection_after_delete(Choice { count: _, selected }: Choice, index: u32) -> u32 {
    if selected == index {
        UNSELECTED
    } else if selected != UNSELECTED && index < selected {
        selected.saturating_sub(1)
    } else {
        selected
    }
}

/// 見出しの長方形の左右と上の二重の枠 (上の角は欠ける)。
fn frame(out: &mut Vec<Draw>, [left, top, right, bottom]: [i32; 4]) -> Option<()> {
    let (inner_left, inner_top) = (left.checked_add(1)?, top.checked_add(1)?);
    let (last, inner_right) = (right.checked_sub(1)?, right.checked_sub(2)?);
    let (sides, from) = (top.checked_add(2)?, left.checked_add(2)?);
    out.extend([
        Draw::Fill([left, sides, inner_left, bottom], HIGHLIGHT),
        Draw::Fill([inner_left, sides, from, bottom], LIGHT),
        Draw::Fill([inner_right, sides, last, bottom], SHADOW),
        Draw::Fill([last, sides, right, bottom], DARK_SHADOW),
        Draw::Fill([from, top, inner_right, inner_top], HIGHLIGHT),
        Draw::Fill([from, inner_top, inner_right, sides], LIGHT),
        Draw::Fill([inner_left, inner_top, from, sides], HIGHLIGHT),
        Draw::Fill([inner_right, inner_top, last, sides], DARK_SHADOW),
    ]);
    Some(())
}
