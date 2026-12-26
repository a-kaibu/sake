//! 描く面: 色・アルファ・奥行き・ステンシル・累積 (kikizake の opengl、Windows 実機)。
//!
//! 行は GL の順 (0 が一番下)。色は DIB の画素の値のまま持つので、ウィンドウやビットマップの行をそのまま出し入れできる。

pub mod accum;
pub mod blend;
pub mod cells;
pub mod clear;
pub mod copy;
pub mod draw;
pub mod pen;
pub mod read;
pub mod thick;

mod present;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::format::{Buffers, Depth, Format, Kind, STENCIL_BITS};
use crate::frame::cells::{Cells, Channels};
use crate::names::{Side, StencilOp};
use crate::number::{index, narrow, wide, word};
use crate::query::Look;
use crate::state::{Area, StencilBuffer};

/// 消す・描く・蓄える画素の範囲 (面の中だけ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// 左の列。
    pub left: u32,
    /// 右の列の次。
    pub right: u32,
    /// 下の行。
    pub bottom: u32,
    /// 上の行の次。
    pub top: u32,
}

impl Bounds {
    /// 画素が無いか。
    ///
    /// # 契約
    /// - 後: 幅か高さが 0 なら真 @test(bounds_stay_inside_the_frame)
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.left >= self.right || self.bottom >= self.top
    }

    /// 点を含むか。
    ///
    /// # 契約
    /// - 後: 四つの辺の内側なら真 @test(bounds_stay_inside_the_frame)
    ///
    /// 篩型で絞らない: どの点でも
    #[must_use]
    pub const fn contains(self, x: u32, y: u32) -> bool {
        self.left <= x && x < self.right && self.bottom <= y && y < self.top
    }

    /// 範囲 `area` との重なり。
    ///
    /// # 契約
    /// - 後: 両方の中の画素だけ @test(bounds_stay_inside_the_frame)
    ///
    /// 篩型で絞らない: どの範囲でも
    #[must_use]
    pub fn within(self, area: Area) -> Bounds {
        let end = |start: i32, size: u32| if start < 0 { size.saturating_sub(start.unsigned_abs()) } else { size.saturating_add(start.unsigned_abs()) };
        let start = |start: i32| start.max(0).cast_unsigned();
        Bounds {
            left: self.left.max(start(area.x)),
            right: self.right.min(end(area.x, area.width)),
            bottom: self.bottom.max(start(area.y)),
            top: self.top.min(end(area.y, area.height)),
        }
    }
}

/// 色の面のどれか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plane {
    /// 見えている面。
    Front,
    /// 裏の面。
    Back,
}

/// 窓の面の大きさ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dims {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
}

/// 面の全ての値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Frame {
    /// 形式。
    #[save(1)]
    format: Format,
    /// 画素の値の置き方。
    #[save(2)]
    cells: Cells,
    /// 幅。
    #[save(3)]
    width: u32,
    /// 高さ。
    #[save(4)]
    height: u32,
    /// 見えている面の画素。
    #[save(5)]
    front: Vec<u32>,
    /// 裏の面の画素 (一枚の形式なら空)。
    #[save(6)]
    back: Vec<u32>,
    /// アルファ (無い形式なら空)。
    #[save(7)]
    alpha: Vec<u8>,
    /// 奥行き。32 ビットの面では 2 の 32 乗 (窓の奥行き 1.0) も持つ。
    #[save(8)]
    depth: Vec<u64>,
    /// ステンシル。
    #[save(9)]
    stencil: Vec<u8>,
    /// 累積 (無い形式なら空)。
    #[save(10)]
    accum: Vec<[i16; 4]>,
}

impl Frame {
    /// 全ての値が 0 の面。
    ///
    /// # 契約
    /// - 後: 形式にある面だけがあり、全ての値は 0 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: 大きさは描く先のもの
    #[must_use]
    pub fn new(format: Format, Dims { width, height }: Dims) -> Frame {
        let size = index(width).saturating_mul(index(height));
        let only = |on: bool| if on { size } else { 0 };
        let (accum, _) = format.accum();
        Frame {
            format,
            cells: Cells::new(format, false, &[]),
            width,
            height,
            front: vec![0; size],
            back: vec![0; only(format.buffers == Buffers::Double)],
            alpha: vec![0; only(format.alpha_bits() > 0)],
            depth: vec![0; size],
            stencil: vec![0; size],
            accum: vec![[0; 4]; only(accum > 0)],
        }
    }

