//! ゲストから読んだレコードと、比べ方・組の分け方。

use sake_kernel32_core::codepage::{self, CodePage};

use super::shape::{Comparing, Rule, Shape, Slot};
use crate::names::same_name;

/// 旗の節の欄。
const SECTION: u32 = 3;
/// 旗の「電文のバイトのまま」の印。
const RAW: u32 = 0x1_0000;

/// 文字列の版。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strings {
    /// UTF-16。
    Wide,
    /// UTF-8。
    Utf8,
    /// ANSI のコードページ。
    Ansi,
}

impl Strings {
    /// 番号 (DNS_CHARSET) の版。
    ///
    /// # 契約
    /// - 後: 1 は UTF-16、2 は UTF-8、3 は ANSI、他は `None` @test(charsets_come_from_the_flags)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Strings> {
        match number {
            1 => Some(Strings::Wide),
            2 => Some(Strings::Utf8),
            3 => Some(Strings::Ansi),
            _ => None,
        }
    }

    /// レコードの旗の文字の版の欄。
    ///
    /// # 契約
    /// - 後: 旗の 3・4 ビット目の [`Strings::from_number`] @test(charsets_come_from_the_flags)
    #[must_use]
    pub const fn from_flags(flags: u32) -> Option<Strings> {
        Strings::from_number(flags >> 3 & 3)
    }

    /// 番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Strings::Wide => 1,
            Strings::Utf8 => 2,
            Strings::Ansi => 3,
        }
    }
}

/// ゲストから読んだレコード。文字列は版に直す前のバイト (終わりの 0 を除く)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// 型。
    pub kind: u16,
    /// wDataLength。
    pub length: u16,
    /// 旗。
    pub flags: u32,
    /// 寿命。
    pub ttl: u32,
    /// dwReserved。
    pub reserved: u32,
    /// 持ち主の名前 (NULL なら `None`)。
    pub name: Option<Vec<u8>>,
    /// データの先頭 [`Shape::used`] バイト。
    pub data: Vec<u8>,
    /// [`Slot::Text`] の順の文字列 (NULL なら `None`)。
    pub texts: Vec<Option<Vec<u8>>>,
    /// [`Slot::Buffer`] の順の指す先 (NULL なら `None`)。
    pub buffers: Vec<Option<Vec<u8>>>,
}

/// 版に直した文字列。直せないバイトは元のまま比べる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    /// UTF-16。
    Units(Vec<u16>),
    /// 直せないバイト。
    Bytes(Vec<u8>),
}

/// 比較の答えられない場面。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weighted;

/// 文字列のバイトを版 `strings` で読む。
///
/// # 契約
/// - 後: UTF-16 はバイトの二つずつ (奇数の残りは捨てる)、UTF-8 と ANSI は直せなければバイトのまま @test(text_comparison_matches_a_model)
#[must_use]
pub fn decode(bytes: &[u8], strings: Strings, ansi: CodePage) -> Text {
    let units = match strings {
        Strings::Wide => {
            let (pairs, _) = bytes.as_chunks::<2>();
            Some(pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect())
        }
        Strings::Utf8 => str::from_utf8(bytes).ok().map(|text| text.encode_utf16().collect()),
        Strings::Ansi => codepage::wide(bytes, ansi),
    };
    match units {
        Some(units) => Text::Units(units),
        None => Text::Bytes(bytes.to_vec()),
    }
}

/// 比べるときの道具。
#[derive(Debug, Clone, Copy)]
pub struct Folding {
    /// 大文字の写し。
    pub upper: fn(u16) -> u16,
    /// ANSI のコードページ。
    pub ansi: CodePage,
}

