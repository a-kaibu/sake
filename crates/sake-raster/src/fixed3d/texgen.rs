//! 段のテクスチャの座標の作り方: 頂点の組か、カメラの空間の位置と法線から作り、テクスチャの行列に通す。
//!
//! 節: D3D9.STAGE.TCI (段ごとに D3DTSS_TEXCOORDINDEX の組)、D3D8.STAGE.STRAY (頂点に無い組の読む値)、D3D9.STAGE.TCIGEN、D3D9.STAGE.TEXXFORM
//! (変換した頂点には掛けない)。

use sake_num::{Absent, OrAbsent as _};

use super::length::{dot, unit};
use crate::single::narrow;

pub(super) mod flow;

/// 行ごとの 4 × 4 の行列。
pub type Matrix = [f32; 16];

/// 行のベクトル `row` と行列 `matrix` の積。
///
/// # 契約
/// - 後: 0 から行の順に足した単精度の和 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn through(row: [f32; 4], matrix: &Matrix) -> [f32; 4] {
    let mut sums = [0.0; 4];
    for (value, line) in row.iter().zip(matrix.as_chunks::<4>().0) {
        for (sum, entry) in sums.iter_mut().zip(line) {
            *sum += value * entry;
        }
    }
    sums
}

/// 行列 `a` と `b` の積。
///
/// # 契約
/// - 後: 行ごとの [`through`] @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn product(a: &Matrix, b: &Matrix) -> Matrix {
    let mut made = [0.0; 16];
    for (line, row) in made.as_chunks_mut::<4>().0.iter_mut().zip(a.as_chunks::<4>().0) {
        *line = through(*row, b);
    }
    made
}

/// 座標の元 (D3DTSS_TCI)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// 頂点の組。
    Set,
    /// カメラの空間の法線。
    Normal,
    /// カメラの空間の位置。
    Position,
    /// カメラの空間の反射の向き。
    Reflection,
}

/// テクスチャの行列の通し方 (D3DTSS_TEXTURETRANSFORMFLAGS)。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Transform {
    /// 使う座標の数 (1 から 4)。
    count: u32,
    /// 最後の座標で割るか。
    projected: bool,
    /// 行列。
    matrix: Matrix,
}

/// 段の座標の作り方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coordinates {
    /// 頂点の組の番号。
    set: u32,
    /// 元。
    origin: Origin,
    /// 行列。
    transform: Option<Transform>,
}

/// 変換する頂点に無い組を、行列を通さずに読む段の座標 (D3D8.STAGE.STRAY)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Stray {
    /// 0。
    Zero,
    /// 頂点の初めの組。組の無い頂点なら、変換する前の位置の横と縦。
    First,
    /// 作り方の作る座標。
    Made(Coordinates),
}

impl Stray {
    /// 段の作り方 `stages` (初めの無効な段より前) で描く、組が `count` 個の頂点の読み方。
    ///
    /// # 契約
    /// - 後: 作るか行列を通す初めの段が 0 番か頂点の組の段なら `First`、後の段で位置か法線から作るなら `Made`、無ければ `Zero` @test(sake::guests d3d8rules::the_default_host_matches_windows) @kani(fixed3d_strays)
    pub(super) fn of<I: Iterator<Item = Coordinates>>(stages: I, count: u32) -> Self {
        for (index, coordinates) in stages.enumerate() {
            let is_set = coordinates.origin == Origin::Set;
            if !is_set || (coordinates.transform.is_some() && coordinates.set < count) {
                return if is_set || index == 0 { Stray::First } else { Stray::Made(coordinates) };
            }
        }
        Stray::Zero
    }

    /// 位置の語 `place`、組 `sets`、カメラの空間の値 `seen` の頂点で読む座標。
    ///
    /// # 契約
    /// - 後: 読み方の座標 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    pub(super) fn read(&self, place: &[u32], sets: &[&[u32]], seen: &Seen) -> Read {
        let first = Coordinates { set: 0, origin: Origin::Set, transform: None };
        match self {
            Stray::Zero => [0.0, 0.0, 1.0, 0.0, 0.0],
            Stray::First if sets.is_empty() => first.passed(&[place]),
            Stray::First => first.passed(sets),
            Stray::Made(coordinates) => coordinates.made(sets, seen),
        }
    }
}