    /// 描く先の画素の置き方を `cells` にする。
    ///
    /// # 契約
    /// - 後: この後に読み書きする画素の値が `cells` の置き方になる。持っている値は変えない @test(rows_go_in_and_out)
    /// - 変える: self
    pub fn dress(&mut self, cells: Cells) {
        self.cells = cells;
    }

    /// 大きさを変える。
    ///
    /// # 契約
    /// - 後: 左上の揃う所の値は残り、増えた所は 0 @test(resizing_keeps_the_top_left)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさは描く先のもの
    #[flux_rs::spec(fn(&mut Self, Dims))]
    pub fn resize(&mut self, Dims { width, height }: Dims) {
        let (from, to) = (self.size(), (width, height));
        moved(&mut self.front, from, to);
        moved(&mut self.back, from, to);
        moved(&mut self.alpha, from, to);
        moved(&mut self.depth, from, to);
        moved(&mut self.stencil, from, to);
        moved(&mut self.accum, from, to);
        (self.width, self.height) = to;
    }

    /// 色の成分の置き方。
    ///
    /// # 契約
    /// - 後: 描く先の画素のもの @test(rows_go_in_and_out)
    #[must_use]
    pub const fn channels(&self) -> Channels {
        self.cells.channels()
    }

    /// 色の面 `plane` の画素 `at` の、色の番号。
    ///
    /// # 契約
    /// - 後: 画素の値の番号。面の外は 0 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    fn index_at(&self, plane: Plane, at: usize) -> u32 {
        self.pixels(plane).get(at).map(|raw| self.cells.decode(*raw)).absent(Absent::PastEnd, 0)
    }

    /// 色の面 `plane` の画素 `at` の、色の番号のビット `mask` だけを `value` にする。
    ///
    /// # 契約
    /// - 後: `mask` のビットだけを替えた番号の画素の値になる @test(rows_go_in_and_out)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    #[flux_rs::spec(fn(&mut Self, Plane, usize, u32, u32))]
    fn write_index_at(&mut self, plane: Plane, at: usize, value: u32, mask: u32) {
        let raw = self.cells.encode(self.index_at(plane, at) & !mask | value & mask);
        if let Some(held) = self.pixels_mut(plane).get_mut(at) {
            *held = raw;
        }
    }

    /// 色の面 `plane` の画素 `at` を、端数のある番号をディザで消した番号 `value` にする (glClear)。
    ///
    /// # 契約
    /// - 後: [`Cells::uneven`] の画素の値になる @test(uneven_indexes_are_dithered)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    #[flux_rs::spec(fn(&mut Self, Plane, usize, u32))]
    fn write_uneven_at(&mut self, plane: Plane, at: usize, value: u32) {
        let raw = self.cells.uneven(value);
        if let Some(held) = self.pixels_mut(plane).get_mut(at) {
            *held = raw;
        }
    }

    /// 形式。
    ///
    /// # 契約
    /// - 後: 作ったときの形式 @test(rows_go_in_and_out)
    #[must_use]
    pub const fn format(&self) -> Format {
        self.format
    }

    /// 幅と高さ。
    ///
    /// # 契約
    /// - 後: 作ったときの幅と高さ @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: 大きさは描く先のもの
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// 状態の答えに出る、この面の様子。
    ///
    /// # 契約
    /// - 後: 高さと、描く先の画素の赤・緑・青のビット数 @test(rows_go_in_and_out)
    #[must_use]
    pub const fn look(&self) -> Look {
        Look { height: self.height, bits: self.channels().bits() }
    }

    /// 下から `y` 番目の行の、面の上からの番号。
    ///
    /// # 契約
    /// - 後: 一番上の行が 0。面より上の行も 0 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: 行は面の中のもの
    #[must_use]
    pub(crate) const fn down(&self, y: u32) -> u32 {
        self.height.saturating_sub(y).saturating_sub(1)
    }

    /// 全ての画素の範囲。
    ///
    /// # 契約
    /// - 後: 0 から幅と高さまで @test(bounds_stay_inside_the_frame)
    #[must_use]
    pub const fn bounds(&self) -> Bounds {
        Bounds { left: 0, right: self.width, bottom: 0, top: self.height }
    }

    /// 画素 (x, y) の番号。
    ///
    /// # 契約
    /// - 拒む: 面の外は `None`
    /// - 後: 下の行から数えた番号 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: どの点でも (外は拒む)
    const fn spot(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some(index(y).saturating_mul(index(self.width)).saturating_add(index(x)))
    }

    /// 行 `y` の列 `left` から `right` の前までの画素の番号。
    ///
    /// # 契約
    /// - 拒む: 面の外にかかれば空
    /// - 後: 続いた番号 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: どの行と列でも (外は空)
    fn row(&self, y: u32, left: u32, right: u32) -> core::ops::Range<usize> {
        let first = self.spot(left, y).filter(|_| left < right && right <= self.width);
        first.map(|first| first..first.saturating_add(index(right.saturating_sub(left)))).absent(Absent::NotFound, 0..0)
    }

    /// 色の面 `plane` の画素。
    ///
    /// # 契約
    /// - 後: 下の行から並べた画素の値。一枚の形式の裏の面は空 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: 画素の数は面の大きさ
    #[must_use]
    pub fn pixels(&self, plane: Plane) -> &[u32] {
        match plane {
            Plane::Front => &self.front,
            Plane::Back => &self.back,
        }
    }

    /// 色の面 `plane` の画素を書き換える切れ端。
    ///
    /// # 契約
    /// - 後: [`Frame::pixels`] と同じ画素 @test(rows_go_in_and_out)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 画素の数は面の大きさ
    #[flux_rs::spec(fn(&mut Self, Plane) -> &mut [u32])]
    pub fn pixels_mut(&mut self, plane: Plane) -> &mut [u32] {
        match plane {
            Plane::Front => &mut self.front,
            Plane::Back => &mut self.back,
        }
    }

    /// 色の面 `plane` の、行 `y` の全ての画素。
    ///
    /// # 契約
    /// - 拒む: 面の無い行は空
    /// - 後: 左からの画素の値 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: どの行でも (外は空)
    #[must_use]
    pub fn line(&self, plane: Plane, y: u32) -> &[u32] {
        self.pixels(plane).get(self.row(y, 0, self.width)).absent(Absent::PastEnd, &[])
    }

    /// 色の面 `plane` の、行 `y` の全ての画素を書き換える切れ端。
    ///
    /// # 契約
    /// - 拒む: 面の無い行は空
    /// - 後: [`Frame::line`] と同じ画素 @test(rows_go_in_and_out)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの行でも (外は空)
    #[flux_rs::spec(fn(&mut Self, Plane, u32) -> &mut [u32])]
    pub fn line_mut(&mut self, plane: Plane, y: u32) -> &mut [u32] {
        let row = self.row(y, 0, self.width);
        self.pixels_mut(plane).get_mut(row).absent(Absent::PastEnd, &mut [])
    }

    /// 画素 `at` のアルファ。
    ///
    /// # 契約
    /// - 拒む: アルファの無い形式は `None`
    /// - 後: 覚えている値 @test(rows_go_in_and_out)
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    fn alpha_at(&self, at: usize) -> Option<u8> {
        self.alpha.get(at).copied()
    }

    /// 画素 `at` の奥行き。
    ///
    /// # 契約
    /// - 後: 覚えている固定小数点 @test(depths_become_fixed_points)
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    pub(crate) fn depth_at(&self, at: usize) -> u64 {
        self.depth.get(at).copied().absent(Absent::PastEnd, 0)
    }

    /// 画素 `at` のステンシルの値。
    ///
    /// # 契約
    /// - 後: 覚えている値 @test(stencil_operations_stay_in_the_written_bits)
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    fn stencil_at(&self, at: usize) -> u8 {
        self.stencil.get(at).copied().absent(Absent::PastEnd, 0)
    }

    /// 画素 `at` のステンシルの値の、書いてよいビット `mask` だけを `value` にする。
    ///
    /// # 契約
    /// - 後: `mask` のビットだけが変わる @test(stencil_operations_stay_in_the_written_bits)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    #[flux_rs::spec(fn(&mut Self, usize, u8, u8))]
    fn write_stencil(&mut self, at: usize, value: u8, mask: u8) {
        if let Some(held) = self.stencil.get_mut(at) {
            *held = *held & !mask | value & mask;
        }
    }

    /// 画素 `at` のステンシルの値に演算 `operation` を行う。
    ///
    /// # 契約
    /// - 後: 書いてよいビットだけが演算の値になる。増やす演算と減らす演算は端で止まる @test(stencil_operations_stay_in_the_written_bits)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号は [`Frame::spot`] の返したもの
    #[flux_rs::spec(fn(&mut Self, usize, StencilOp, StencilBuffer))]
    fn step_stencil(&mut self, at: usize, operation: StencilOp, state: StencilBuffer) {
        let held = self.stencil_at(at);
        let value = match operation {
            StencilOp::Keep => held,
            StencilOp::Zero => 0,
            StencilOp::Replace => state.reference,
            StencilOp::Incr => held.saturating_add(1),
            StencilOp::Decr => held.saturating_sub(1),
            StencilOp::Invert => !held,
        };
        self.write_stencil(at, value, state.write);
    }
}

