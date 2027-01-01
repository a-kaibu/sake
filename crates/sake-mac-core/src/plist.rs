//! プロパティリスト (`Info.plist`) を読む。XML の形と、バイナリの形 (`bplist00`)。
//!
//! 正しくない入力は [`Broken`] で拒む。深さと値の数には上限がある (同じ物を何度も指す形で膨らまない)。

use sake_ordered::BTreeMap;

mod binary;
mod xml;

#[cfg(test)]
mod tests;

/// 入れ子の深さの上限。
const DEPTH: usize = 64;
/// 一つのリストの値の数の上限。
const VALUES: usize = 100_000;

/// 値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// 文字列。
    String(String),
    /// 整数。
    Integer(i64),
    /// 実数の IEEE 754 のビット。
    Real(u64),
    /// 真偽。
    Bool(bool),
    /// バイト列。
    Data(Vec<u8>),
    /// 2001 年 1 月 1 日からの秒の IEEE 754 のビット。
    Date(u64),
    /// `NSKeyedArchiver` の物の番号 (バイナリの形だけ)。
    Uid(u64),
    /// 並び。
    Array(Vec<Value>),
    /// 鍵と値。
    Dictionary(BTreeMap<String, Value>),
}

/// 読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// 途中で終わる。
    Short,
    /// 形が違う。
    Shape,
    /// 深すぎるか、値が多すぎる。
    Large,
}

/// 残りの値の数。
struct Budget(usize);

impl Budget {
    fn take(&mut self) -> Result<(), Broken> {
        self.0 = self.0.checked_sub(1).ok_or(Broken::Large)?;
        Ok(())
    }
}

/// `bytes` のプロパティリスト。`bplist00` で始まればバイナリ、他は XML。
///
/// # 契約
/// - 拒む: 壊れた形、深すぎる入れ子、多すぎる値は [`Broken`] @test(sake-mac-core plist::tests::any_bytes_are_answered)
/// - 後: 書いた値と同じ値 @test(sake-mac-core plist::tests::both_forms_give_the_written_value)
pub fn parse(bytes: &[u8]) -> Result<Value, Broken> {
    if bytes.starts_with(b"bplist00") { binary::parse(bytes) } else { xml::parse(bytes) }
}
