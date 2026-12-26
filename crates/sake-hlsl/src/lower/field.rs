//! ずらす命令とビットごとの命令の組を、ビットの範囲を読み書きする命令にまとめる。

use sake_num::{Absent, OrAbsent as _};

use crate::lower::algebra::{fixed, wide};
use crate::lower::build::Builder;
use crate::lower::code::{Cell, Op};

/// 0
const ZERO: Cell = Cell::word(0);

/// 下から続く 1 だけなら、その数。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 下から続く 1 だけなら、その数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(u32) -> Option<u32>)]
fn low(value: u32) -> Option<u32> {
    (value != 0 && value & value.wrapping_add(1) == 0).then(|| value.trailing_ones())
}

/// 全部の成分に同じ値が書かれていれば、その値。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 全部の成分に同じ値が書かれていれば、その値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> Option<u32>)]
fn single(cells: &[Cell]) -> Option<u32> {
    let own = cells.first()?.as_word()?;
    cells.iter().all(|cell| cell.as_word() == Some(own)).then_some(own)
}

impl Builder {
    /// 全部の成分が、値と、同じ書かれた値の `op` なら、その2つ。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 全部の成分が、値と、同じ書かれた値の `op` なら、その2つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, &[Cell]) -> Option<(Vec<Cell>, u32)>)]
    fn bound(&self, op: Op, cells: &[Cell]) -> Option<(Vec<Cell>, u32)> {
        let parts = self.parts(op, cells)?;
        let [own, by] = parts.as_slice() else { return None };
        single(by).filter(|_| !fixed(own)).map(|by| (own.clone(), by))
    }

    /// 幅 `width`、位置 `at` を読む。
    ///
    /// # 契約
    /// - 後: 幅 `width`、位置 `at` を読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, u32, u32, &[Cell]) -> Vec<Cell>)]
    fn read_field(&mut self, op: Op, width: u32, at: u32, cells: &[Cell]) -> Vec<Cell> {
        self.direct(op, &[&[Cell::word(width)], &[Cell::word(at)], cells])
    }

    /// `under` の幅 `width`、位置 `at` に `cells` を書く。
    ///
    /// # 契約
    /// - 後: `under` の幅 `width`、位置 `at` に `cells` を書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, u32, u32, &[Cell], &[Cell]) -> Vec<Cell>)]
    fn write_field(&mut self, width: u32, at: u32, cells: &[Cell], under: &[Cell]) -> Vec<Cell> {
        self.direct(Op::BFI, &[&[Cell::word(width)], &[Cell::word(at)], cells, under])
    }

    /// `op` の答えを、ビットの範囲の命令にした答え。できなければ無い。
    ///
    /// # 契約
    /// - 拒む: できなければ `None`
    /// - 後: `op` の答えを、ビットの範囲の命令にした答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    pub(super) fn banded(&mut self, op: Op, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        if op == Op::OR {
            let width = left.len().max(right.len());
            return self.merged(&wide(left, width), &wide(right, width));
        }
        let by = single(right)?;
        match op {
            Op::AND if self.is_modern() => {
                if let Some((own, at)) = self.bound(Op::USHR, left)
                    && let Some(width) = low(by)
                {
                    return Some(self.read_field(Op::UBFE, width, at, &own));
                }
                let (own, at) = self.bound(Op::ISHL, left)?;
                let width = low(by.checked_shr(at)?).filter(|_| by.trailing_zeros() == at)?;
                Some(self.write_field(width, at, &own, &[ZERO]))
            }
            Op::ISHL => {
                let (own, mask) = self.bound(Op::AND, left)?;
                if self.is_modern() {
                    let width = low(mask)?;
                    return Some(self.write_field(width, by, &own, &[ZERO]));
                }
                let moved = self.each(Op::ISHL, &[&own, right]);
                Some(self.each(Op::AND, &[&moved, &[Cell::word(mask.wrapping_shl(by))]]))
            }
            Op::USHR | Op::ISHR => {
                if let Some((own, mask)) = self.bound(Op::AND, left)
                    && mask >> 31 == 0
                    && mask.trailing_zeros() <= by
                {
                    let mask = mask.checked_shr(by)?;
                    if self.is_modern() {
                        let width = low(mask)?;
                        return Some(self.read_field(Op::UBFE, width, by, &own));
                    }
                    let moved = self.each(Op::USHR, &[&own, right]);
                    return Some(self.each(Op::AND, &[&moved, &[Cell::word(mask)]]));
                }
                let (own, up) = self.bound(Op::ISHL, left)?;
                let (rest, width) = (by.checked_sub(up)?, 32_u32.checked_sub(by)?);
                let mask = Cell::word(u32::MAX.checked_shr(by)?);
                if op == Op::ISHR {
                    return self.is_modern().then(|| self.read_field(Op::IBFE, width, rest, &own));
                }
                if rest == 0 {
                    return Some(self.each(Op::AND, &[&own, &[mask]]));
                }
                if self.is_modern() {
                    return Some(self.read_field(Op::UBFE, width, rest, &own));
                }
                let moved = self.each(Op::USHR, &[&own, &[Cell::word(rest)]]);
                Some(self.each(Op::AND, &[&moved, &[mask]]))
            }
            _ => None,
        }
    }

    /// 1 になり得るビット。
    ///
    /// # 契約
    /// - 後: 1 になり得るビット @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &[Cell]) -> u32)]
    fn possible(&self, cells: &[Cell]) -> u32 {
        if let Some((_, mask)) = self.bound(Op::AND, cells) {
            return mask;
        }
        self.bound(Op::ISHL, cells).map(|(_, at)| u32::MAX.wrapping_shl(at)).absent(Absent::NotFound, u32::MAX)
    }

    /// 符号の無い整数 `cell` の、決まっている一番大きい値。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 符号の無い整数 `cell` の、決まっている一番大きい値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> Option<u32>)]
    pub(super) fn most(&self, cell: Cell) -> Option<u32> {
        let (op, parts) = self.origin(cell)?;
        let word = |at: usize| parts.get(at).and_then(|own| own.as_word());
        match op {
            Op::AND | Op::UMIN => word(1),
            Op::USHR => word(1).map(|by| u32::MAX.wrapping_shr(by)).filter(|&most| most != u32::MAX),
            Op::MOVC => match (word(1)?, word(2)?) {
                (0, 1) | (1, 0) => Some(1),
                _ => None,
            },
            _ => None,
        }
    }

    /// ビットの重ならない2つの値の `or`。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: ビットの重ならない2つの値の `or` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn merged(&mut self, left: &[Cell], right: &[Cell]) -> Option<Vec<Cell>> {
        if self.possible(left) & self.possible(right) != 0 {
            return None;
        }
        if !self.is_modern() {
            return Some(self.each(Op::IADD, &[left, right]));
        }
        [(left, right), (right, left)].into_iter().find_map(|(own, under)| {
            let (width, at, own) = if let Some((own, at)) = self.bound(Op::ISHL, own) { (32_u32.checked_sub(at)?, at, own) } else {
                let (own, mask) = self.bound(Op::AND, own)?;
                (low(mask)?, 0, own)
            };
            let field = u32::MAX.checked_shr(32_u32.checked_sub(width)?)?.wrapping_shl(at);
            let under = self.bound(Op::AND, under).filter(|own| own.1 == !field).map(|own| own.0).absent_with(Absent::NotFound, || under.to_vec());
            Some(self.write_field(width, at, &own, &under))
        })
    }
}
