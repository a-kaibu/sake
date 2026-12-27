//! ReBarWindow32 の帯の並べ方と、親への知らせの順 (Windows 実機 guest/rebar.golden・rebar6.golden)。
//!
//! - 帯の幅は cxMinChild + 4。一行に、帯の間をあけて (版 5.82 は 2、版 6 は 4) 左から詰め、入らなければ次の行にする。版 6 の行は左を 2 あける。
//! - 行に余る幅は、版 6 は行の最初の帯、版 5.82 は行の最後の帯が取る。行より広い帯は縮めない。
//! - 子は帯の左端から置き、右を 4 あける (版 6 の行の最後の帯は右端まで)。
//! - 行の高さは子の高さの最も高いもので、行の間は 2。

use sake_geom::Rect;
use sake_save::Save;

mod notices;
#[cfg(test)]
mod tests;

pub use notices::{Notice, auto_break, child_size, height_change, information, placing};

/// 帯の幅に足す画素。
const BAND_EXTRA: i32 = 4;
/// 子が帯の右にあける幅。
const CHILD_INSET: i32 = 4;
/// 行の間の高さ。
const ROW_GAP: i32 = 2;
/// 版 6 の行の左の余白。
const THEMED_MARGIN: i32 = 2;
/// 版 5.82 と版 6 の帯の間。
const GAP: i32 = 2;
const THEMED_GAP: i32 = 4;
/// WS_BORDER。
const WS_BORDER: u32 = 0x0080_0000;
/// 記録した作成の様式 (7-Zip File Manager)。
const MEASURED: u32 = 0x5680_0649;

/// 版 5.82 の枠 (WS_BORDER) の幅。
const EDGE: i32 = 2;

/// 様式 `style` の帯の枠の幅。
const fn edge(style: u32) -> i32 {
    if style & WS_BORDER != 0 { EDGE } else { 0 }
}

/// WM_NCCALCSIZE: ウィンドウの長方形 `window` の、様式 `style` の帯のクライアント。小さいウィンドウでは辺が裏返る。
///
/// # 契約
/// - 後: WS_BORDER があれば四辺を 2 縮める @test(sake::guests rebar::the_default_host_matches_windows) @test(the_edge_is_two_pixels)
#[must_use]
pub const fn framed(window: Rect<i32>, style: u32) -> Rect<i32> {
    let edge = edge(style);
    Rect { left: window.left.saturating_add(edge), top: window.top.saturating_add(edge), right: window.right.saturating_sub(edge), bottom: window.bottom.saturating_sub(edge) }
}

/// 高さ `height` の帯を入れるウィンドウの高さ。
///
/// # 契約
/// - 後: 枠の分を足した高さ @test(the_edge_is_two_pixels) @test(sake::guests rebar::the_default_host_matches_windows)
#[must_use]
pub const fn outer_height(height: i32, style: u32) -> i32 {
    height.saturating_add(edge(style).saturating_mul(2))
}

/// クライアントの幅 (小さいウィンドウでは負)。
///
/// # 契約
/// - 後: [`framed`] の長方形の右と左の差 @test(the_edge_is_two_pixels)
#[must_use]
pub const fn client_width(window: Rect<i32>, style: u32) -> i32 {
    let client = framed(window, style);
    client.right.saturating_sub(client.left)
}

/// 帯の高さを `height` にするときの SetWindowPos の幅と高さ (幅は変えない)。
///
/// # 契約
/// - 後: 今のウィンドウの幅と [`outer_height`] @test(the_edge_is_two_pixels)
#[must_use]
pub const fn outer_size(window: Rect<i32>, height: i32, style: u32) -> [u32; 2] {
    [window.right.saturating_sub(window.left).cast_unsigned(), outer_height(height, style).cast_unsigned()]
}

/// 帯のウィンドウの様式と、作成の様式と、帯の持つ様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Styles {
    /// ウィンドウの様式。
    pub window: u32,
    /// CREATESTRUCT の様式。
    pub created: u32,
    /// [`style`] の答え。
    pub kept: u32,
}

