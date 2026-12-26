//! 切り抜きの領域: 装置の画素の集まりを、重ならない長方形の並びで持つ。
//!
//! 長方形 (x, y, 幅, 高さ) が含む画素は、x ≤ 列 < x + 幅 のもの (行も同じ) で、縁の滑らかさによらない
//! (guest/gdipclip.golden)。限りの無い領域は [-2^22, 2^22) の正方形で、全ての組み合わせは集合の演算になる。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use crate::Point;
use sake_geom::Size;
use crate::matrix::Matrix;
use sake_save::Save;
use sake_vector::real::Real;

/// 限りの無い領域の端の画素の番号。
const EDGE: i32 = 0x0040_0000;

/// 画素の長方形 [左, 上, 右, 下) 。右と下は含まない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 左の列。
    #[save(1)]
    pub left: i32,
    /// 上の行。
    #[save(2)]
    pub top: i32,
    /// 右の次の列。
    #[save(3)]
    pub right: i32,
    /// 下の次の行。
    #[save(4)]
    pub bottom: i32,
}

impl Block {
    /// 限りの無い正方形。
    pub const EVERYTHING: Block = Block { left: -EDGE, top: -EDGE, right: EDGE, bottom: EDGE };

    /// 画素を一つも含まないか。
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// 装置の座標の長方形 (左, 上, 右, 下) の含む画素。
    ///
    /// # 契約
    /// - 後: 列は `ceil(左)` から `ceil(右)` の手前まで (行も同じ)。限りの無い正方形の外は切る。NaN は 0 @test(sake::guests gdipclip::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はゲストの値でどの値でも
    #[must_use]
    pub fn covering([left, top, right, bottom]: [Real; 4]) -> Block {
        Block { left: edge(left), top: edge(top), right: edge(right), bottom: edge(bottom) }
    }

    /// 両方に含まれる画素。
    #[must_use]
    pub const fn met(self, other: Block) -> Block {
        Block { left: larger(self.left, other.left), top: larger(self.top, other.top), right: smaller(self.right, other.right), bottom: smaller(self.bottom, other.bottom) }
    }

    /// `other` の外の画素を、重ならない高々四つの長方形にして `out` に足す。
    fn outside(self, other: Block, out: &mut Vec<Block>) {
        let cut = self.met(other);
        if cut.is_empty() {
            out.push(self);
            return;
        }
        let pieces = [
            Block { bottom: cut.top, ..self },
            Block { top: cut.bottom, ..self },
            Block { left: self.left, top: cut.top, right: cut.left, bottom: cut.bottom },
            Block { left: cut.right, top: cut.top, right: self.right, bottom: cut.bottom },
        ];
        for piece in pieces {
            if !piece.is_empty() {
                out.push(piece);
            }
        }
    }
}

/// 長さの単位の長方形 (x, y, 幅, 高さ) を、変換 `world` と一単位の画素数 `dots` で装置の画素にする。
///
/// # 契約
/// - 拒む: 回転か傾きのある変換と、移した後の幅か高さが正でも 0 でもないものは `None`
/// - 後: [`Block::covering`] の画素 @test(sake::guests gdipclip::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はゲストの値でどの値でも
#[must_use]
pub fn placed(rect: [Real; 4], world: &Matrix, dots: Real) -> Option<Block> {
    let [x, y, width, height] = Matrix::placed(rect, world)?;
    let sized = Real::ZERO.at_most(width) && Real::ZERO.at_most(height);
    sized.then(|| Block::covering([x * dots, y * dots, (x + width) * dots, (y + height) * dots]))
}

