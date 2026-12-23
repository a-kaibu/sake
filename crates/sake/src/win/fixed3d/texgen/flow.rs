//! 変換した頂点をバッファへ書くときの、座標の並び (IDirect3DDevice8::ProcessVertices)。
//!
//! 節: D3D8.PROCESS.SETS (大きさの変わらない行列だけなら、元の組をそのままの並びで、行列を通した組だけを替えて書く)、D3D8.PROCESS.FLOW
//! (位置や法線から作る段、大きさの変わる行列、同じ組を行列に通す段と他の段の両方が読むときは、段の順に、段の読む座標を詰めて書く。まだ
//! 行列に通していない組を二度は書かない)。

use super::{Coordinates, Matrix, Origin, Seen, through};
use crate::guest::host_len;
use crate::win::fixed3d::layout::Layout;

/// 頂点に無い組を読む段の、書く語の数。
const STRAY: u32 = 2;

/// 書く座標の一つ。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    /// 頂点の組の語のまま。
    Set(u32),
    /// 頂点の組を行列に通した初めの `count` 個。
    Moved { set: u32, matrix: Matrix, count: u32 },
    /// 位置や法線から作った座標を、行列があれば通した初めの `count` 個。
    Made { origin: Origin, matrix: Option<Matrix>, count: u32 },
    /// 頂点に無い組: 初めの組から続く語。組の無い頂点なら、変換する前の位置から続く語。
    Stray,
}

/// 書く座標の並び。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::win::fixed3d) struct Course {
    /// 書く順の座標。
    pieces: Vec<Piece>,
    /// 元の組のままの並びか。
    is_kept: bool,
}

/// 段の作り方 `stage` の、形 `layout` の頂点で書く座標。
///
/// # 契約
/// - 後: 位置や法線から作る段は 3 語、行列のある段はその数、他は組のまま @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 作り方はどれでも (表を引くだけ)
#[flux_rs::spec(fn(&Coordinates, Layout) -> Piece)]
fn piece(stage: &Coordinates, layout: Layout) -> Piece {
    let Coordinates { set, origin, transform } = *stage;
    match (origin, transform) {
        (Origin::Set, _) if set >= layout.sets => Piece::Stray,
        (Origin::Set, None) => Piece::Set(set),
        (Origin::Set, Some(transform)) => Piece::Moved { set, matrix: transform.matrix, count: transform.count },
        (Origin::Normal | Origin::Position | Origin::Reflection, transform) => {
            Piece::Made { origin, matrix: transform.map(|transform| transform.matrix), count: transform.map_or(3, |transform| transform.count) }
        }
    }
}

impl Piece {
    /// 読む頂点の組の番号。作る座標なら `None`。
    ///
    /// # 契約
    /// - 拒む: 作る座標なら `None`
    /// - 後: 無い組は初めの組 @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 組の番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    const fn source(&self) -> Option<u32> {
        match self {
            Piece::Set(set) | Piece::Moved { set, .. } => Some(*set),
            Piece::Stray => Some(0),
            Piece::Made { .. } => None,
        }
    }

    /// 行列に通す組か。
    ///
    /// # 契約
    /// - 後: `Moved` なら真 @test(sake::guests d3d8process::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn is_moved(&self) -> bool {
        matches!(self, Piece::Moved { .. })
    }

    /// 形 `layout` の頂点での語の数。
    ///
    /// # 契約
    /// - 後: 組のままなら組の数 @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語の数はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self, Layout) -> u32)]
    const fn count(&self, layout: Layout) -> u32 {
        match self {
            Piece::Set(set) => layout.count(*set),
            Piece::Moved { count, .. } | Piece::Made { count, .. } => *count,
            Piece::Stray => STRAY,
        }
    }
}

