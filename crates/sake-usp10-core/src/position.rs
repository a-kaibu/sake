//! 文字の番号と横の位置の対応 (ScriptCPtoX と ScriptXtoCP)。
//!
//! 答えは Windows 実機 (guest/uspmath.golden) で測った。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::division::floor_div;

/// 同じグリフの塊に入る文字の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cluster {
    /// 最初の文字の番号。
    first: i32,
    /// 文字の数。
    chars: i32,
    /// 並びの向きに測った、塊の始まりの位置。
    start: i32,
    /// 塊のグリフの進みの和。
    width: i32,
}

/// 塊の中の、文字の途中で止まる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stops {
    /// 文字の数で等分した境目のどこでも。
    Every,
    /// 塊の両端だけ (SCRIPT_PROPERTIES の fNeedsCaretInfo の文字の種類)。
    Ends,
}

/// 一つの部分の、文字と位置の対応。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    clusters: Vec<Cluster>,
    /// 文字の数。
    chars: i32,
    /// 全体の幅。
    total: i32,
    /// 右から左へ並ぶか。
    backward: bool,
    /// 塊の中の止まる所。
    stops: Stops,
}

/// 塊の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Width(pub i32);

/// 塊の幅と文字の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// 幅。
    pub width: Width,
    /// 文字の数。
    pub chars: i32,
}

/// 塊 `block` の中の `part` 番目の境目 (文字の数の等分) の、塊の始まりからの距離。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない位置なら `None`
/// - 後: 幅を文字の数で等分した位置を床へ丸めた値。0 番は 0、最後は幅 @kani(usp10_cluster_ends) @kani(usp10_cluster_edges)
///
/// 篩型で絞らない: 幅はどの値でも (割るだけ)
#[must_use]
#[flux_rs::spec(fn(Block, i32) -> Option<i32>)]
pub fn within(block: Block, part: i32) -> Option<i32> {
    let Block { width: Width(width), chars } = block;
    i32::try_from(floor_div(i64::from(width).wrapping_mul(i64::from(part)), i64::from(chars))).ok()
}

/// 塊の始まりから `at` の位置の、文字の番号 (塊の中) と、文字の後ろの半分か。
///
/// # 契約
/// - 拒む: 番号が 32 ビットに収まらなければ `None`
/// - 後: 塊を文字の数の二倍に等分した区間の番号の、二で割った商と余り @kani(usp10_cluster_halves)
///
/// 篩型で絞らない: 位置はどの値でも (割るだけ)
#[must_use]
#[flux_rs::spec(fn(Block, i32) -> Option<(i32, i32)>)]
pub fn half(block: Block, at: i32) -> Option<(i32, i32)> {
    let Block { width: Width(width), chars } = block;
    let halves = floor_div(i64::from(at).wrapping_mul(i64::from(chars)).wrapping_mul(2), i64::from(width));
    let halves = i32::try_from(halves).ok()?;
    Some((halves >> 1, halves & 1))
}

/// 並びの向きに測った塊の中の位置 `at` が、幅 `width` の塊の後ろの半分に入るか。
///
/// # 契約
/// - 後: 後ろの半分なら真。ちょうど真ん中は、画面の左の半分に入る @kani(usp10_middle_is_on_the_left) @test(sake::guests uspmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と幅はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(i32, Width, bool) -> bool)]
pub const fn beyond_middle(at: i32, width: Width, backward: bool) -> bool {
    let Width(width) = width;
    let left = width.saturating_sub(at);
    at > left || at == left && backward
}

impl Cluster {
    /// 塊の幅と文字の数。
    const fn block(&self) -> Block {
        Block { width: Width(self.width), chars: self.chars }
    }
}

impl Line {
    /// 文字ごとの塊の先頭のグリフ `clusters` と、グリフの進み `steps` (どちらも画面の左から) の対応。
    ///
    /// # 契約
    /// - 拒む: 文字かグリフが無いか、塊の番号がグリフの外か、文字の順に並びの向きへ進まないか、最初の文字が最初のグリフの塊でないか、幅が溢れれば `None`
    /// - 後: 同じ塊の文字ごとに一つの塊 @test(every_place_is_answered_by_its_cluster) @test(sake::guests uspmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と幅はどの値でも (外なら断る)
    #[flux_rs::spec(fn(&[u16], &[i32], bool, Stops) -> Option<Line>)]
    #[must_use]
    pub fn new(clusters: &[u16], steps: &[i32], backward: bool, stops: Stops) -> Option<Line> {
        let last = steps.len().checked_sub(1)?;
        // 並びの向きに数えたグリフの番号と進み。
        let mut order = Vec::with_capacity(clusters.len());
        for cluster in clusters {
            let glyph = usize::from(*cluster);
            order.push(if backward { last.checked_sub(glyph)? } else { (glyph <= last).then_some(glyph)? });
        }
        let mut starts = Vec::with_capacity(steps.len().checked_add(1)?);
        let mut total = 0i32;
        starts.push(0);
        for at in 0..steps.len() {
            let from = if backward { last.checked_sub(at)? } else { at };
            total = total.checked_add(steps.get(from).copied()?)?;
            starts.push(total);
        }
        if order.first() != Some(&0) || !order.is_sorted() {
            return None;
        }
        let mut found: Vec<Cluster> = Vec::new();
        for (at, glyph) in order.iter().enumerate() {
            if at != 0 && order.get(at.checked_sub(1)?) == Some(glyph) {
                let last = found.last_mut()?;
                last.chars = last.chars.checked_add(1)?;
                continue;
            }
            let next = order.iter().copied().find(|other| other > glyph).absent(Absent::NotFound, steps.len());
            let start = *starts.get(*glyph)?;
            let width = starts.get(next)?.checked_sub(start)?;
            found.push(Cluster { first: i32::try_from(at).ok()?, chars: 1, start, width });
        }
        Some(Line { clusters: found, chars: i32::try_from(clusters.len()).ok()?, total, backward, stops })
    }

