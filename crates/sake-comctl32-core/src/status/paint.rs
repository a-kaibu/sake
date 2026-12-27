//! 状態の帯の絵 (Windows 実機 guest/statuspaint.golden・statuspaint6.golden)。
//!
//! - 版 5.82 の区画は、面の色に DrawEdge の BDR_SUNKENOUTER の枠 (左と上が影の色、右と下が明るい色)。区画の外は塗らない。
//! - 版 6 の区画は地を塗らず、右の端の列に区切りの線を引く。
//! - 右の端が -1 の区画は、つまみがあれば帯の右の端まで枠を伸ばし、版 6 は区切りの線を引かない。
//! - 文字は区画の左から 2、区画の高さの中央で、版 5.82 は枠の内側 (つまみがある区画は帯の右の端の 15 手前まで)、版 6 は
//!   SB_GETRECT の長方形の内側だけに描く。

use sake_geom::{Point, Rect, Size};

use super::Status;

/// 文字の、区画の左の端からの位置。
const TEXT_INDENT: i32 = 2;
/// 版 5.82 のつまみがある区画の文字が止まる、帯の右の端からの距離。
const GRIP_TEXT_STOP: i32 = 15;
/// 版 5.82 のつまみの正方形の一辺。
const GRIP_SIDE: i32 = 12;
/// 版 5.82 のつまみの斜めの線の数と間。
const STRIPES: i32 = 3;
const STRIPE_STEP: i32 = 4;
/// 版 6 のつまみの点の一辺、点の間、一段の点の数の上限。
const DOT: i32 = 2;
const DOT_STEP: i32 = 3;
const DOTS: i32 = 3;
/// 版 6 の一番右下の点の、帯の右下からの距離。
const DOT_INSET: i32 = 4;

/// 描き方を決める幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// つまみの幅 (無ければ 0)。
    pub grip: i32,
    /// 書体の tmHeight。
    pub tall: i32,
}

/// 絵の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// COLOR_BTNFACE。
    Face,
    /// COLOR_BTNHIGHLIGHT。
    Highlight,
    /// COLOR_BTNSHADOW。
    Shadow,
    /// 版 6 の区切りの線。
    Separator,
    /// 版 6 のつまみの点。
    Dot,
}

/// 描くもの一つ (座標は帯のクライアント)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// 矩形を塗る。
    Fill(Rect<i32>, Shade),
    /// `part` 番目の区画の文字を、`at` を左上にして `within` の内側だけに書く。
    Text {
        /// 区画の番号。
        part: usize,
        /// 文字の左上。
        at: Point<i32>,
        /// 描く範囲。
        within: Rect<i32>,
    },
}

/// 画面に出した帯の地 (WM_ERASEBKGND): 面の色で塗り、版 6 は上の端の行に区切りの色の線を引く。
///
/// # 契約
/// - 後: 帯の全体を塗ってから線 @test(sake::guests statusshow::the_default_host_matches_windows) @test(sake::guests statusshow6::the_default_host_matches_windows) @test(the_ground_covers_the_bar)
#[must_use]
pub fn ground(client: Size<i32>, version6: bool) -> Vec<Draw> {
    let whole = Rect { left: 0, top: 0, right: client.width, bottom: client.height };
    let mut out = vec![Draw::Fill(whole, Shade::Face)];
    if version6 {
        out.push(Draw::Fill(Rect { bottom: 1, ..whole }, Shade::Separator));
    }
    out
}

/// 左上 `left`・`top` の一辺 `side` の正方形。
const fn square(left: i32, top: i32, side: i32) -> Rect<i32> {
    Rect { left, top, right: left.saturating_add(side), bottom: top.saturating_add(side) }
}

/// `rect` を四方から 1 縮める。
const fn inner(rect: Rect<i32>) -> Rect<i32> {
    Rect { left: rect.left.saturating_add(1), top: rect.top.saturating_add(1), right: rect.right.saturating_sub(1), bottom: rect.bottom.saturating_sub(1) }
}

/// 版 5.82 の区画の枠と面。
fn sunken(rect: Rect<i32>, out: &mut Vec<Draw>) {
    let Rect { left, top, right, bottom } = rect;
    out.push(Draw::Fill(Rect { left, top, right: right.saturating_sub(1), bottom: top.saturating_add(1) }, Shade::Shadow));
    out.push(Draw::Fill(Rect { left, top, right: left.saturating_add(1), bottom: bottom.saturating_sub(1) }, Shade::Shadow));
    out.push(Draw::Fill(Rect { left, top: bottom.saturating_sub(1), right, bottom }, Shade::Highlight));
    out.push(Draw::Fill(Rect { left: right.saturating_sub(1), top, right, bottom }, Shade::Highlight));
    out.push(Draw::Fill(inner(rect), Shade::Face));
}