impl Folding {
    /// 版 `strings` の文字列 `left` と `right` を `rule` で比べる。NULL どうしは同じ。
    ///
    /// # 契約
    /// - 拒む: 同じでない、ASCII でない字を持つ名前は [`Weighted`]
    /// - 後: 名前は [`same_name`]、大文字と小文字を区別しない文字列は写しの一致、他はそのままの一致 @test(text_comparison_matches_a_model)
    pub fn equal(self, rule: Rule, strings: Strings, left: Option<&[u8]>, right: Option<&[u8]>) -> Result<bool, Weighted> {
        let (Some(left), Some(right)) = (left, right) else { return Ok(left == right) };
        let (left, right) = (decode(left, strings, self.ansi), decode(right, strings, self.ansi));
        let (Text::Units(one), Text::Units(other)) = (&left, &right) else { return Ok(left == right) };
        match rule {
            Rule::Exact => Ok(one == other),
            Rule::Fold => {
                let mut same = one.len() == other.len();
                for (one, other) in one.iter().zip(other) {
                    same &= (self.upper)(*one) == (self.upper)(*other);
                }
                Ok(same)
            }
            Rule::Name => {
                if one == other {
                    Ok(true)
                } else {
                    same_name(one, other, self.upper).ok_or(Weighted)
                }
            }
        }
    }

    /// `DnsRecordCompare`。文字列は `first` の版で読む。
    ///
    /// # 契約
    /// - 拒む: [`Folding::equal`] と同じ
    /// - 後: 型・「電文のままの」旗・持ち主の名前・型ごとのデータが同じなら真。節・版・寿命・dwReserved は見ない @test(records_equal_themselves_and_ignore_the_ttl)
    pub fn same(self, first: &View, second: &View, shape: &Shape, strings: Strings) -> Result<bool, Weighted> {
        if first.kind != second.kind || (first.flags ^ second.flags) & RAW != 0 {
            return Ok(false);
        }
        if !self.equal(Rule::Name, strings, first.name.as_deref(), second.name.as_deref())? {
            return Ok(false);
        }
        if shape.comparing == Comparing::Raw {
            return Ok(first.length == second.length && first.data == second.data);
        }
        let mut text = 0;
        for slot in &shape.slots {
            let same = match *slot {
                Slot::Bytes { at, length } => {
                    let end = at.saturating_add(length);
                    first.data.get(at..end) == second.data.get(at..end)
                }
                Slot::Text { rule, .. } => {
                    let one = first.texts.get(text).and_then(Option::as_deref);
                    let other = second.texts.get(text).and_then(Option::as_deref);
                    text = text.saturating_add(1);
                    self.equal(rule, strings, one, other)?
                }
                Slot::Buffer { .. } => true,
            };
            if !same {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 組の中の `previous` の次のレコード `next` が、別の組を始めるか。
    ///
    /// # 契約
    /// - 拒む: [`Folding::equal`] と同じ
    /// - 後: 型か節が違うか、`next` に名前があって `previous` の名前と違えば真 (`previous` に名前が無くても違う) @test(sets_split_where_keys_change)
    pub fn begins_set(self, previous: &View, next: &View, strings: Strings) -> Result<bool, Weighted> {
        if previous.kind != next.kind || previous.flags & SECTION != next.flags & SECTION {
            return Ok(true);
        }
        match next.name.as_deref() {
            None => Ok(false),
            Some(name) => Ok(!self.equal(Rule::Name, strings, previous.name.as_deref(), Some(name))?),
        }
    }
}

/// `DnsRecordSetCompare` の組み合わせ。`equal[i][j]` は一つ目の組の i 番と二つ目の組の j 番が同じか。
/// 一つ目のレコードは順に、まだ残る同じ二つ目のレコードを全部取る。残った番号を返す。
///
/// # 契約
/// - 後: 一つ目の残りは取るものが無かったもの、二つ目の残りは取られなかったもの @test(leftovers_have_no_partner)
#[must_use]
pub fn leftovers(equal: &[Vec<bool>], seconds: usize) -> (Vec<usize>, Vec<usize>) {
    let mut taken = vec![false; seconds];
    let mut alone = Vec::new();
    for (first, row) in equal.iter().enumerate() {
        let mut found = false;
        for (taken, same) in taken.iter_mut().zip(row) {
            if *same && !*taken {
                *taken = true;
                found = true;
            }
        }
        if !found {
            alone.push(first);
        }
    }
    let mut rest = Vec::new();
    for (second, taken) in taken.iter().enumerate() {
        if !*taken {
            rest.push(second);
        }
    }
    (alone, rest)
}
