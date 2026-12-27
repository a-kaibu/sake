//! 絵の符号化の仕方。

use crate::Broken;
use crate::bits::Bits;
use crate::motion::Reach;

/// 絵の種類と、その種類の動きの届く範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Coding {
    Intra,
    Forward(Reach),
    Both(Reach, Reach),
}

/// 絵のヘッダ (開始符号の後から) の種類と動きの届く範囲を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、D の絵・予約の種類・届く範囲の符号 0 は [`Broken::Header`]
/// - 後: 絵の種類と、その種類の動きの届く範囲 @test(a_stream_decodes_to_the_measured_pictures)
/// - 失敗: 変えうる bits — 読めた所まで進む
pub(super) fn read_coding(bits: &mut Bits<'_>) -> Result<Coding, Broken> {
    bits.skip(10)?;
    let kind = bits.take(3)?;
    bits.skip(16)?;
    match kind {
        1 => Ok(Coding::Intra),
        2 => Ok(Coding::Forward(Reach::read(bits)?)),
        3 => Ok(Coding::Both(Reach::read(bits)?, Reach::read(bits)?)),
        _ => Err(Broken::Header),
    }
}