/// 装置の画素の長方形 `block` を含む、長さの単位の長方形 (x, y, 幅, 高さ)。無い (空の) 領域は原点の大きさ 0 の長方形を同じく戻す。
/// 限りの無い正方形も同じく戻すので、移動の下では左上が移った単精度の数になる。
///
/// # 契約
/// - 拒む: 回転か傾きのある変換と、逆にできない変換は `None`
/// - 後: [`placed`] の逆向き @test(sake::guests gdipclip::the_default_host_matches_windows)
///
/// 篩型で絞らない: 変換はゲストの値でどの値でも
#[must_use]
pub fn bounds_of(block: Option<Block>, world: &Matrix, dots: Real) -> Option<[Real; 4]> {
    let block = block.absent(Absent::Empty, Block { left: 0, top: 0, right: 0, bottom: 0 });
    let number = |value: i32| Real::from_int(value);
    let size = |from: i32, to: i32| number(to.saturating_sub(from));
    let device = [number(block.left), number(block.top), size(block.left, block.right), size(block.top, block.bottom)];
    let [m11, m12, m21, m22, dx, dy] = world.elements();
    if !(m12.equals(Real::ZERO) && m21.equals(Real::ZERO)) {
        return None;
    }
    // 画素の座標へ移す行列の逆で戻す (割り算を先にすると単精度の丸めが違う。guest/gdiprandom.golden)
    let back = Matrix::of([m11 * dots, Real::ZERO, Real::ZERO, m22 * dots, dx * dots, dy * dots]).inverted()?;
    let [x, y, width, height] = device;
    let at = back.point(Point { x, y });
    // 大きさは両端を戻した差 (大きさを戻すと単精度の丸めが違う)
    let end = back.point(Point { x: x + width, y: y + height });
    let size = Point { x: end.x - at.x, y: end.y - at.y };
    let side = |at: Real, length: Real| if length.below(Real::ZERO) { (at + length, -length) } else { (at, length) };
    let ((left, across), (top, down)) = (side(at.x, size.x), side(at.y, size.y));
    Some([left, top, across, down])
}

/// 端の座標を画素の番号にする。
fn edge(at: Real) -> i32 {
    let below = at.floored();
    let up = if Real::from_int(below).below(at) { below.saturating_add(1) } else { below };
    larger(-EDGE, smaller(EDGE, up))
}

/// 小さい方。
const fn smaller(a: i32, b: i32) -> i32 {
    if a < b { a } else { b }
}

/// 大きい方。
const fn larger(a: i32, b: i32) -> i32 {
    if a > b { a } else { b }
}

/// 組み合わせ方 (`CombineMode`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    /// 新しい方にする。
    Replace,
    /// 両方にある画素。
    Intersect,
    /// どちらかにある画素。
    Union,
    /// 片方だけにある画素。
    Xor,
    /// 古い方にあって新しい方に無い画素。
    Exclude,
    /// 新しい方にあって古い方に無い画素。
    Complement,
}

impl Combine {
    /// ゲストの番号 `raw` の組み合わせ方。
    ///
    /// # 契約
    /// - 拒む: 6 以上は `None` @test(sake::guests gdipclip::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[must_use]
    pub const fn of(raw: u32) -> Option<Combine> {
        match raw {
            0 => Some(Combine::Replace),
            1 => Some(Combine::Intersect),
            2 => Some(Combine::Union),
            3 => Some(Combine::Xor),
            4 => Some(Combine::Exclude),
            5 => Some(Combine::Complement),
            _ => None,
        }
    }
}

/// 画素の集まり。長方形は空でなく互いに重ならない。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Area {
    /// 長方形。
    #[save(1)]
    blocks: Vec<Block>,
}

/// 大きさ `size` の描く面の画素の全体。
///
/// # 契約
/// - 後: 画素が入るのは面の中にあるとき。幅と高さは 31 ビットで止める @proptest(sake_gdiplus_rules::clip::tests::a_surface_holds_the_pixels_inside_it)
///
/// 篩型で絞らない: 大きさはどれでも
#[must_use]
pub fn surface(size: Size<u32>) -> Area {
    let edge = |length: u32| match i32::try_from(length) {
        Ok(length) => length,
        Err(std::num::TryFromIntError { .. }) => i32::MAX,
    };
    Area::of(Block { left: 0, top: 0, right: edge(size.width), bottom: edge(size.height) })
}

/// DC の切り抜きの長方形 (左, 上, 右, 下) の並びを合わせた領域。
///
/// # 契約
/// - 後: 画素が入るのは、どれかの長方形に入るとき。端は 32 ビットで止める @proptest(sake_gdiplus_rules::clip::tests::a_surface_holds_the_pixels_inside_it)
///
/// 篩型で絞らない: 長方形はどれでも
#[must_use]
pub fn covering(rects: &[[i64; 4]]) -> Area {
    let edge = |at: i64| match i32::try_from(at.clamp(i64::from(i32::MIN), i64::from(i32::MAX))) {
        Ok(at) => at,
        Err(std::num::TryFromIntError { .. }) => i32::MAX,
    };
    rects.iter().fold(Area { blocks: Vec::new() }, |held, &[left, top, right, bottom]| {
        held.combined(&Area::of(Block { left: edge(left), top: edge(top), right: edge(right), bottom: edge(bottom) }), Combine::Union)
    })
}

