//! Base64 の字と、書き方・読み方 (crypt32 の CRYPT_STRING_BASE64・CRYPT_STRING_BASE64URI)。
//!
//! 全て Windows 実機 (guest/cryptenc.golden・guest/cryptdec.golden・guest/cryptgrid.golden・guest/cryptline.golden) で測った。
//! - 書くときは 64 字ごとと終わりに行の終わりを置く。BASE64URI は `-` と `_` を使い、詰め物の `=` を書かない。
//! - 読むときは空白 (0x09・0x0A・0x0D・0x20) を飛ばし、4 字ずつ 3 バイトにする。半端な 1 字から 3 字で終わっても読め、足りない字は
//!   [`LACKING`] として足す (1 字なら下から 3 番目のビットが立つ)。
//! - 標準の字では、半端な組の後の `=` は組を 4 字にするだけ続かなければ読めず、続けばその後ろは何でも良い。4 字の組が一つでも
//!   済んだ後の、知らない字の後ろも何でも良い。
//! - CRYPT_STRING_STRICT は、組の後ろの余りと、1 字の組の詰め物を断る。済んだ組の後ろの 3 つまでの `=` は読める。BASE64URI の字は、知らない字があれば読めない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 一行の字の数。
const LINE: usize = 64;
/// 足りない字の値 (6 ビットに収まらず、前の字の下のビットに重なる)。
const LACKING: u32 = 64;
/// CRYPT_STRING_STRICT で、組の境の後ろに在って良い詰め物の数。
const SPARE: usize = 3;
/// 詰め物の字。
const PADDING: u8 = b'=';

/// 62 番目と 63 番目の字の組。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Alphabet {
    /// `+` と `/` (RFC 4648 の 4 節)。
    Standard,
    /// `-` と `_` (同じく 5 節)。
    Url,
}

impl Alphabet {
    /// 下位の 6 ビット `value` の字。
    ///
    /// # 契約
    /// - 後: `A`-`Z`・`a`-`z`・`0`-`9` と、自分の 62 番目と 63 番目の字 @kani(crypt_base64_units)
    ///
    /// 篩型で絞らない: 上位のビットは見ない
    #[flux_rs::spec(fn(Self, u32) -> u8)]
    const fn unit(self, value: u32) -> u8 {
        let [low, ..] = (value & 0x3F).to_le_bytes();
        match (low, self) {
            (0..=25, _) => low.saturating_add(b'A'),
            (26..=51, _) => low.saturating_add(b'a' - 26),
            (52..=61, _) => low.saturating_sub(52).saturating_add(b'0'),
            (62, Alphabet::Standard) => b'+',
            (62, Alphabet::Url) => b'-',
            (_, Alphabet::Standard) => b'/',
            (_, Alphabet::Url) => b'_',
        }
    }

    /// 字 `unit` の値。
    ///
    /// # 契約
    /// - 拒む: 自分の字でなければ `None`
    /// - 後: [`Alphabet::unit`] の逆 @kani(crypt_base64_units)
    ///
    /// 篩型で絞らない: 字はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u8) -> Option<u32>)]
    const fn value(self, unit: u8) -> Option<u32> {
        let value = match (unit, self) {
            (b'A'..=b'Z', _) => unit.saturating_sub(b'A'),
            (b'a'..=b'z', _) => unit.saturating_sub(b'a').saturating_add(26),
            (b'0'..=b'9', _) => unit.saturating_sub(b'0').saturating_add(52),
            (b'+', Alphabet::Standard) | (b'-', Alphabet::Url) => 62,
            (b'/', Alphabet::Standard) | (b'_', Alphabet::Url) => 63,
            _ => return None,
        };
        Some(u32::from_le_bytes([value, 0, 0, 0]))
    }
}

/// 飛ばす空白か。
///
/// # 契約
/// - 後: タブ・LF・CR・空白だけが真 @test(sake::guests cryptdec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8) -> bool)]
pub(super) const fn blank(unit: u8) -> bool {
    matches!(unit, b'\t' | b'\n' | b'\r' | b' ')
}

/// 3 バイト以下の `bytes` の 4 字 (足りない所は `None`)。
///
/// # 契約
/// - 後: 上位のビットから 6 ビットずつの字。1 バイトは 2 字、2 バイトは 3 字、3 バイトは 4 字 @kani(crypt_base64_groups)
///
/// 篩型で絞らない: 切れ端はどの長さでも (4 つ目からは見ない)
#[flux_rs::spec(fn(&[u8], Alphabet) -> [Option<u8>; 4])]
fn group(bytes: &[u8], alphabet: Alphabet) -> [Option<u8>; 4] {
    let at = |index: usize| bytes.get(index).copied();
    let whole = u32::from_be_bytes([0, at(0).unwrap_or(0), at(1).unwrap_or(0), at(2).unwrap_or(0)]);
    [
        at(0).map(|_| alphabet.unit(whole >> 18)),
        at(0).map(|_| alphabet.unit(whole >> 12)),
        at(1).map(|_| alphabet.unit(whole >> 6)),
        at(2).map(|_| alphabet.unit(whole)),
    ]
}

