//! DrawEdge の対角線の縁 (BF_DIAGONAL。Windows 実機 guest/drawdiag.golden・guest/drawslope.golden)。
//!
//! - 辺の指定が左と上の両方だけ、か右と下の両方だけ (上と左、下と右の組) なら左上から右下への線、他は左下から右上への線。
//! - 線は、長い方の辺を短い方の辺で割った商の画素を一段として、短い方の辺の長さの段を進む。外の一重を引いたら、横を一段の幅、縦を一段の
//!   高さだけ縮めて、内の一重を引く。上の指定があれば左の辺を、無ければ右の辺を動かし、右の指定があれば上の辺を、無ければ下の辺を動かす。
//!   辺の指定と BF_ADJUST の返す矩形はこの縮め方だけで決まる。下の指定があれば線は影の色、無ければ光の色。
//! - BF_MIDDLE は、残った矩形の線の片側を塗る。段の高さが 1 か左上からの線では上の指定が右側、他の (急な) 線では左の指定の無いことが
//!   右側。

use super::{BOTTOM, Edge, LEFT, MONO, RIGHT, TOP, layers};

/// 描く矩形の短い方の辺の上限。これより長い対角線は、画面のどこにも収まらないので扱わない。
pub const LONGEST: i32 = 0x4000;

/// 残った矩形 (左・上・右・下)。
#[derive(Clone, Copy)]
struct Left {
    sides: [i32; 4],
}

/// 一段の形。
#[derive(Clone, Copy)]
struct Step {
    /// 一段の幅。
    wide: i32,
    /// 一段の高さ。
    tall: i32,
    /// 段の数。
    count: i32,
}

impl Left {
    /// 段の形。幅か高さが正でなければ `None`。
    fn step(self) -> Option<Step> {
        let [left, top, right, bottom] = self.sides;
        let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
        if width <= 0 || height <= 0 {
            return None;
        }
        let wide = width.checked_div(height)?.max(1);
        let tall = height.checked_div(width)?.max(1);
        Some(Step { wide, tall, count: width.min(height) })
    }

    /// `rows` 行目から `height` 行の帯。`down` なら上から、他は下から数える。
    const fn band(self, down: bool, rows: i32, height: i32) -> [i32; 2] {
        let [_, top, _, bottom] = self.sides;
        if down {
            let from = top.saturating_add(rows);
            [from, from.saturating_add(height)]
        } else {
            let to = bottom.saturating_sub(rows);
            [to.saturating_sub(height), to]
        }
    }
}

/// 残った矩形の線の片側を塗る矩形。
fn middle(rest: Left, flags: u32, down: bool, color: u8, fills: &mut Vec<([i32; 4], u8)>) {
    let Some(step) = rest.step() else { return };
    let [left, top, right, bottom] = rest.sides;
    let far = if down || step.tall == 1 { flags & TOP != 0 } else { flags & LEFT == 0 };
    let stepped = step.count.saturating_mul(step.tall);
    for index in 0..step.count {
        let rows = index.saturating_mul(step.tall);
        let [from, to] = rest.band(down, rows, step.tall);
        let across = index.saturating_mul(step.wide);
        let [start, end] = if far { [left.saturating_add(across), right] } else { [left, right.min(left.saturating_add(across).saturating_add(step.wide))] };
        if start < end {
            fills.push(([start, from, end, to], color));
        }
    }
    // 急な線の左側は、段の届かない残りの行も幅いっぱいに塗る。
    let height = bottom.saturating_sub(top);
    if !far && step.tall > 1 && stepped < height {
        let [from, to] = rest.band(down, stepped, height.saturating_sub(stepped));
        fills.push(([left, from, right, to], color));
    }
}

/// `rect` に対角線の縁を描く。`shown` は描く縁の形、`valid` は形が正しいか。短い方の辺が [`LONGEST`] より長ければ `None`。
///
/// # 契約
/// - 前: `shown` は 16 より小さい
/// - 後: 上の決まりの塗りと矩形。塗りは `rect` の中 @test(a_diagonal_edge_paints_inside_the_rect) @test(sake::guests drawdiag::the_default_host_matches_windows) @test(sake::guests drawslope::the_default_host_matches_windows)
#[must_use]
pub fn diagonal(rect: [i32; 4], shown: u8, flags: u32, valid: bool) -> Option<Edge> {
    let mut rest = Left { sides: rect };
    if rest.step().is_some_and(|step| step.count > LONGEST) {
        return None;
    }
    let sides = flags & (LEFT | TOP | RIGHT | BOTTOM);
    let down = sides == LEFT | TOP || sides == RIGHT | BOTTOM;
    let mut fills = Vec::new();
    for (lit, shaded) in layers(shown, flags).into_iter().flatten() {
        let Some(step) = rest.step() else { break };
        let color = if flags & BOTTOM != 0 { shaded } else { lit };
        let [left, ..] = rest.sides;
        for index in 0..step.count {
            let from = left.saturating_add(index.saturating_mul(step.wide));
            let [top, bottom] = rest.band(down, index.saturating_mul(step.tall), step.tall);
            fills.push(([from, top, from.saturating_add(step.wide), bottom], color));
        }
        let [left, top, right, bottom] = &mut rest.sides;
        if flags & TOP != 0 {
            *left = left.saturating_add(step.wide);
        } else {
            *right = right.saturating_sub(step.wide);
        }
        if flags & RIGHT != 0 {
            *top = top.saturating_add(step.tall);
        } else {
            *bottom = bottom.saturating_sub(step.tall);
        }
    }
    if valid && flags & super::MIDDLE != 0 {
        middle(rest, flags, down, if flags & MONO != 0 { 5 } else { 15 }, &mut fills);
    }
    let kept = if valid { rest.sides } else { rect };
    Some(Edge { fills, rect: kept, done: valid })
}