/// 作成の様式のうち帯の持たないビットを、ウィンドウの様式から外した様式。
///
/// # 契約
/// - 後: 作成の様式にあって帯の持たないビットを除く @test(the_edge_is_two_pixels)
#[must_use]
pub const fn added(styles: Styles) -> u32 {
    styles.window & !(styles.created & !styles.kept)
}

/// 行の数。
///
/// # 契約
/// - 後: 最後の帯の行の番号の次 (帯が無ければ 0) @test(bands_keep_their_width_and_do_not_overlap)
#[must_use]
pub const fn rows(placed: &[Placed]) -> usize {
    match placed.last() {
        Some(last) => last.row.saturating_add(1),
        None => 0,
    }
}

/// 長方形の高さ。
///
/// # 契約
/// - 後: 下と上の差 @test(the_edge_is_two_pixels)
#[must_use]
pub const fn tall(rect: Rect<i32>) -> i32 {
    rect.bottom.saturating_sub(rect.top)
}

/// 帯一つ (RB_INSERTBANDW の REBARBANDINFOW)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Band {
    /// hwndChild。
    pub child: u32,
    /// fStyle。
    pub style: u32,
    /// cxMinChild。
    pub width: i32,
    /// cx (欲しい幅)。cxMinChild より大きい帯は、行の余る幅を取る。
    pub wanted: i32,
    /// cyMinChild。
    pub height: i32,
}

/// 帯を置いた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// 行の番号。
    pub row: usize,
    /// 帯の長方形 (クライアント座標)。
    pub band: Rect<i32>,
    /// 子の長方形 (クライアント座標)。
    pub child: Rect<i32>,
}

/// 帯の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Rebar {
    /// 帯 (並びの順)。
    pub bands: Vec<Band>,
    /// Common-Controls 6 の manifest のあるプロセスの帯か。
    pub version6: bool,
    /// 最後に並べたクライアントの幅。
    pub laid: i32,
    /// 最後に並べた高さ。
    pub height: i32,
}

/// 並べ直しで変わるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// 帯の高さ (行の数と子の高さ) が変わる。
    pub height: bool,
    /// ウィンドウの高さが帯の高さと枠に合わない。
    pub resize: bool,
}

/// 並べ直しの一歩。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// `0` 番目の帯の RBN_AUTOBREAK を親に送る。
    AutoBreak(u32),
    /// `0` 番目の帯の RBN_CHILDSIZE を親に送り、子を置く。
    ChildSize(u32),
    /// 帯の高さを変える。
    Resize,
    /// RBN_HEIGHTCHANGE を親に送る。
    HeightChange,
}

/// 作成の様式 `style` の帯が持つ様式。
///
/// # 契約
/// - 拒む: 記録していない様式は `None`
/// - 後: 版 6 は WS_BORDER を除いた様式 @test(sake::guests rebar6::the_default_host_matches_windows) @test(only_the_measured_style)
#[must_use]
pub const fn style(style: u32, version6: bool) -> Option<u32> {
    if style != MEASURED {
        return None;
    }
    Some(if version6 { style & !WS_BORDER } else { style })
}

impl Rebar {
    /// 行ごとの帯の番号の範囲 (始めと、次の行の始め)。
    fn rows(&self, width: i32) -> Vec<(usize, usize)> {
        let (margin, gap) = if self.version6 { (THEMED_MARGIN, THEMED_GAP) } else { (0, GAP) };
        let mut rows: Vec<(usize, usize)> = Vec::new();
        let mut right = 0i32;
        for (at, band) in self.bands.iter().enumerate() {
            let own = band.width.saturating_add(BAND_EXTRA);
            let joined = right.saturating_add(gap).saturating_add(own);
            match rows.last_mut() {
                Some(row) if joined <= width => {
                    row.1 = at.saturating_add(1);
                    right = joined;
                }
                _ => {
                    rows.push((at, at.saturating_add(1)));
                    right = margin.saturating_add(own);
                }
            }
        }
        rows
    }

    /// cx が cxMinChild より大きい帯があるか。
    ///
    /// # 契約
    /// - 後: あれば真 @test(a_wanting_band_takes_the_spare_width)
    #[must_use]
    pub fn wanting(&self) -> bool {
        self.bands.iter().any(|band| band.wanted > band.width)
    }

