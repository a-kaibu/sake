//! 動きベクトルの符号の読み取り (2.4.3.6 節と 2.4.4.2 節)。

use crate::Broken;
use crate::bits::Bits;
use crate::codes::Table;

/// 絵のヘッダが決める、動きの届く範囲と単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reach {
    /// 単位が 1 画素か (立っていなければ半画素)。
    whole: bool,
    /// 符号に続く余りのビット数 (0〜6)。
    extra: u32,
}

impl Reach {
    /// 絵のヘッダから読む。
    ///
    /// # 契約
    /// - 拒む: 途中で終われば [`Broken::Cut`]、範囲の符号が 0 なら [`Broken::Header`]
    /// - 後: 単位と余りのビット数 @test(vectors_wrap_into_their_reach)
    /// - 変える: bits
    /// - 失敗: 変えうる bits — 読めた所まで進む
    pub(crate) fn read(bits: &mut Bits<'_>) -> Result<Reach, Broken> {
        let whole = bits.flag()?;
        let extra = bits.take(3)?.checked_sub(1).ok_or(Broken::Header)?;
        Ok(Reach { whole, extra })
    }
}

/// 動きベクトル。単位は [`Reach`] が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Vector {
    right: i16,
    down: i16,
}

/// 半画素を単位とする動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Halves {
    pub(crate) right: i16,
    pub(crate) down: i16,
}

impl Vector {
    /// 動きなし。
    pub(crate) const ZERO: Vector = Vector { right: 0, down: 0 };

    /// 続くベクトルを読む。`self` は前のベクトル (予測)。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外なら [`Broken::Code`]、途中で終われば [`Broken::Cut`]
    /// - 後: 予測に差を足し、届く範囲に巻き戻したベクトル @test(vectors_wrap_into_their_reach)
    /// - 変える: bits
    /// - 失敗: 変えうる bits — 読めた所まで進む
    pub(crate) fn read(self, bits: &mut Bits<'_>, codes: &Table, reach: Reach) -> Result<Vector, Broken> {
        let right = read_part(bits, codes, reach.extra, self.right)?;
        let down = read_part(bits, codes, reach.extra, self.down)?;
        Ok(Vector { right, down })
    }

    /// 半画素を単位とする動き。
    ///
    /// # 契約
    /// - 後: 単位が 1 画素なら 2 倍 @test(vectors_wrap_into_their_reach)
    pub(crate) const fn halves(self, reach: Reach) -> Halves {
        if reach.whole {
            Halves { right: self.right.wrapping_mul(2), down: self.down.wrapping_mul(2) }
        } else {
            Halves { right: self.right, down: self.down }
        }
    }
}

/// 一方向の成分を読む。
///
/// # 契約
/// - 拒む: 符号が仕様の外なら [`Broken::Code`]、途中で終われば [`Broken::Cut`]
/// - 後: 前の成分に差を足し、-16f 以上 16f 未満 (f = 2^extra) に巻き戻した値 @test(vectors_wrap_into_their_reach)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
///
/// 篩型で絞らない: 動きはどの値でも (届く範囲に巻き戻す)
#[flux_rs::spec(fn(&mut Bits, &Table, u32, i16) -> Result<i16, Broken>)]
fn read_part(bits: &mut Bits<'_>, codes: &Table, extra: u32, previous: i16) -> Result<i16, Broken> {
    let code = codes.read(bits)?;
    let unit = 1_i16.checked_shl(extra).ok_or(Broken::Header)?;
    let difference = if code == 0 || extra == 0 {
        code
    } else {
        let rest = i16::try_from(bits.take(extra)?).map_err(|_| Broken::Code)?;
        let size = code.saturating_abs().saturating_sub(1).saturating_mul(unit).saturating_add(rest).saturating_add(1);
        if code.is_negative() { size.saturating_neg() } else { size }
    };
    let limit = unit.saturating_mul(16);
    let sum = previous.saturating_add(difference);
    Ok(if sum >= limit {
        sum.saturating_sub(limit.saturating_mul(2))
    } else if sum < limit.saturating_neg() {
        sum.saturating_add(limit.saturating_mul(2))
    } else {
        sum
    })
}

#[cfg(test)]
mod tests;