/// 段の座標の一揃い: 横、縦、割る値、三つ目、四つ目。
pub(super) type Read = [f32; 5];

/// 頂点の座標の元になる値。
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen {
    /// カメラの空間の位置。
    pub(super) place: [f32; 4],
    /// カメラの空間の法線 (無ければ 0)。
    pub(super) normal: [f32; 3],
    /// D3DRS_LOCALVIEWER か。
    pub(super) local: bool,
}

impl Seen {
    /// 元 `origin` から作る、行のベクトル。
    ///
    /// # 契約
    /// - 後: 法線、位置、反射の向きに 1 を続けた値。頂点の組は値を持たないので 0 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn toward(&self, origin: Origin) -> [f32; 4] {
        let [px, py, pz, _] = self.place;
        let [nx, ny, nz] = self.normal;
        match origin {
            Origin::Set => [0.0; 4],
            Origin::Normal => [nx, ny, nz, 1.0],
            Origin::Position => [px, py, pz, 1.0],
            Origin::Reflection => {
                let eye = if self.local { unit([px, py, pz]).0.map(|value| -value) } else { [0.0, 0.0, -1.0] };
                let ([ex, ey, ez], along) = (eye, dot(eye, self.normal));
                [2.0 * along * nx - ex, 2.0 * along * ny - ey, 2.0 * along * nz - ez, 1.0]
            }
        }
    }
}

/// 座標の作り方の状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoordinateCodes {
    /// D3DTSS_TEXCOORDINDEX。
    pub index: u32,
    /// D3DTSS_TEXTURETRANSFORMFLAGS。
    pub flags: u32,
}