/// 大きさ `from` (幅と高さ) の面の値 `values` を、大きさ `to` に置き直す。面が無ければ (空なら) 何もしない。
///
/// # 契約
/// - 後: 左上の揃う所の値は残り、増えた所は初めの値 @test(resizing_keeps_the_top_left)
/// - 変える: values
///
/// 篩型で絞らない: 大きさは描く先のもの
#[flux_rs::spec(fn<T>(&mut Vec<T>, (u32, u32), (u32, u32)))]
fn moved<T: Copy + Default>(values: &mut Vec<T>, (width, height): (u32, u32), (wide, high): (u32, u32)) {
    if values.is_empty() {
        return;
    }
    let mut made = Vec::new();
    for y in 0..high {
        // 上の行から数えて同じ行。
        let held = (y.saturating_add(height)).checked_sub(high).map(|y| {
            let first = index(y).saturating_mul(index(width));
            values.get(first..first.saturating_add(index(width))).absent(Absent::PastEnd, &[])
        }).absent(Absent::PastEnd, &[][..]);
        for x in 0..index(wide) {
            made.push(held.get(x).copied().absent_default(Absent::PastEnd));
        }
    }
    *values = made;
}

/// glDrawBuffer の選ぶ色の面。
///
/// # 契約
/// - 後: 書く面 (前と裏が両方のこともある) @test(sides_choose_their_planes)
///
/// 篩型で絞らない: 面は多くて二つ
#[must_use]
pub const fn planes(format: Format, side: Side) -> &'static [Plane] {
    let double = matches!(format.buffers, Buffers::Double);
    match side {
        Side::Back | Side::BackLeft => &[Plane::Back],
        Side::Left | Side::FrontAndBack if double => &[Plane::Front, Plane::Back],
        Side::Front | Side::FrontLeft | Side::Left | Side::FrontAndBack => &[Plane::Front],
        Side::None | Side::FrontRight | Side::BackRight | Side::Right | Side::Aux0 | Side::Aux1 | Side::Aux2 | Side::Aux3 => &[],
    }
}

