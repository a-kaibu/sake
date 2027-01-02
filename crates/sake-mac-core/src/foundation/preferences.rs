//! `NSUserDefaults` の計算: 設定した値と登録した値の重なりと、文字列を数や真偽値として読むこと。
//!
//! 読み方は実機の記録 (`guest/mac/golden/appkit-defaults.stdout`)。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

/// 鍵から値。設定した値が、登録した値より先。
#[derive(Clone, Debug)]
pub struct Domains<V> {
    set: BTreeMap<Vec<u16>, V>,
    registered: BTreeMap<Vec<u16>, V>,
}

impl<V> Default for Domains<V> {
    fn default() -> Self {
        Self { set: BTreeMap::new(), registered: BTreeMap::new() }
    }
}

impl<V: Copy> Domains<V> {
    /// `key` の値。設定した値、無ければ登録した値。
    ///
    /// # 契約
    /// - 後: 設定した値が登録した値より先 @test(sake-mac-core foundation::preferences::tests::set_values_cover_registered_ones)
    #[must_use]
    pub fn get(&self, key: &[u16]) -> Option<V> {
        self.set.get(key).or_else(|| self.registered.get(key)).copied()
    }

    /// `key` の値を設定して、置き換えた値を返す。
    ///
    /// # 契約
    /// - 後: 返すのは、前に設定した値 @test(sake-mac-core foundation::preferences::tests::set_values_cover_registered_ones)
    pub fn set(&mut self, key: Vec<u16>, value: V) -> Option<V> {
        self.set.insert(key, value)
    }

    /// `key` の設定した値を外して返す。登録した値は残る。
    ///
    /// # 契約
    /// - 後: 登録した値は残る @test(sake-mac-core foundation::preferences::tests::set_values_cover_registered_ones)
    pub fn remove(&mut self, key: &[u16]) -> Option<V> {
        self.set.remove(key)
    }

    /// `key` の値を登録して、置き換えた登録の値を返す。
    ///
    /// # 契約
    /// - 後: 後の登録が前の登録を置き換える @test(sake-mac-core foundation::preferences::tests::set_values_cover_registered_ones)
    pub fn register(&mut self, key: Vec<u16>, value: V) -> Option<V> {
        self.registered.insert(key, value)
    }
}

/// ASCII の文字列だけの並び。ほかの文字を含む文字列の読み方は記録が無く `None`。
fn ascii(units: &[u16]) -> Option<Vec<u8>> {
    units.iter().map(|&unit| u8::try_from(unit).ok().filter(u8::is_ascii)).collect()
}

/// `rest` の先頭の空白を除く。`\r`・垂直タブ・改ページで始まる形は記録が無く `None`。
fn skipped(rest: &[u8], blank: fn(u8) -> bool) -> Option<&[u8]> {
    let from = rest.iter().position(|&byte| !blank(byte)).absent(Absent::PastEnd, rest.len());
    let rest = rest.get(from..)?;
    (!matches!(rest.first(), Some(b'\r' | 0x0B | 0x0C))).then_some(rest)
}

/// 符号を除く。
fn signed(rest: &[u8]) -> (bool, &[u8]) {
    match rest.strip_prefix(b"-") {
        Some(after) => (true, after),
        None => (false, rest.strip_prefix(b"+").absent(Absent::NotFound, rest)),
    }
}

/// `boolForKey:` の文字列: 大文字と小文字を区別せず `yes`・`true`・`1` のどれかそのもの。
///
/// # 契約
/// - 後: 実機の記録の通り @test(sake-mac-core foundation::preferences::tests::strings_read_as_recorded)
#[must_use]
pub fn truth(units: &[u16]) -> Option<bool> {
    let text = ascii(units)?;
    Some([b"yes".as_slice(), b"true", b"1"].iter().any(|word| text.eq_ignore_ascii_case(word)))
}

/// `integerForKey:` の文字列: 空白と改行の後に、符号と空白と数字だけが終わりまで続けばその値を `int` に収めた値、
/// そうでなければ 0。
///
/// # 契約
/// - 後: 実機の記録の通り @test(sake-mac-core foundation::preferences::tests::strings_read_as_recorded)
/// - 後: 整数を書いた文字列は、`int` に収めたその値 @test(sake-mac-core foundation::preferences::tests::whole_numbers_are_clamped)
#[must_use]
pub fn integer(units: &[u16]) -> Option<i64> {
    let text = ascii(units)?;
    let blank = |byte| matches!(byte, b' ' | b'\t' | b'\n');
    let (negative, rest) = signed(skipped(&text, blank)?);
    let digits = skipped(rest, blank)?;
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Some(0);
    }
    let size = digits.iter().fold(0_i64, |size, digit| size.saturating_mul(10).saturating_add(i64::from(digit.wrapping_sub(b'0'))));
    let value = if negative { size.saturating_neg() } else { size };
    Some(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)))
}

/// 先頭の数字の数。
fn digits(rest: &[u8]) -> usize {
    rest.iter().position(|byte| !byte.is_ascii_digit()).absent(Absent::PastEnd, rest.len())
}

/// `rest` の先頭の指数 (`e`、符号、一つ以上の数字) の長さ。指数でなければ `None`。
fn exponent(rest: &[u8]) -> Option<usize> {
    let after = rest.strip_prefix(b"e").or_else(|| rest.strip_prefix(b"E"))?;
    let (_, unsigned) = signed(after);
    let count = digits(unsigned);
    (count > 0).then(|| after.len().saturating_sub(unsigned.len()).saturating_add(count).saturating_add(1))
}

/// `floatForKey:` と `doubleForKey:` の文字列の、読む部分: 空白とタブの後の、十進の数の一番長い先頭。数でなければ `0`。
///
/// # 契約
/// - 後: 実機の記録の通り @test(sake-mac-core foundation::preferences::tests::strings_read_as_recorded)
#[must_use]
pub fn real(units: &[u16]) -> Option<String> {
    let text = ascii(units)?;
    let text = skipped(&text, |byte| matches!(byte, b' ' | b'\t'))?;
    let (negative, rest) = signed(text);
    let sign = usize::from(negative || rest.len() < text.len());
    let whole = digits(rest);
    let after = rest.get(whole..)?;
    // (小数点とその後の数字の長さ)
    let fraction = match after.strip_prefix(b".") {
        Some(after) => digits(after).saturating_add(1),
        None => 0,
    };
    // (`.` だけは数でない)
    if whole == 0 && fraction < 2 {
        return Some(String::from("0"));
    }
    let mantissa = whole.saturating_add(fraction);
    let exponent = rest.get(mantissa..).and_then(exponent).absent(Absent::NotFound, 0);
    let length = sign.saturating_add(mantissa).saturating_add(exponent);
    String::from_utf8(text.get(..length)?.to_vec()).ok()
}

#[cfg(test)]
mod tests;