impl Area {
    /// 限りの無い領域。
    #[must_use]
    pub fn everything() -> Area {
        Area::of(Block::EVERYTHING)
    }

    /// 長方形一つの領域。
    #[must_use]
    pub fn of(block: Block) -> Area {
        Area { blocks: if block.is_empty() { Vec::new() } else { vec![block] } }
    }

    /// 長方形の並び。
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// 画素が一つも無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// 限りの無い領域か。
    #[must_use]
    pub fn is_everything(&self) -> bool {
        self.blocks == [Block::EVERYTHING]
    }

    /// 画素の長方形 `block` が、一つの長方形に丸ごと入るか、どれとも重ならないか。どちらでもなければ
    /// 切り抜きの端が `block` を横切る。
    ///
    /// # 契約
    /// - 後: 上の条件の真偽 @proptest(sake_gdiplus_rules::clip::tests::a_block_is_whole_or_missed_only_when_uncut)
    ///
    /// 篩型で絞らない: 長方形はどれでも
    #[must_use]
    pub fn leaves_whole(&self, block: Block) -> bool {
        self.blocks.iter().all(|held| held.met(block).is_empty()) || self.blocks.iter().any(|held| held.met(block) == block)
    }

    /// 全ての画素を含む最小の長方形。空なら無い。
    #[must_use]
    pub fn bounds(&self) -> Option<Block> {
        let mut blocks = self.blocks.iter().copied();
        let first = blocks.next()?;
        Some(blocks.fold(first, |all, block| Block {
            left: smaller(all.left, block.left),
            top: smaller(all.top, block.top),
            right: larger(all.right, block.right),
            bottom: larger(all.bottom, block.bottom),
        }))
    }

    /// 両方にある画素。
    ///
    /// # 契約
    /// - 後: 画素ごとの論理積 @test(sake_gdiplus_rules::clip::tests::every_combine_matches_its_truth_table)
    #[must_use]
    pub fn met(&self, other: &Area) -> Area {
        let mut blocks = Vec::new();
        for &mine in &self.blocks {
            for &theirs in &other.blocks {
                let both = mine.met(theirs);
                if !both.is_empty() {
                    blocks.push(both);
                }
            }
        }
        Area { blocks }
    }

    /// `other` に無い画素。
    ///
    /// # 契約
    /// - 後: 画素ごとに、自分にあって `other` に無いもの @test(sake_gdiplus_rules::clip::tests::every_combine_matches_its_truth_table)
    #[must_use]
    pub fn without(&self, other: &Area) -> Area {
        let mut blocks = self.blocks.clone();
        for &cut in &other.blocks {
            let mut left = Vec::new();
            for block in blocks {
                block.outside(cut, &mut left);
            }
            blocks = left;
        }
        Area { blocks }
    }

    /// どちらかにある画素。
    fn joined(&self, other: &Area) -> Area {
        let mut blocks = self.blocks.clone();
        blocks.extend(other.without(self).blocks);
        Area { blocks }
    }

    /// `how` の組み合わせ方で `new` を合わせた領域。
    ///
    /// # 契約
    /// - 後: 画素ごとの真偽値の表の通り @test(sake_gdiplus_rules::clip::tests::every_combine_matches_its_truth_table)
    #[must_use]
    pub fn combined(&self, new: &Area, how: Combine) -> Area {
        match how {
            Combine::Replace => new.clone(),
            Combine::Intersect => self.met(new),
            Combine::Union => self.joined(new),
            Combine::Xor => self.without(new).joined(&new.without(self)),
            Combine::Exclude => self.without(new),
            Combine::Complement => new.without(self),
        }
    }

    /// 全ての画素を (列, 行) だけずらす。限りの無い領域は変わらない。
    ///
    /// # 契約
    /// - 後: ずらした先が限りの無い正方形の外なら切る @test(sake_gdiplus_rules::clip::tests::a_move_keeps_the_count)
    ///
    /// 篩型で絞らない: 量はゲストの値でどの値でも
    #[must_use]
    pub fn moved(&self, across: Real, down: Real) -> Area {
        if self.is_everything() {
            return self.clone();
        }
        let (across, down) = (edge(across), edge(down));
        let blocks = self
            .blocks
            .iter()
            .map(|block| Block {
                left: block.left.saturating_add(across),
                top: block.top.saturating_add(down),
                right: block.right.saturating_add(across),
                bottom: block.bottom.saturating_add(down),
            })
            .map(|block| block.met(Block::EVERYTHING))
            .filter(|block| !block.is_empty())
            .collect();
        Area { blocks }
    }
}