/// glReadBuffer の選ぶ色の面。
///
/// # 契約
/// - 後: 二枚の形式の裏を選んでいれば裏、他は前 @test(sides_choose_their_planes)
#[must_use]
pub const fn read_plane(side: Side) -> Plane {
    match side {
        Side::Back | Side::BackLeft => Plane::Back,
        Side::None | Side::Front | Side::FrontLeft | Side::Left | Side::FrontAndBack | Side::FrontRight | Side::BackRight | Side::Right | Side::Aux0 | Side::Aux1 | Side::Aux2 | Side::Aux3 => Plane::Front,
    }
}

/// 窓の奥行き `value` (0 から 1) の固定小数点。
///
/// # 契約
/// - 後: 32 ビットの面では 2^32 倍を切り捨てた値 (1.0 は 2^32)、16 ビットの面では 32767 倍を切り捨てて 2 倍した値 @test(depths_become_fixed_points)
///
/// 篩型で絞らない: どの値でも (0 から 1 に止める)
#[must_use]
pub(crate) fn fixed_depth(value: f32, depth: Depth) -> u64 {
    match depth {
        Depth::Bits32 => wide(f64::from(value).clamp(0.0, 1.0) * 4_294_967_296.0),
        Depth::Bits16 => u64::from(cleared_depth(f64::from(value), depth)),
    }
}