/// 版 5.82 のつまみ: 面の色の正方形を敷き、斜めの線 (明るい色 1、影の色 2) を三本引く。
fn stripes(client: Size<i32>, out: &mut Vec<Draw>) {
    let left = client.width.saturating_sub(GRIP_SIDE);
    let top = client.height.saturating_sub(GRIP_SIDE);
    out.push(Draw::Fill(square(left, top, GRIP_SIDE), Shade::Face));
    // 右の端の列と下の端の行には線を引かない。線の両端は正方形の上と左へ 1 はみ出す。
    let last = GRIP_SIDE.saturating_sub(2);
    for dy in -1..=last {
        for dx in -1..=last {
            let from = dx.saturating_add(dy).saturating_sub(GRIP_SIDE).saturating_add(STRIPE_STEP).saturating_sub(1);
            if from < 0 || from >= STRIPES.saturating_mul(STRIPE_STEP) {
                continue;
            }
            let shade = match from.checked_rem(STRIPE_STEP) {
                Some(0) => Shade::Highlight,
                Some(1 | 2) => Shade::Shadow,
                _ => continue,
            };
            out.push(Draw::Fill(square(left.saturating_add(dx), top.saturating_add(dy), 1), shade));
        }
    }
}

/// 版 6 のつまみ: 右下の角に三段の三角の形に並ぶ点。
fn dots(client: Size<i32>, out: &mut Vec<Draw>) {
    for row in 0..DOTS {
        for column in 0..DOTS.saturating_sub(row) {
            let left = client.width.saturating_sub(DOT_INSET).saturating_sub(column.saturating_mul(DOT_STEP));
            let top = client.height.saturating_sub(DOT_INSET).saturating_sub(row.saturating_mul(DOT_STEP));
            out.push(Draw::Fill(square(left, top, DOT), Shade::Dot));
        }
    }
}

impl Status {
    /// 帯のクライアントの大きさ `client` と、つまみの幅と書体の高さ `room` のときに描くもの。
    ///
    /// # 契約
    /// - 拒む: [`Status::rects`] の拒むもの、枠の描けない幅の区画、つまみに届く -1 でない端は `None` (測っていない)
    /// - 後: 区画ごとの枠か区切りと文字、つまみがあればその後につまみ @test(sake::guests statuspaint::the_default_host_matches_windows) @test(sake::guests statuspaint6::the_default_host_matches_windows) @test(parts_are_painted_inside_the_bar) @test(paint_stays_inside)
    #[must_use]
    pub fn paint(&self, client: Size<i32>, room: Room) -> Option<Vec<Draw>> {
        let Room { grip, tall } = room;
        let rects = self.rects(client, grip)?;
        let mut out = Vec::new();
        for (index, (part, &found)) in self.parts.iter().zip(&rects).enumerate() {
            let under = grip > 0 && part.end == -1;
            if grip > 0 && !under && found.right >= client.width.saturating_sub(grip) {
                return None;
            }
            let right = if under { client.width } else { found.right };
            let rect = Rect { right, ..found };
            if right.saturating_sub(rect.left) < 2 {
                return None;
            }
            if !self.version6 {
                sunken(rect, &mut out);
            } else if !under {
                out.push(Draw::Fill(Rect { left: right.saturating_sub(1), bottom: rect.bottom.saturating_sub(1), ..rect }, Shade::Separator));
            }
            if !part.text.is_empty() {
                let spare = rect.bottom.saturating_sub(rect.top).saturating_sub(tall);
                let top = rect.top.saturating_add(spare.checked_div(2)?);
                let at = Point { x: rect.left.saturating_add(TEXT_INDENT), y: top };
                let within = if self.version6 {
                    inner(found)
                } else if under {
                    Rect { right: client.width.saturating_sub(GRIP_TEXT_STOP), ..inner(rect) }
                } else {
                    inner(rect)
                };
                out.push(Draw::Text { part: index, at, within });
            }
        }
        if grip > 0 {
            if self.version6 {
                dots(client, &mut out);
            } else {
                stripes(client, &mut out);
            }
        }
        Some(out)
    }
}