/// `data` の文字列。64 字ごとと終わりに `eol` を置く。
///
/// # 契約
/// - 後: `Alphabet::Standard` は 4 の倍数の字に `=` で揃え、`Alphabet::Url` は揃えない。[`read`] が元の `data` に読み戻す @test(every_length_reads_back) @test(sake::guests cryptenc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], Alphabet, &[u8]) -> Vec<u8>)]
pub(super) fn written(data: &[u8], alphabet: Alphabet, eol: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(data.len().saturating_mul(3) / 2);
    for line in data.chunks(LINE / 4 * 3) {
        for bytes in line.chunks(3) {
            for unit in group(bytes, alphabet) {
                match (unit, alphabet) {
                    (Some(unit), _) => text.push(unit),
                    (None, Alphabet::Standard) => text.push(PADDING),
                    (None, Alphabet::Url) => {}
                }
            }
        }
        text.extend(eol);
    }
    text
}

/// 読みかけの組。
#[derive(Debug, Clone, Copy, Default)]
struct Pending {
    /// 読んだ字の値 (上位が先)。
    bits: u32,
    /// 読んだ字の数 (0 から 3)。
    count: u8,
}

impl Pending {
    /// 値 `value` の字を足す。4 字になれば 3 バイトを `bytes` へ足して空になる。
    ///
    /// # 契約
    /// - 後: 4 字目なら 24 ビットを上位のバイトから足して空、他は字を一つ足した組 @kani(crypt_base64_groups)
    /// - 変える: self, bytes
    ///
    /// 篩型で絞らない: 値はどの値でも (上のビットは 24 ビットの外へ出る)
    #[flux_rs::spec(fn(&mut Self, u32, &mut Vec<u8>))]
    fn push(&mut self, value: u32, bytes: &mut Vec<u8>) {
        self.bits = self.bits << 6 | value;
        if self.count < 3 {
            self.count = self.count.saturating_add(1);
        } else {
            let [_, first, second, third] = self.bits.to_be_bytes();
            bytes.extend([first, second, third]);
            *self = Pending::default();
        }
    }

    /// 半端な組のバイト (1 字と 2 字は 1 バイト、3 字は 2 バイト)。
    ///
    /// # 契約
    /// - 後: 足りない字を [`LACKING`] として重ねた値の上位のバイト。空の組なら何も足さない @kani(crypt_base64_groups) @test(sake::guests cryptgrid::the_default_host_matches_windows)
    /// - 変える: bytes
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, &mut Vec<u8>))]
    fn finish(self, bytes: &mut Vec<u8>) {
        let bits = match self.count {
            0 => return,
            1 => self.bits << 18 | LACKING << 12,
            2 => self.bits << 12,
            _ => self.bits << 6,
        };
        let [_, first, second, _] = bits.to_be_bytes();
        bytes.push(first);
        if self.count == 3 {
            bytes.push(second);
        }
    }
}

/// `text` のバイト。`strict` は CRYPT_STRING_STRICT。
///
/// # 契約
/// - 拒む: 読めなければ `None` (規則はこのファイルの先頭)
/// - 後: 4 字ずつ 3 バイトの列 @test(every_length_reads_back) @test(sake::guests cryptgrid::the_default_host_matches_windows) @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], Alphabet, bool) -> Option<Vec<u8>>)]
pub(super) fn read(text: &[u8], alphabet: Alphabet, strict: bool) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut pending = Pending::default();
    let mut rest = text;
    while let Some((&unit, after)) = rest.split_first() {
        if let Some(value) = alphabet.value(unit) {
            pending.push(value, &mut bytes);
        } else if !blank(unit) {
            return (alphabet == Alphabet::Standard && ends(rest, pending.count, !bytes.is_empty(), strict)).then(|| {
                pending.finish(&mut bytes);
                bytes
            });
        }
        rest = after;
    }
    pending.finish(&mut bytes);
    Some(bytes)
}

/// 標準の字の後の `rest` (知らない字か `=` から始まる) で、文字列を終えて良いか。`count` は半端な組の字の数、`some` は済んだ組が在るか。
///
/// # 契約
/// - 後: 半端な組は `=` で 4 字に揃っていれば真、組の境では済んだ組が在れば真。`strict` は組の境の後ろの [`SPARE`] 個までの `=` の他の余りと、1 字の組を断る @test(sake::guests cryptgrid::the_default_host_matches_windows) @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (4 から引くだけ)
#[flux_rs::spec(fn(&[u8], u8, bool, bool) -> bool)]
fn ends(rest: &[u8], count: u8, some: bool, strict: bool) -> bool {
    if count == 0 {
        let pads = rest.iter().filter(|unit| **unit == PADDING).count();
        return some && (!strict || pads <= SPARE && rest.iter().all(|unit| *unit == PADDING || blank(*unit)));
    }
    if strict && count == 1 {
        return false;
    }
    let mut lacking = 4u8.saturating_sub(count);
    for unit in rest {
        if blank(*unit) {
            continue;
        }
        if lacking == 0 {
            return !strict;
        }
        if *unit != PADDING {
            return false;
        }
        lacking = lacking.saturating_sub(1);
    }
    lacking == 0
}
