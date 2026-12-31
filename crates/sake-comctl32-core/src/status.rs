//! 状態の帯 (msctls_statusbar32) の区画の置き方と大きさ (Windows 実機 guest/statusbar.golden・statusbar6.golden)。
//!
//! - 帯は親のクライアントの下の端に、親の幅で置く。高さは書体の高さに、版 5.82 は 7、版 6 は 8 を足したもの。
//! - 区画は上を 2 あけ、区画の間は 2。右の端は SB_SETPARTS の値で、-1 (最後の区画) は帯の右まで。
//! - 親が大きさを変えられる (WS_THICKFRAME) ときは、右の端につまみの幅 (版 5.82 は 18、版 6 は 16) を残し、区画の左右の端を
//!   つまみの左で止める。

use sake_geom::{Point, Rect, Size};
use sake_save::Save;

pub mod calls;
pub mod paint;
#[cfg(test)]
mod tests;

/// 区画の数の上限 (SB_SETPARTS)。
pub const LIMIT: u32 = 256;
/// [`LIMIT`] の並びの長さ。
const LIMIT_ENDS: usize = 256;
/// SB_GETBORDERS の左右の枠、上の枠、区画の間。
pub const BORDERS: [u32; 3] = [0, 2, 2];
/// 区画の上の位置。
const TOP: i32 = 2;
/// 区画の間。
const BETWEEN: i32 = 2;
/// WS_CHILD・WS_VISIBLE・SBARS_SIZEGRIP。
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const SBARS_SIZEGRIP: u32 = 0x0100;

/// 作成の様式 `style` の帯が SBARS_SIZEGRIP を持つか。記録した様式は WS_CHILD に WS_VISIBLE と SBARS_SIZEGRIP があるかないかの四つ。
///
/// # 契約
/// - 拒む: 他の旗のある様式は `None`
/// - 後: SBARS_SIZEGRIP の有無 @test(only_the_recorded_styles) @test(sake::guests statusgrip::the_default_host_matches_windows)
#[must_use]
pub const fn sizegrip(style: u32) -> Option<bool> {
    if style & !(WS_VISIBLE | SBARS_SIZEGRIP) != WS_CHILD {
        return None;
    }
    Some(style & SBARS_SIZEGRIP != 0)
}

/// 画面の座標の点 `at` が、幅 `grip` のつまみのある帯 `window` の上にあるか。
///
/// # 契約
/// - 後: 右の端から `grip` 未満の窓の中の点 @test(the_grip_is_the_right_edge) @test(sake::guests statusgrip::the_default_host_matches_windows)
#[must_use]
pub const fn on_grip(window: Rect<i32>, at: Point<i32>, grip: i32) -> bool {
    grip > 0 && at.x >= window.right.saturating_sub(grip) && at.x < window.right && at.y >= window.top && at.y < window.bottom
}

/// WM_NCHITTEST の lParam の画面の座標 (下と上の語の符号つきの値)。
///
/// # 契約
/// - 後: 下の語が x、上の語が y @test(points_are_signed_words)
#[must_use]
pub fn point_of(lparam: u32) -> Point<i32> {
    let [a, b, c, d] = lparam.to_le_bytes();
    Point { x: i32::from(i16::from_le_bytes([a, b])), y: i32::from(i16::from_le_bytes([c, d])) }
}

/// WS_THICKFRAME と WS_MAXIMIZE。
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_MAXIMIZE: u32 = 0x0100_0000;

/// 長方形の幅と高さ。
///
/// # 契約
/// - 後: 右下のクライアント座標 @test(sake::guests statusbar::the_default_host_matches_windows)
#[must_use]
pub const fn extent(rect: Rect<i32>) -> Size<i32> {
    let corner = rect.to_client(Point { x: rect.right, y: rect.bottom });
    Size { width: corner.x, height: corner.y }
}

/// 区画一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Part {
    /// SB_SETPARTS の右の端 (-1 は帯の右まで)。
    pub end: i32,
    /// 文字 (UTF-16、終わりの 0 は持たない)。
    pub text: Vec<u16>,
}

/// 帯の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Status {
    /// 区画。
    pub parts: Vec<Part>,
    /// 帯の書体。
    pub font: u32,
    /// 書体がアプリの WM_SETFONT のものか (帯が消さない)。
    pub lent: bool,
    /// Common-Controls 6 の manifest のあるプロセスの帯か。
    pub version6: bool,
    /// 帯の高さ。
    pub height: i32,
    /// 作成の様式の SBARS_SIZEGRIP。
    pub gripped: bool,
}

/// 版 5.82 の帯の一番低い高さ。
const LEAST: i32 = 20;

/// 帯の書体の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letters {
    /// tmHeight。
    pub tall: i32,
    /// tmInternalLeading。
    pub leading: i32,
}