/// 塗りながら足した奥行き `value` の、面の値。
///
/// # 契約
/// - 後: 32 ビットの面では 2 倍した下位 32 ビット、16 ビットの面では上から 2 ビット目からの 15 ビットの 2 倍 @test(depths_become_fixed_points)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub(crate) fn stored_depth(value: u32, depth: Depth) -> u64 {
    u64::from(match depth {
        Depth::Bits32 => value << 1,
        Depth::Bits16 => (value >> 15) & 0xfffe,
    })
}

/// 消す奥行き `value` (0 から 1) の固定小数点。
///
/// # 契約
/// - 後: 1 ビット少ない最も大きい値の倍を切り捨てて 2 倍した値。1.0 は 0xfffffffe (16 ビットの面では 0xfffe) @test(depths_become_fixed_points)
///
/// 篩型で絞らない: どの値でも (0 から 1 に止める)
#[must_use]
pub(crate) fn cleared_depth(value: f64, depth: Depth) -> u32 {
    let most = match depth {
        Depth::Bits32 => 2_147_483_647.0,
        Depth::Bits16 => 32767.0,
    };
    word(wide(value.clamp(0.0, 1.0) * most) << 1)
}

/// 覚えている奥行き `value` の、0 から 1 の値。
///
/// # 契約
/// - 後: 32 ビットの面では 2^32 で割った値、16 ビットの面では 0xfffe で割った値 @test(depths_become_fixed_points)
///
/// 篩型で絞らない: 覚えている値だけを渡す
#[must_use]
pub(crate) fn depth_value(value: u64, depth: Depth) -> f32 {
    let [high, low] = [value >> 32, value & u64::from(u32::MAX)].map(|half| f64::from(word(half)));
    match depth {
        Depth::Bits32 => narrow(high + low / 4_294_967_296.0),
        Depth::Bits16 => narrow(low) / 65534.0,
    }
}

const _: () = assert!(STENCIL_BITS == 8, "ステンシルの一画素は一バイト");

/// 色の番号の面か。
///
/// # 契約
/// - 後: 番号の形式なら真 @test(sides_choose_their_planes)
#[must_use]
pub const fn indexed(format: Format) -> bool {
    matches!(format.kind, Kind::Index)
}

#[cfg(kani)]
mod proofs;

/// 試験の窓の面と状態。
#[cfg(test)]
pub(crate) fn scene(format: Format, size: Dims) -> (Frame, crate::state::Groups) {
    (Frame::new(format, size), crate::state::Groups::new(format, size))
}

#[cfg(test)]
mod tests {
    use crate::frame::Dims;
    use super::cells::Cells;
    use super::{Bounds, Frame, Plane, cleared_depth, depth_value, fixed_depth, indexed, planes, read_plane};
    use crate::format::{Depth, Format, Kind, Number};
    use crate::names::{Side, StencilOp};
    use crate::query::Look;
    use crate::state::{Area, Groups};

    fn format(number: u32) -> Format {
        Number::new(number).unwrap().format()
    }

    proptest::proptest! {
        #[test]
        fn only_a_double_buffered_back_side_reads_the_back(word in 0x400..0x40du32, number in 1..25u32) {
            if let Some(side) = Side::new(word) {
                let expected = if matches!(word, 0x402 | 0x405) { Plane::Back } else { Plane::Front };
                proptest::prop_assert_eq!(read_plane(side), expected);
            }
            if let Some(number) = Number::new(number) {
                let format = number.format();
                proptest::prop_assert_eq!(indexed(format), format.kind == Kind::Index);
            }
        }
    }

    #[test]
    fn bounds_stay_inside_the_frame() {
        let bounds = Frame::new(format(1), Dims { width: 16, height: 8 }).bounds();
        assert_eq!(bounds.within(Area { x: -3, y: 2, width: 10, height: 100 }), Bounds { left: 0, right: 7, bottom: 2, top: 8 });
        assert!(bounds.within(Area { x: -30, y: 2, width: 10, height: 1 }).is_empty());
        assert!(bounds.contains(15, 7) && !bounds.contains(16, 7) && !bounds.contains(15, 8));
    }