impl Course {
    /// 段の作り方 `stages` (初めの無効な段より前) で、形 `layout` の頂点から書く座標。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の並び @test(sake::guests d3d8process::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&[Coordinates], Layout) -> Self)]
    pub(in crate::win::fixed3d) fn of(stages: &[Coordinates], layout: Layout) -> Self {
        let pieces: Vec<Piece> = stages.iter().map(|stage| piece(stage, layout)).collect();
        let shared = |piece: &Piece| pieces.iter().filter(|other| other.source() == piece.source()).count() > 1;
        let turns = |piece: &Piece| match piece {
            Piece::Made { .. } => true,
            Piece::Moved { set, count, .. } => *count != layout.count(*set) || shared(piece),
            Piece::Set(_) | Piece::Stray => false,
        };
        if !pieces.iter().any(turns) {
            let moved = |set: u32| pieces.iter().find(|piece| piece.is_moved() && piece.source() == Some(set)).copied();
            return Course { pieces: (0..layout.sets).map(|set| moved(set).unwrap_or(Piece::Set(set))).collect(), is_kept: true };
        }
        let mut kept: Vec<Piece> = Vec::with_capacity(pieces.len());
        for piece in &pieces {
            // その組を初めに読んだ段。行列に通していなければ、通さない段は同じ座標を使う。
            let first = piece.source().and_then(|_| kept.iter().find(|before| before.source() == piece.source()));
            let is_known = !piece.is_moved() && first.is_some_and(|_| !kept.iter().any(|before| before.source() == piece.source() && before.is_moved()));
            if !is_known {
                kept.push(*piece);
            }
        }
        Course { pieces: kept, is_kept: false }
    }

    /// 形 `layout` の頂点から、形 `wanted` の頂点へ書けるか。
    ///
    /// # 契約
    /// - 後: 組のままの並びなら [`Layout::takes`]、他は並びの数だけの組があり、組ごとの数の印の桁を持てば真 @test(sake::guests d3d8process::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Layout, Layout) -> bool)]
    pub(in crate::win::fixed3d) fn fits(&self, layout: Layout, wanted: Layout) -> bool {
        if self.is_kept {
            return wanted.takes(layout);
        }
        host_len(wanted.sets) >= self.pieces.len() && self.pieces.iter().zip(0..).all(|(piece, set)| wanted.holds(set, piece.count(layout)))
    }

    /// 頂点の組 `sets` と、組 (無ければ位置) から続く語 `tail`、カメラの空間の値 `seen` の頂点の、書く語。
    ///
    /// # 契約
    /// - 後: 並びの順の語 @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (無い語は並べない)
    #[flux_rs::spec(fn(&Self, &[&[u32]], &[u32], &Seen) -> Vec<u32>)]
    pub(in crate::win::fixed3d) fn words(&self, sets: &[&[u32]], tail: &[u32], seen: &Seen) -> Vec<u32> {
        let mut words = Vec::with_capacity(16);
        let bits = |row: [f32; 4], count: u32| row.into_iter().take(host_len(count)).map(f32::to_bits);
        let set = |set: u32| sets.get(host_len(set)).copied().unwrap_or_default();
        for piece in &self.pieces {
            match piece {
                Piece::Set(at) => words.extend(set(*at)),
                Piece::Moved { set: at, matrix, count } => words.extend(bits(through(row(set(*at)), matrix), *count)),
                Piece::Made { origin, matrix, count } => {
                    let row = seen.toward(*origin);
                    words.extend(bits(matrix.as_ref().map_or(row, |matrix| through(row, matrix)), *count));
                }
                Piece::Stray => words.extend(tail.iter().take(host_len(STRAY))),
            }
        }
        words
    }
}

/// 組の語 `set` の、行のベクトル。
///
/// # 契約
/// - 後: 組の値、1、残りは 0 @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(&[u32]) -> [f32; _])]
fn row(set: &[u32]) -> [f32; 4] {
    let mut row = [0.0; 4];
    row.iter_mut().zip(set.iter().map(|word| f32::from_bits(*word)).chain([1.0])).for_each(|(value, given)| *value = given);
    row
}
