//! 再配置の書き込み: 決まった番地を、セグメントの内容の場所へ書く。
//!
//! 足し込みの再配置は、書く欄ごとに今の内容へ足す (欄の桁あふれは隣の欄へ伝わらない)。配布されている NE 158 本で足し込みを
//! 使うのは、位置と番地 (位置だけが 0 でない) とセレクター (元の内容が 0) だけで、どれもこの読み方で一つに決まる。

use crate::ne::{Relocation, Source};

/// 書く番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    /// セレクター。
    pub selector: u16,
    /// セグメントの中の位置。
    pub offset: u16,
}

/// 書く場所が、渡した内容の外にある (解析したときと違う大きさの内容を渡した)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outside;

/// 16 ビットの欄に `value` を書く。足し込みなら今の内容へ足す。
///
/// # 契約
/// - 後: 足し込みなら今の値との和 (16 ビットで回る)、そうでなければ `value` @kani(fields_do_not_carry)
/// - 変える: field
///
/// 篩型で絞らない: 値はどれでも (16 ビットで回る和)
#[flux_rs::spec(fn(&mut [u8; 2], u16, bool))]
const fn word(field: &mut [u8; 2], value: u16, additive: bool) {
    let base = if additive { u16::from_le_bytes(*field) } else { 0 };
    *field = base.wrapping_add(value).to_le_bytes();
}

/// 一つの場所 `at` に `address` のうち `source` の欄を書く。
///
/// # 契約
/// - 拒む: 書くバイトが `contents` の外なら [`Outside`]
/// - 後: `at` からの [`Source::width`] バイトだけが変わる @kani(fields_do_not_carry)
/// - 変える: contents
/// - 失敗: 何も変えない @kani(fields_do_not_carry)
///
/// 篩型で絞らない: 位置はどの値でも (外なら Err で返す)
#[flux_rs::spec(fn(&mut [u8], u16, Source, Address, bool) -> Result<(), Outside>)]
fn site(contents: &mut [u8], at: u16, source: Source, address: Address, additive: bool) -> Result<(), Outside> {
    let Some(rest) = contents.get_mut(usize::from(at)..) else { return Err(Outside) };
    match source {
        Source::LowByte => {
            let Some(byte) = rest.first_mut() else { return Err(Outside) };
            let [low, _] = address.offset.to_le_bytes();
            *byte = if additive { byte.wrapping_add(low) } else { low };
        }
        Source::Segment | Source::Offset => {
            let Some(field) = rest.first_chunk_mut::<2>() else { return Err(Outside) };
            let value = if matches!(source, Source::Segment) { address.selector } else { address.offset };
            word(field, value, additive);
        }
        Source::Far => {
            let Some([a, b, c, d]) = rest.first_chunk_mut::<4>() else { return Err(Outside) };
            let (mut offset, mut selector) = ([*a, *b], [*c, *d]);
            word(&mut offset, address.offset, additive);
            word(&mut selector, address.selector, additive);
            [*a, *b] = offset;
            [*c, *d] = selector;
        }
    }
    Ok(())
}

/// 再配置 `relocation` の全ての場所へ、相手の番地 `address` を書く。
///
/// # 契約
/// - 拒む: 書くバイトが `contents` の外なら [`Outside`]
/// - 後: 全ての場所に番地の欄がある @test(every_site_gets_the_address)
/// - 変える: contents
/// - 失敗: 変えうる contents — 外の場所より前の場所には書いてある @test(every_site_gets_the_address)
///
/// 篩型で絞らない: 内容はどの長さでも (外なら Err で返す)
#[flux_rs::spec(fn(&mut [u8], &Relocation, Address) -> Result<(), Outside>)]
pub fn write(contents: &mut [u8], relocation: &Relocation, address: Address) -> Result<(), Outside> {
    for at in &relocation.sites {
        site(contents, *at, relocation.source, address, relocation.additive)?;
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