    /// クライアントの幅 `width` で、どの帯の幅も cx を超えないと分かるか。
    ///
    /// # 契約
    /// - 後: 欲しい幅の帯の cx が `width` 以上 (そのような帯が無ければ真) @test(a_wanting_band_takes_the_spare_width)
    #[must_use]
    pub fn fits(&self, width: i32) -> bool {
        self.bands.iter().all(|band| band.wanted <= band.width || width <= band.wanted)
    }

    /// クライアントの幅 `width` で帯を置く。
    ///
    /// # 契約
    /// - 後: 帯ごとに一つ、並びの順。同じ行の帯は重ならず、行は上から順 @test(bands_keep_their_width_and_do_not_overlap) @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
    #[must_use]
    pub fn place(&self, width: i32) -> Vec<Placed> {
        let (margin, gap) = if self.version6 { (THEMED_MARGIN, THEMED_GAP) } else { (0, GAP) };
        let mut out = Vec::with_capacity(self.bands.len());
        let mut top = 0i32;
        for (row, (start, end)) in self.rows(width).into_iter().enumerate() {
            let Some(held) = self.bands.get(start..end) else { continue };
            let mut tall = 0i32;
            let mut used = margin.saturating_sub(gap);
            for band in held {
                tall = tall.max(band.height);
                used = used.saturating_add(gap).saturating_add(band.width).saturating_add(BAND_EXTRA);
            }
            let spare = width.saturating_sub(used).max(0);
            let mut left = margin;
            for (at, band) in held.iter().enumerate() {
                let (first, last) = (at == 0, at.saturating_add(1) == held.len());
                // cx が cxMinChild より大きい帯は終わりの帯だけで、版 6 でも行の余りを取る。
                let wanting = held.iter().any(|band| band.wanted > band.width);
                let taken = if self.version6 && !wanting { first } else { last };
                let own = band.width.saturating_add(BAND_EXTRA).saturating_add(if taken { spare } else { 0 });
                let right = left.saturating_add(own);
                let inset = if self.version6 && last { 0 } else { CHILD_INSET };
                let bottom = top.saturating_add(tall);
                out.push(Placed { row, band: Rect { left, top, right, bottom }, child: Rect { left, top, right: right.saturating_sub(inset), bottom } });
                left = right.saturating_add(gap);
            }
            top = top.saturating_add(tall).saturating_add(ROW_GAP);
        }
        out
    }

    /// 置き方 `placed` へ並べ直すときの歩み。
    ///
    /// # 契約
    /// - 後: 子の知らせは帯の順。版 6 は行を始める二番目より後の帯の RBN_AUTOBREAK を先に送る。ウィンドウの高さを直すか帯の高さが変われば子の知らせをもう一度送り、RBN_HEIGHTCHANGE は帯の高さが変わったときだけ @test(steps_announce_every_band) @test(sake::guests rebar::the_default_host_matches_windows) @test(sake::guests rebar6::the_default_host_matches_windows)
    #[must_use]
    pub fn steps(&self, placed: &[Placed], change: Change) -> Vec<Step> {
        let mut breaks = Vec::new();
        let mut sizes = Vec::new();
        let mut row = 0usize;
        let mut at = 0u32;
        for one in placed {
            // 版 6 は、二番目より後の行を始める帯を知らせる。
            if self.version6 && one.row != row {
                breaks.push(Step::AutoBreak(at));
            }
            sizes.push(Step::ChildSize(at));
            row = one.row;
            at = at.wrapping_add(1);
        }
        let mut out = Vec::new();
        out.extend_from_slice(&breaks);
        out.extend_from_slice(&sizes);
        if change.resize {
            out.push(Step::Resize);
        }
        if change.height {
            out.extend_from_slice(&breaks);
            out.push(Step::HeightChange);
            out.extend_from_slice(&breaks);
        }
        if change.resize || change.height {
            out.extend_from_slice(&sizes);
        }
        out
    }
}

/// `placed` の帯の全体の高さ。
///
/// # 契約
/// - 後: 一番下の帯の下の端 (帯が無ければ 0) @test(bands_keep_their_width_and_do_not_overlap)
#[must_use]
pub fn height(placed: &[Placed]) -> i32 {
    let mut height = 0i32;
    for one in placed {
        height = height.max(one.band.bottom);
    }
    height
}