    #[test]
    fn rows_go_in_and_out() {
        let mut frame = Frame::new(format(7), Dims { width: 3, height: 2 });
        frame.line_mut(Plane::Back, 1).copy_from_slice(&[1, 2, 3]);
        assert_eq!((frame.pixels(Plane::Back), frame.line(Plane::Back, 1), frame.line(Plane::Back, 2)), (&[0, 0, 0, 1, 2, 3][..], &[1, 2, 3][..], &[][..]));
        assert_eq!((frame.spot(2, 1), frame.spot(3, 0), frame.row(1, 1, 3), frame.row(1, 1, 4)), (Some(5), None, 4..6, 0..0));
        assert_eq!((frame.format(), frame.size(), frame.alpha_at(0)), (format(7), (3, 2), Some(0)));
        assert_eq!((frame.look(), [0, 1, 2].map(|y| frame.down(y))), (Look { height: 2, bits: [8; 3] }, [1, 0, 0]));
        let single = Frame::new(format(1), Dims { width: 3, height: 2 });
        assert_eq!((single.pixels(Plane::Back).len(), single.alpha_at(0)), (0, None));
        let mut colored = Frame::new(format(9), Dims { width: 1, height: 1 });
        colored.dress(Cells::new(format(9), false, &[[0; 3], [1, 2, 3], [4, 5, 6], [7, 8, 9]]));
        colored.write_index_at(Plane::Front, 0, 1, 1);
        colored.write_index_at(Plane::Front, 0, 0xff, 2);
        assert_eq!((colored.pixels(Plane::Front), colored.index_at(Plane::Front, 0), colored.channels().bits()), (&[0x0007_0809][..], 3, [8; 3]));
    }

    #[test]
    fn resizing_keeps_the_top_left() {
        let mut frame = Frame::new(format(1), Dims { width: 2, height: 2 });
        for (at, value) in (0..4).zip(1..) {
            frame.write_stencil(at, value, 0xff);
        }
        frame.resize(Dims { width: 3, height: 3 });
        assert_eq!((frame.size(), frame.stencil.clone()), ((3, 3), vec![0, 0, 0, 1, 2, 0, 3, 4, 0]));
        frame.resize(Dims { width: 1, height: 1 });
        assert_eq!((frame.stencil, frame.depth.len(), frame.back.len()), (vec![3], 1, 0));
    }

    #[test]
    fn stencil_operations_stay_in_the_written_bits() {
        let mut frame = Frame::new(format(1), Dims { width: 1, height: 1 });
        let mut state = Groups::new(format(1), Dims { width: 1, height: 1 }).stencil;
        state.reference = 0x5a;
        frame.write_stencil(0, 0xff, 0xff);
        let mut seen = Vec::new();
        for operation in [StencilOp::Incr, StencilOp::Keep, StencilOp::Replace, StencilOp::Invert, StencilOp::Zero, StencilOp::Decr] {
            frame.step_stencil(0, operation, state);
            seen.push(frame.stencil_at(0));
        }
        assert_eq!(seen, [0xff, 0xff, 0x5a, 0xa5, 0, 0]);
        state.write = 0x0f;
        frame.step_stencil(0, StencilOp::Invert, state);
        assert_eq!(frame.stencil_at(0), 0x0f);
    }

    #[test]
    fn depths_become_fixed_points() {
        assert_eq!([fixed_depth(1.0, Depth::Bits32), fixed_depth(0.85, Depth::Bits32), fixed_depth(0.5, Depth::Bits16)], [1 << 32, 0xd999_9a00, 0x7ffe]);
        assert_eq!([cleared_depth(1.0, Depth::Bits32), cleared_depth(1.0, Depth::Bits16), cleared_depth(0.999, Depth::Bits32)], [0xffff_fffe, 0xfffe, 0xffbe_76c6]);
        assert_eq!([depth_value(1 << 32, Depth::Bits32), depth_value(0x7fff_ffff, Depth::Bits32), depth_value(0xfffe, Depth::Bits16)], [1.0, 0.5, 1.0]);
        assert_eq!(Frame::new(format(1), Dims { width: 1, height: 1 }).depth_at(0), 0);
    }

    #[test]
    fn sides_choose_their_planes() {
        assert_eq!(planes(format(3), Side::FrontAndBack), [Plane::Front, Plane::Back]);
        assert_eq!(planes(format(1), Side::FrontAndBack), [Plane::Front]);
        assert_eq!(planes(format(3), Side::Back), [Plane::Back]);
        assert!(planes(format(3), Side::None).is_empty());
        assert_eq!([Side::Back, Side::Left].map(read_plane), [Plane::Back, Plane::Front]);
        assert!(indexed(format(9)) && !indexed(format(1)));
    }
}