/// 寸法 `letters` の書体で作る帯の高さ。
///
/// # 契約
/// - 後: 版 5.82 は tmHeight + tmInternalLeading + 4 と 20 の大きい方、版 6 は tmHeight + 8 @test(sake::guests statuspaint::the_default_host_matches_windows) @test(sake::guests statuspaint6::the_default_host_matches_windows) @test(a_small_font_keeps_the_least_height) @test(height_holds_the_font)
#[must_use]
pub fn height(letters: Letters, version6: bool) -> i32 {
    let Letters { tall, leading } = letters;
    if version6 {
        tall.saturating_add(8)
    } else {
        tall.saturating_add(leading).saturating_add(4).max(LEAST)
    }
}

/// SB_SETPARTS の右の端の並び `ends` が記録した形か: 1 個から [`LIMIT`] 個で、0 以上、最後だけ -1 でもよい。
///
/// # 契約
/// - 後: 上の形なら真 @test(only_the_measured_ends)
#[must_use]
pub fn measured(ends: &[i32]) -> bool {
    let Some((&last, rest)) = ends.split_last() else { return false };
    if last < -1 || ends.len() > LIMIT_ENDS {
        return false;
    }
    for &end in rest {
        if end < 0 {
            return false;
        }
    }
    true
}

impl Status {
    /// 様式 `parent` の親の帯のつまみの幅 (無ければ 0)。
    ///
    /// # 契約
    /// - 拒む: つまみが付くはずの最大化した親は `None` (測っていない)
    /// - 後: SBARS_SIZEGRIP の帯か WS_THICKFRAME の親は版 5.82 が 18、版 6 が 16、他は 0 @test(sake::guests statusbar::the_default_host_matches_windows) @test(sake::guests statusbar6::the_default_host_matches_windows) @test(sake::guests statusgrip::the_default_host_matches_windows) @test(sake::guests statusgrip6::the_default_host_matches_windows) @test(only_a_grip_or_a_sizable_parent)
    #[must_use]
    pub const fn grip(&self, parent: u32) -> Option<i32> {
        if !self.gripped && parent & WS_THICKFRAME == 0 {
            return Some(0);
        }
        if parent & WS_MAXIMIZE != 0 {
            return None;
        }
        Some(if self.version6 { 16 } else { 18 })
    }

    /// 区画の右の端を `ends` に替える。残る区画の文字は残す。
    ///
    /// # 契約
    /// - 後: 区画は `ends` の数で、前からある区画の文字は変わらない @test(texts_stay_with_their_parts) @test(sake::guests statusbar::the_default_host_matches_windows)
    pub fn set_ends(&mut self, ends: &[i32]) {
        self.parts.resize(ends.len(), Part { end: -1, text: Vec::new() });
        for (part, &end) in self.parts.iter_mut().zip(ends) {
            part.end = end;
        }
    }

    /// 帯のクライアントの幅 `size.width` と高さ `size.height` の区画の長方形。`grip` はつまみの幅 (無ければ 0)。
    ///
    /// # 契約
    /// - 拒む: つまみが無く、帯の幅を越える端があれば `None` (測っていない)
    /// - 後: 区画ごとに一つで、つまみがあれば左右の端はその左を越えない @test(parts_stay_inside_the_bar) @test(sake::guests statusbar::the_default_host_matches_windows) @test(sake::guests statusbar6::the_default_host_matches_windows)
    #[must_use]
    pub fn rects(&self, size: Size<i32>, grip: i32) -> Option<Vec<Rect<i32>>> {
        let limit = size.width.saturating_sub(grip);
        let mut out = Vec::with_capacity(self.parts.len());
        let mut left = 0i32;
        for part in &self.parts {
            let end = if part.end == -1 { limit } else { part.end };
            if grip == 0 && end > limit {
                return None;
            }
            let right = end.min(limit);
            out.push(Rect { left, top: TOP, right, bottom: size.height });
            let next = right.saturating_add(BETWEEN);
            left = next.min(limit);
        }
        Some(out)
    }
}

/// 親のクライアント `parent` の中に高さ `height` の帯を置く、親のクライアント座標の長方形。
///
/// # 契約
/// - 後: 親の下の端に、親の幅で置く @test(the_bar_sits_at_the_bottom) @test(sake::guests statusbar::the_default_host_matches_windows)
#[must_use]
pub const fn seat(parent: Size<i32>, height: i32) -> Rect<i32> {
    Rect { left: 0, top: parent.height.saturating_sub(height), right: parent.width, bottom: parent.height }
}

/// 長方形 `seat` に置く SetWindowPos の x・y・cx・cy。
///
/// # 契約
/// - 後: 左上と、右下との差 @test(the_bar_sits_at_the_bottom)
#[must_use]
pub const fn placing(seat: Rect<i32>) -> [u32; 4] {
    [seat.left.cast_unsigned(), seat.top.cast_unsigned(), seat.right.wrapping_sub(seat.left).cast_unsigned(), seat.bottom.wrapping_sub(seat.top).cast_unsigned()]
}