    /// 文字 `at` の前の境目か、`trailing` なら後ろの境目の、左からの位置。
    ///
    /// # 契約
    /// - 拒む: [`within`] の拒む位置なら `None`
    /// - 後: 文字の範囲の外は端。塊の中は等分した位置か、両端だけに止まるなら `trailing` の向きの端 @test(every_place_is_answered_by_its_cluster) @test(sake::guests uspmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (端に寄せる)
    #[flux_rs::spec(fn(&Self, i32, bool) -> Option<i32>)]
    fn edge(&self, at: i32, trailing: bool) -> Option<i32> {
        let at = at.max(0);
        for cluster in &self.clusters {
            let part = at.saturating_sub(cluster.first);
            if part >= 0 && part < cluster.chars {
                let part = match self.stops {
                    Stops::Every => part.saturating_add(i32::from(trailing)),
                    Stops::Ends if trailing => cluster.chars,
                    Stops::Ends => 0,
                };
                return Some(if self.backward {
                    let back = within(cluster.block(), cluster.chars.saturating_sub(part))?;
                    self.total.saturating_sub(cluster.start).saturating_sub(cluster.width).saturating_add(back)
                } else {
                    cluster.start.saturating_add(within(cluster.block(), part)?)
                });
            }
        }
        Some(if self.backward { 0 } else { self.total })
    }

    /// ScriptCPtoX の位置: 文字 `at` の前の境目か、`trailing` なら後ろの境目。
    ///
    /// # 契約
    /// - 拒む: [`within`] の拒む位置なら `None`
    /// - 後: 負の番号は並びの始まり、文字の数を越える番号は並びの終わり @test(every_place_is_answered_by_its_cluster) @test(sake::guests uspmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (端に寄せる)
    #[flux_rs::spec(fn(&Self, i32, bool) -> Option<i32>)]
    #[must_use]
    pub fn place(&self, at: i32, trailing: bool) -> Option<i32> {
        self.edge(at, trailing && at >= 0)
    }

    /// ScriptXtoCP の文字: 左から `x` の位置にある文字の番号と、その後ろの境目まで進む文字の数 (前の半分なら 0)。
    ///
    /// # 契約
    /// - 拒む: [`half`] の拒む位置なら `None`
    /// - 後: 並びの始まりより前は (-1, 1)、終わりから後は (文字の数, 0)。両端だけに止まる塊なら、塊の最初の文字と、前の半分なら 0、後ろの半分なら塊の文字の数。右から左へ並べば、位置は右からの距離で、並びの終わりは最後の塊に入る (幅が無ければ、その最初の文字の前の半分) @test(every_place_is_answered_by_its_cluster) @test(sake::guests uspmath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (端に寄せる)
    #[flux_rs::spec(fn(&Self, i32) -> Option<(i32, i32)>)]
    #[must_use]
    pub fn char_at(&self, x: i32) -> Option<(i32, i32)> {
        let along = if self.backward { self.total.saturating_sub(x) } else { x };
        for (at, cluster) in self.clusters.iter().enumerate() {
            let inside = along.saturating_sub(cluster.start);
            let covered = inside >= 0 && inside < cluster.width || self.backward && along == self.total && at.saturating_add(1) == self.clusters.len();
            if covered {
                let (char, trailing) = match self.stops {
                    Stops::Every if cluster.width == 0 => (0, 0),
                    Stops::Every => half(cluster.block(), inside)?,
                    Stops::Ends => (0, if beyond_middle(inside, Width(cluster.width), self.backward) { cluster.chars } else { 0 }),
                };
                return Some((cluster.first.saturating_add(char), trailing));
            }
        }
        Some(if along < 0 { (-1, 1) } else { (self.chars, 0) })
    }

    /// 左から `x` の位置が、どれかの塊の中か、並びの終わりにあるか (左から右の並びだけ)。
    ///
    /// # 契約
    /// - 後: 負の進みで戻った後も、塊の始まりから終わりの前までの位置なら真 @test(every_place_is_answered_by_its_cluster) @test(sake::guests uspstr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, i32) -> bool)]
    pub fn covers(&self, x: i32) -> bool {
        x == self.total || self.clusters.iter().any(|cluster| x >= cluster.start && x < cluster.start.saturating_add(cluster.width))
    }

    /// 全体の幅。
    ///
    /// # 契約
    /// - 後: 進みの和 @test(every_place_is_answered_by_its_cluster)
    ///
    /// 篩型で絞らない: 幅はどの値でも (覚えた値を返すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> i32)]
    pub const fn total(&self) -> i32 {
        self.total
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
