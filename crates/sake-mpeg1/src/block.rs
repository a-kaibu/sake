//! 8x8 のブロック: 係数の読み取り・逆量子化・逆離散コサイン変換。
//!
//! Windows の復号器は、行と列に分けた変換ではなく、係数ごとに基底の絵を足す。基底の絵は上下と左右に対称か反対称
//! なので、左上の 4x4 だけを (対称か反対称かの) 四組に分けて足し、最後に折り返す。丸めは基底・積・右の 5 ビットの
//! 三か所で、式はその画素を決める (docs/measured/mpeg1.md)。

mod basis;
use self::basis::{Basis, Fold};
pub(super) use self::basis::{Bases};
mod matrices;
pub use self::matrices::{ZIGZAG};
pub(super) use self::matrices::{Matrices};
use crate::Broken;
use crate::bits::Bits;
use crate::codes::{ESCAPE, Table, Tables};

/// 逆変換の途中の 8x8 のブロック: 折り返す前の四組の和 (画素の 32 倍)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    even: Basis,
    across: Basis,
    down: Basis,
    both: Basis,
}

/// 係数の後ろ側の読み方の違い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 内だけ: 直流は別に読んである。
    Intra,
    /// 予測との差: 最初の係数の `1` は「走り 0・大きさ 1」。
    Difference,
}

/// 逆量子化: 2 倍の大きさ `doubled` に段と行列の値を掛け、16 で割って奇数にする。
///
/// 積は i16 に巻き戻る。割り算は 0 へ丸め、偶数は 0 へ 1 近づける (0 は -1 になる)。
///
/// # 契約
/// - 後: Windows の復号器の係数の大きさ @test(levels_become_odd_towards_zero) @kani(levels_are_odd)
fn level(doubled: i16, scale: i16, weight: u8) -> i16 {
    let product = doubled.wrapping_mul(scale).wrapping_mul(i16::from(weight));
    let size = product / 16;
    if size % 2 != 0 {
        size
    } else if product < 0 {
        size.wrapping_add(1)
    } else {
        size.wrapping_sub(1)
    }
}

impl Block {
    /// 偶の組だけが `start` の、係数の無いブロック。
    ///
    /// # 契約
    /// - 後: 全ての画素が `start` / 32 のブロック @test(a_flat_block_is_flat)
    const fn flat(start: i16) -> Block {
        Block { even: [start; 16], across: [0; 16], down: [0; 16], both: [0; 16] }
    }

    /// 内だけのブロックを読む。`predicted` は直流の予測で、読んだ直流に置き換わる。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外なら [`Broken::Code`]、途中で終われば [`Broken::Cut`]
    /// - 後: 全ての係数を足したブロック @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる bits、predicted — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Bits, &Tables, &Matrices, i16, &Table, &mut i16) -> Result<Block, Broken>)]
    pub(crate) fn intra(
        bits: &mut Bits<'_>,
        tables: &Tables,
        matrices: &Matrices,
        scale: i16,
        sizes: &Table,
        predicted: &mut i16,
    ) -> Result<Block, Broken> {
        let size = u32::try_from(sizes.read(bits)?).map_err(|_| Broken::Code)?;
        *predicted = predicted.wrapping_add(read_difference(bits, size)?);
        // 画素の 32 倍に、右の 5 ビットを落とすときの丸めの 1/2 を足す。
        let mut block = Block::flat(predicted.wrapping_mul(32).wrapping_add(16));
        block.coefficients(bits, tables, &matrices.intra, scale, Kind::Intra)?;
        Ok(block)
    }

    /// 予測との差のブロックを読む。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外なら [`Broken::Code`]、途中で終われば [`Broken::Cut`]
    /// - 後: 全ての係数を足したブロック @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる bits — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Bits, &Tables, &Matrices, i16) -> Result<Block, Broken>)]
    pub(crate) fn difference(bits: &mut Bits<'_>, tables: &Tables, matrices: &Matrices, scale: i16) -> Result<Block, Broken> {
        let mut block = Block::flat(16);
        block.coefficients(bits, tables, &matrices.difference, scale, Kind::Difference)?;
        Ok(block)
    }

    /// ブロックの終わりまで係数を読んで足す。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外か、係数が 64 個を超えれば [`Broken::Code`]、途中で終われば [`Broken::Cut`]
    /// - 後: 読んだ係数を全て足す @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる self、bits — 読めた係数だけを足す
    #[flux_rs::spec(fn(&mut Self, &mut Bits, &Tables, &[u8; _], i16, Kind) -> Result<(), Broken>)]
    fn coefficients(&mut self, bits: &mut Bits<'_>, tables: &Tables, matrix: &[u8; 64], scale: i16, kind: Kind) -> Result<(), Broken> {
        let mut places = tables.bases.0.iter().zip(matrix);
        let mut first = kind == Kind::Difference;
        if kind == Kind::Intra {
            // 直流の場所。
            places.next().ok_or(Broken::Code)?;
        }
        loop {
            let code = tables.coefficient.read(bits)?;
            // 二つ目からの `1` は、`10` がブロックの終わりで `11` が「走り 0・大きさ 1」。
            if code == 1 && !first && !bits.flag()? {
                return Ok(());
            }
            first = false;
            let (run, size) = if code == ESCAPE {
                (bits.take(6)?, read_long(bits)?)
            } else {
                let size = code % 256;
                (u32::try_from(code / 256).map_err(|_| Broken::Code)?, if bits.flag()? { size.wrapping_neg() } else { size })
            };
            let run = usize::try_from(run).map_err(|_| Broken::Code)?;
            let ((fold, basis), weight) = places.nth(run).ok_or(Broken::Code)?;
            let doubled = size.wrapping_mul(2);
            let doubled = match kind {
                Kind::Intra => doubled,
                Kind::Difference if doubled < 0 => doubled.wrapping_sub(1),
                Kind::Difference => doubled.wrapping_add(1),
            };
            self.add(*fold, basis, level(doubled, scale, *weight));
        }
    }