impl Coordinates {
    /// 座標を成分の数で割るか (D3DTTFF_PROJECTED)。
    ///
    /// # 契約
    /// - 後: 行列を通して割る作り方なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub fn is_projected(&self) -> bool {
        self.transform.as_ref().is_some_and(|transform| transform.projected)
    }

    /// 状態の番号と、行列 `matrix` の作り方。
    ///
    /// # 契約
    /// - 拒む: 測っていない作り方か旗なら `None`
    /// - 後: 作り方。旗の 0 は行列を通さない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(CoordinateCodes { index, flags }: CoordinateCodes, matrix: Matrix) -> Option<Self> {
        let origin = match index >> 16 {
            // Direct3D 8 に無い球の写し (4) は、頂点の組になる。
            0 | 4 => Origin::Set,
            1 => Origin::Normal,
            2 => Origin::Position,
            3 => Origin::Reflection,
            _ => return None,
        };
        let transform = match (flags & 0xFF, flags & !0x1FF) {
            (0, _) if flags == 0 => None,
            (count @ 1..=4, 0) => Some(Transform { count, projected: flags & 0x100 != 0, matrix }),
            _ => return None,
        };
        Some(Coordinates { set: index & 0xFFFF, origin, transform })
    }

    /// 変換した頂点の座標 (横、縦、割る値、三つ目)。`sets` は頂点の組。
    ///
    /// # 契約
    /// - 後: 組の初めの二つ。行列は通さない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn passed(&self, sets: &[&[u32]]) -> Read {
        let [u, v, _, fourth] = row(sets, self.set);
        [u, v, 1.0, third(sets, self.set), fourth]
    }

    /// 変換した頂点の、段の座標 (横、縦、割る値、三つ目)。`sets` は頂点の組、`is_own` は段と同じ番号の組が頂点にあるか。
    ///
    /// # 契約
    /// - 後: 座標を作る段は、段と同じ番号の組が無ければ 0。他は組の初めの二つ (D3D8.TCI.PLACED) @test(sake::guests d3d8placed::the_default_host_matches_windows)
    pub(super) fn placed(&self, is_own: bool, sets: &[&[u32]]) -> Read {
        match self.origin {
            Origin::Set => self.passed(sets),
            Origin::Normal | Origin::Position | Origin::Reflection => self.passed(if is_own { sets } else { &[] }),
        }
    }

    /// 頂点シェーダーの出力 `coordinates` を読む段の座標 (横、縦、割る値、三つ目)。行列は通さず、投影の旗の割る値だけを選ぶ。
    ///
    /// # 契約
    /// - 後: 段の読む番号の出力 (無い出力は 0)。割る値は、投影するなら数によらず四つ目、しないなら 1 @test(sake::guests d3d8vsdraw::the_default_host_matches_windows)
    pub(super) fn shaded(&self, coordinates: &[Option<(u32, [f32; 4])>; 8]) -> Read {
        let (count, [u, v, w, q]) = coordinates.get(sake_mem::guest::host_len(self.set)).copied().flatten().absent(Absent::Windows("d3d8vsdraw"), (0, [0.0; 4]));
        let third = if count >= 3 { w } else { 0.0 };
        match self.transform {
            Some(Transform { count: 1, projected, .. }) => [u, 0.0, if projected { q } else { 1.0 }, 0.0, q],
            Some(Transform { projected: true, .. }) => [u, v, q, third, q],
            Some(Transform { .. }) | None => [u, v, 1.0, third, q],
        }
    }

    /// 組が `count` 個の頂点に無い組を読むか (行列があっても通さない)。
    ///
    /// # 契約
    /// - 後: 組の作り方で、番号が `count` 以上なら真 @kani(fixed3d_strays)
    pub(super) const fn strays(&self, count: u32) -> bool {
        matches!(self.origin, Origin::Set) && self.set >= count
    }

    /// 変換する頂点の座標 (横、縦、割る値、三つ目)。`sets` は頂点の組、`seen` はカメラの空間の値。
    ///
    /// # 契約
    /// - 後: 作った行のベクトルを行列に通した、初めの二つと割る値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn made(&self, sets: &[&[u32]], seen: &Seen) -> Read {
        let made = if self.origin == Origin::Set { row(sets, self.set) } else { seen.toward(self.origin) };
        let Some(Transform { count, projected, matrix }) = &self.transform else {
            let [u, v, w, q] = made;
            let third = if self.origin == Origin::Set { third(sets, self.set) } else { w };
            return [u, v, 1.0, third, q];
        };
        let [u, v, w, q] = through(made, matrix);
        match (count, projected) {
            (1, _) => [u, 0.0, 1.0, 0.0, q],
            (2, _) => [u, v, 1.0, 0.0, q],
            (3, true) => [u, v, w, w, q],
            (4, true) => [u, v, q, w, q],
            _ => [u, v, 1.0, w, q],
        }
    }
}

/// 頂点の組 `sets` の `index` 番目の、行のベクトル。
///
/// # 契約
/// - 後: 組の数、1、残りは 0。無い組はどれも 0 (Direct3D 8)、数が一つの組は 0 に続く残り @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn row(sets: &[&[u32]], index: u32) -> [f32; 4] {
    let words = sets.get(sake_mem::guest::host_len(index)).copied().absent_default(Absent::PastEnd);
    let mut made = [0.0; 4];
    for (value, word) in made.iter_mut().zip(words.iter().map(|word| f32::from_bits(*word)).chain([1.0])) {
        *value = word;
    }
    match (words.len(), made) {
        (0, _) => [0.0; 4],
        (1, [_, _, z, q]) => [0.0, 0.0, z, q],
        (_, made) => made,
    }
}

/// 組 `index` の三つ目の値。三つ以上の値を持たない組は 0。
///
/// # 契約
/// - 後: 組の三つ目の値 @test(sake::guests d3d8psdep::the_default_host_matches_windows)
fn third(sets: &[&[u32]], index: u32) -> f32 {
    f32::from_bits(sets.get(sake_mem::guest::host_len(index)).and_then(|words| words.get(2)).copied().absent(Absent::PastEnd, 0))
}