    /// 大きさ `level` の係数一つの絵を足す。
    ///
    /// # 契約
    /// - 後: 組 `fold` の和に、基底と大きさの積 (画素の 32 倍、切り捨て) を飽和して足す @test(a_stream_decodes_to_the_measured_pictures)
    #[flux_rs::spec(fn(&mut Self, Fold, &Basis, i16))]
    fn add(&mut self, fold: Fold, basis: &Basis, level: i16) {
        let sums = match fold {
            Fold::Even => &mut self.even,
            Fold::OddAcross => &mut self.across,
            Fold::OddDown => &mut self.down,
            Fold::OddBoth => &mut self.both,
        };
        let level = level.wrapping_mul(16);
        for (sum, basis) in sums.iter_mut().zip(basis) {
            *sum = sum.saturating_add(high_product(level, *basis));
        }
    }

    /// 折り返した 8x8 の画素 (内だけなら画素、ほかは予測との差) を、上の行から。
    ///
    /// # 契約
    /// - 後: 四組の和を対称・反対称に折り返して 32 で割った (切り捨て) 値 @test(a_stream_decodes_to_the_measured_pictures)
    pub(crate) fn pixels(&self) -> [[i16; 8]; 8] {
        let mut pixels = [[0; 8]; 8];
        let (tops, bottoms) = pixels.split_at_mut(4);
        let sums = self.even.as_chunks::<4>().0.iter().zip(self.across.as_chunks::<4>().0).zip(self.down.as_chunks::<4>().0.iter().zip(self.both.as_chunks::<4>().0));
        for ((top, bottom), ((even, across), (down, both))) in tops.iter_mut().zip(bottoms.iter_mut().rev()).zip(sums) {
            let (top_left, top_right) = top.split_at_mut(4);
            let (bottom_left, bottom_right) = bottom.split_at_mut(4);
            let lefts = top_left.iter_mut().zip(bottom_left);
            let rights = top_right.iter_mut().rev().zip(bottom_right.iter_mut().rev());
            for (((tl, bl), (tr, br)), ((even, across), (down, both))) in lefts.zip(rights).zip(even.iter().zip(across).zip(down.iter().zip(both))) {
                let (left_even, right_even) = (even.wrapping_add(*across), even.wrapping_sub(*across));
                let (left_odd, right_odd) = (down.wrapping_add(*both), down.wrapping_sub(*both));
                *tl = left_even.wrapping_add(left_odd) >> 5;
                *tr = right_even.wrapping_add(right_odd) >> 5;
                *bl = left_even.wrapping_sub(left_odd) >> 5;
                *br = right_even.wrapping_sub(right_odd) >> 5;
            }
        }
        pixels
    }
}

/// 積の上の 16 ビット。
///
/// # 契約
/// - 後: a*b を 65536 で割った床 @kani(high_products_are_floors)
fn high_product(a: i16, b: i16) -> i16 {
    let [_, _, low, high] = i32::from(a).wrapping_mul(i32::from(b)).to_le_bytes();
    i16::from_le_bytes([low, high])
}

/// `size` ビットの差 (上のビットが 0 なら負、2.4.3.7 節)。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、8 ビットを超えれば [`Broken::Code`]
/// - 後: 直流の差 @test(differences_cover_their_range)
/// - 失敗: 変えうる bits — 読めた所まで進む
#[flux_rs::spec(fn(&mut Bits, u32) -> Result<i16, Broken>)]
fn read_difference(bits: &mut Bits<'_>, size: u32) -> Result<i16, Broken> {
    let Some(top) = size.checked_sub(1) else { return Ok(0) };
    let value = i16::try_from(bits.take(size)?).map_err(|_| Broken::Code)?;
    let half = 1_i16.checked_shl(top).ok_or(Broken::Code)?;
    // 上のビットが 0 の並びは -(2^size - 1) から。
    if value & half != 0 { Ok(value) } else { Ok(value.wrapping_sub(half.wrapping_mul(2)).wrapping_add(1)) }
}

/// 逃げの符号の後の大きさ (8 ビット、0 と 128 なら続く 8 ビット、表 B.5f)。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]
/// - 後: 符号つきの大きさ @test(long_sizes_follow_the_table)
/// - 失敗: 変えうる bits — 読めた所まで進む
#[flux_rs::spec(fn(&mut Bits) -> Result<i16, Broken>)]
fn read_long(bits: &mut Bits<'_>) -> Result<i16, Broken> {
    let short = i16::try_from(bits.take(8)?).map_err(|_| Broken::Code)?;
    match short {
        0 => i16::try_from(bits.take(8)?).map_err(|_| Broken::Code),
        128 => Ok(i16::try_from(bits.take(8)?).map_err(|_| Broken::Code)?.wrapping_sub(256)),
        129.. => Ok(short.wrapping_sub(256)),
        _ => Ok(short),
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