/// 列 `[a, b, c, d]` の行列式。
///
/// # 契約
/// - 後: 初めの二列と残りの二列の小行列式の積の和 @test(sake::guests d3d8rules::the_default_host_matches_windows) @kani(fixed3d_volumes)
pub(super) const fn volume([[a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3], [d0, d1, d2, d3]]: [[f64; 4]; 4]) -> f64 {
    (a0 * b1 - a1 * b0) * (c2 * d3 - c3 * d2) - (a0 * b2 - a2 * b0) * (c1 * d3 - c3 * d1) + (a0 * b3 - a3 * b0) * (c1 * d2 - c2 * d1)
        + (a1 * b2 - a2 * b1) * (c0 * d3 - c3 * d0) - (a1 * b3 - a3 * b1) * (c0 * d2 - c2 * d0) + (a2 * b3 - a3 * b2) * (c0 * d1 - c1 * d0)
}

/// 法線 `normal` の、逆行列 `back` でのカメラの空間の向き。
///
/// # 契約
/// - 後: 逆行列の転置を (法線、0) に掛けた初めの三つを、単精度で x、y、z の順に足した値。行列の最後の列も効く (D3D8.STAGE.NORMAL) @test(sake::guests d3d8rules::the_default_host_matches_windows) @test(sake::guests d3d8process::the_default_host_matches_windows)
pub(super) fn turned([nx, ny, nz]: [f32; 3], back: &Matrix) -> [f32; 3] {
    let [xx, xy, xz, _, yx, yy, yz, _, zx, zy, zz, _, ..] = *back;
    [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]].map(|[x, y, z]| x * nx + y * ny + z * nz)
}

/// 行列 `matrix` の逆行列。
///
/// # 契約
/// - 後: 倍精度のクラメルの式の解を単精度へ丸めた行列 @test(sake::guests d3d8process::the_default_host_matches_windows)
pub(super) fn undone(matrix: &Matrix) -> Matrix {
    let [a0, b0, c0, d0, a1, b1, c1, d1, a2, b2, c2, d2, a3, b3, c3, d3] = matrix.map(f64::from);
    let (a, b, c, d) = ([a0, a1, a2, a3], [b0, b1, b2, b3], [c0, c1, c2, c3], [d0, d1, d2, d3]);
    let whole = volume([a, b, c, d]);
    let [x, y, z, w] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
        .map(|row| [[row, b, c, d], [a, row, c, d], [a, b, row, d], [a, b, c, row]].map(|columns| narrow(volume(columns) / whole)));
    let ([xx, yx, zx, wx], [xy, yy, zy, wy], [xz, yz, zz, wz], [xw, yw, zw, ww]) = (x, y, z, w);
    [xx, xy, xz, xw, yx, yy, yz, yw, zx, zy, zz, zw, wx, wy, wz, ww]
}

/// 行列 `matrix` を掛けると、与えた列になる列。
///
/// # 契約
/// - 後: 逆行列 ([`undone`]) を単精度で掛けた値 @test(sake::guests d3d8rules::the_default_host_matches_windows)
pub(super) fn solved(matrix: &Matrix, [a, b, c, d]: [f32; 4]) -> [f32; 4] {
    let [xx, xy, xz, xw, yx, yy, yz, yw, zx, zy, zz, zw, wx, wy, wz, ww] = undone(matrix);
    [[xx, xy, xz, xw], [yx, yy, yz, yw], [zx, zy, zz, zw], [wx, wy, wz, ww]].map(|[x, y, z, w]| x * a + y * b + z * c + w * d)
}

#[cfg(test)]
mod tests {
    use super::{CoordinateCodes, Coordinates};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn only_a_counted_transform_with_the_flag_divides(flags in 0u32..0x200) {
            let made = Coordinates::of(CoordinateCodes { index: 0, flags }, [0.0; 16]);
            let counted = (1..=4).contains(&(flags & 0xff));
            prop_assert!(made.is_none_or(|made| made.is_projected() == (counted && flags & 0x100 != 0)));
        }
    }
}
