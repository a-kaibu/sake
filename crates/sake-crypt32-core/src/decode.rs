//! 文字列をバイトの列にする読み方の決まり (`CryptStringToBinaryA`・`CryptStringToBinaryW`)。
//!
//! - BASE64 と BASE64URI は、文字列の初めの `-`・`_`・`+`・`/`・`=` がどちらの字かで選び直す (CRYPT_STRING_STRICT は選び直さない)。
//!   BASE64URI として読めないか入れ物に入らなければ、標準の字で読み直す。
//! - 見出しの書式は、最初の `-----BEGIN ` から `-----` までの後ろ、`-----END ` の前を標準の字で読む。名前は見ない。見出しの
//!   直前の `-` は 2 つまで見出しの一部で、飛ばした字にも Base64 の字にも入らない。
//! - ANY の書式は [`attempts`] の順に試す。前の試みが失敗していれば、読めても最後のエラーは前の失敗のまま。
//! - 入れ物が足りなければ ERROR_MORE_DATA で長さは変えない。十六進は入る所まで書き、他は何も書かない。

use sake_num::{Absent, OrAbsent as _};

use crate::base64::{self, Alphabet};
use crate::hex::{self, Columns};
use crate::{BASE64, BASE64_URI, BINARY, PERCENT_ESCAPE, STRICT};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 頼まれた書式の番号と、その読み方。
const STANDARD_TRY: (u32, Attempt) = (BASE64, Attempt::Base64(Alphabet::Standard));
const URL_TRY: (u32, Attempt) = (BASE64_URI, Attempt::Base64(Alphabet::Url));
/// 見出しの `-----` の前に続いていれば、見出しの一部とみなす `-` の数。
const EXTRA_DASHES: usize = 2;
/// 見出しの始まりと終わりと、名前の後ろの字。
const BEGIN: &[u8] = b"-----BEGIN ";
const FINISH: &[u8] = b"-----END ";
const DASHES: &[u8] = b"-----";

/// 一つの書式の試み。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempt {
    /// 見出しの間の Base64。
    Header,
    /// 頼まれた字の Base64。
    Base64(Alphabet),
    /// そのまま。
    Binary,
    /// 番地も字の列も無い十六進。
    Hex,
    /// 番地か字の列のある十六進。
    Columns(Columns),
}

/// HEXASCII。
const HEX_ASCII: (u32, Attempt) = (5, Attempt::Columns(Columns { address: false, units: true }));
/// HEXADDR。
const HEX_ADDRESS: (u32, Attempt) = (0xA, Attempt::Columns(Columns { address: true, units: false }));
/// HEXASCIIADDR。
const HEX_ASCII_ADDRESS: (u32, Attempt) = (0xB, Attempt::Columns(Columns { address: true, units: true }));

/// `text` の初めの印の字 (`-`・`_`・`+`・`/`・`=`) の属する Base64 の字。
///
/// # 契約
/// - 拒む: 印の字が無ければ `None`
/// - 後: `-` と `_` は BASE64URI、他は標準の字 @test(the_first_mark_chooses_the_alphabet) @test(sake::guests cryptgrid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn marked(text: &[u8]) -> Option<Alphabet> {
    text.iter().find_map(|unit| match unit {
        b'-' | b'_' => Some(Alphabet::Url),
        b'+' | b'/' | b'=' => Some(Alphabet::Standard),
        _ => None,
    })
}

/// `requested` の字を頼まれた、印の字 `marked` の在る Base64 の試み。
///
/// # 契約
/// - 後: `strict` は頼まれた字だけ。他は印の字を選び (無ければ頼まれた字)、BASE64URI の字の次は標準の字 @kani(crypt_decode_attempts) @test(the_first_mark_chooses_the_alphabet)
///
/// 篩型で絞らない: 整数を受け取らず返さない
const fn alphabets(requested: Alphabet, marked: Option<Alphabet>, strict: bool) -> &'static [(u32, Attempt)] {
    const EITHER: [(u32, Attempt); 2] = [URL_TRY, STANDARD_TRY];
    match (strict, requested, marked) {
        (true, Alphabet::Url, _) => EITHER.split_at(1).0,
        (true, Alphabet::Standard, _) | (false, _, Some(Alphabet::Standard)) | (false, Alphabet::Standard, None) => EITHER.split_at(1).1,
        (false, _, Some(Alphabet::Url)) | (false, Alphabet::Url, None) => &EITHER,
    }
}

/// 旗の語 `flags` の書式の、初めの印の字が `marked` の文字列の試みと、使った書式として返す番号 (試す順)。
///
/// # 契約
/// - 後: 知らない書式と旗は空。BASE64_ANY は見出し・BASE64・BASE64URI、ANY はその後に BINARY、HEX_ANY は HEXADDR・HEXASCIIADDR・HEX・HEXASCII @kani(crypt_decode_attempts) @test(sake::guests cryptdec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (決まった表を選ぶだけ)
const fn attempts(flags: u32, marked: Option<Alphabet>) -> &'static [(u32, Attempt)] {
    const ANY: [(u32, Attempt); 4] = [(0, Attempt::Header), STANDARD_TRY, URL_TRY, (BINARY, Attempt::Binary)];
    const HEX_ANY: [(u32, Attempt); 4] = [HEX_ADDRESS, HEX_ASCII_ADDRESS, (4, Attempt::Hex), HEX_ASCII];
    match flags & !(STRICT | PERCENT_ESCAPE) {
        0 => &[(0, Attempt::Header)],
        BASE64 => alphabets(Alphabet::Standard, marked, flags & STRICT != 0),
        BINARY => &[(BINARY, Attempt::Binary)],
        3 => &[(3, Attempt::Header)],
        4 => &[(4, Attempt::Hex)],
        5 => &[HEX_ASCII],
        6 => ANY.split_at(3).0,
        7 => &ANY,
        8 => &HEX_ANY,
        9 => &[(9, Attempt::Header)],
        0xA => &[HEX_ADDRESS],
        0xB => &[HEX_ASCII_ADDRESS],
        0xC => &[(0xC, Attempt::Hex)],
        BASE64_URI => alphabets(Alphabet::Url, marked, flags & STRICT != 0),
        _ => &[],
    }
}

/// 一つの試みの答え。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Reading {
    /// 読んだバイト (読めなくても、読めたところまで)。
    bytes: Vec<u8>,
    /// 終わりまで読めたか。
    whole: bool,
    /// 使った書式。
    used: u32,
    /// 見出しの前の字の数。
    skipped: usize,
    /// 途中で別の読み方に失敗し、最後のエラーに ERROR_INVALID_DATA が残るか。
    stumbled: bool,
}

impl Reading {
    /// 読めなかった答え。
    ///
    /// # 契約
    /// - 後: 一バイトも無い、読めなかった答え @test(sake::guests cryptdec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 書式の番号はどの値でも (覚えるだけ)
    const fn failed(used: u32) -> Self {
        Reading { bytes: Vec::new(), whole: false, used, skipped: 0, stumbled: true }
    }
}

/// `text` の中の `mark` の最初の位置。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: `mark` が続く最初の位置 @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn found(text: &[u8], mark: &[u8]) -> Option<usize> {
    (0..text.len()).find(|at| text.get(*at..).is_some_and(|rest| rest.starts_with(mark)))
}

/// 見出しの前の `text` から、見出しの一部とみなす余りの `-` を除いたもの。
///
/// # 契約
/// - 後: 終わりの `-` を [`EXTRA_DASHES`] 個まで除いた `text` @test(two_dashes_before_a_header_belong_to_it)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn without_extra(text: &[u8]) -> &[u8] {
    let mut rest = text;
    for _ in 0..EXTRA_DASHES {
        rest = rest.strip_suffix(b"-").absent(Absent::NotFound, rest);
    }
    rest
}

/// 見出しの間の Base64 の字と、見出しの前の字の数。
///
/// # 契約
/// - 拒む: 二つの見出しが揃わなければ `None`
/// - 後: 最初の BEGIN の見出しの後ろから、その後の最初の END の見出しの前まで。どちらも [`without_extra`] @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn between_headers(text: &[u8]) -> Option<(&[u8], usize)> {
    let begin = found(text, BEGIN)?;
    let name = text.get(begin.saturating_add(BEGIN.len())..)?;
    let body = name.get(found(name, DASHES)?.saturating_add(DASHES.len())..)?;
    let end = found(body, FINISH)?;
    found(body.get(end.saturating_add(FINISH.len())..)?, DASHES)?;
    Some((without_extra(body.get(..end)?), without_extra(text.get(..begin)?).len()))
}

/// 番号 `used` の試み `attempt` の、`text` の答え。
///
/// # 契約
/// - 後: 番地か字の列のある十六進は、終わりが一つのバイトだけの HEXASCII の他は `stumbled` @test(sake::guests cryptdec::the_default_host_matches_windows) @test(sake::guests cryptgrid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn read(used: u32, attempt: Attempt, text: &[u8], strict: bool) -> Reading {
    match attempt {
        Attempt::Header => match between_headers(text) {
            Some((body, skipped)) => match base64::read(body, Alphabet::Standard, strict) {
                Some(bytes) => Reading { bytes, whole: true, used, skipped, stumbled: false },
                None => Reading::failed(used),
            },
            None => Reading::failed(used),
        },
        Attempt::Base64(alphabet) => match base64::read(text, alphabet, strict) {
            Some(bytes) => Reading { bytes, whole: true, used, skipped: 0, stumbled: false },
            None => Reading::failed(used),
        },
        Attempt::Binary => Reading { bytes: text.to_vec(), whole: true, used, skipped: 0, stumbled: false },
        Attempt::Hex => {
            let hex::Read { bytes, whole } = hex::read_plain(text);
            Reading { bytes, whole, used, skipped: 0, stumbled: false }
        }
        Attempt::Columns(columns) => {
            let hex::Read { bytes, whole } = hex::read_columns(text, columns);
            Reading { bytes, whole, used, skipped: 0, stumbled: columns.address || !hex::lone_byte(text) }
        }
    }
}

/// 旗の語 `flags` が、W の文字列も A として写す BINARY か (百分率の旗は在ってよい)。
///
/// # 契約
/// - 後: BINARY と、CRYPT_STRING_PERCENTESCAPE を足した BINARY だけが真 @test(only_binary_copies_the_string_as_it_is)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[must_use]
pub const fn copies_as_is(flags: u32) -> bool {
    flags & !PERCENT_ESCAPE == BINARY
}

/// W の文字列の `units` 単位のバイト数。
///
/// # 契約
/// - 後: 2 倍 (溢れれば最大の値) @test(a_wide_unit_is_two_bytes)
///
/// 篩型で絞らない: 数はどの値でも (飽和して掛けるだけ)
#[must_use]
pub const fn wide_bytes(units: usize) -> usize {
    units.saturating_mul(2)
}

/// 読めない答えの理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// 読めない (ERROR_INVALID_DATA)。
    Data,
    /// 入れ物が足りない (ERROR_MORE_DATA)。
    More,
}

/// 試みの終わり方。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// BINARY の試みに着いた (入れ物へ写すのは呼び手)。
    Binary,
    /// 読めた。
    Read {
        /// 読んだバイトの数。
        length: usize,
        /// 見出しの前の飛ばした字の数。
        skipped: usize,
        /// 使った書式の番号。
        used: u32,
    },
    /// どの書式でも読めないか、入れ物に入らない。
    Refused(Failure),
}

/// 一つの呼び出しで入れ物へ書くものと終わり方。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// 入れ物の先頭へ順に書くバイト。
    pub writes: Vec<Vec<u8>>,
    /// 終わり方。
    pub outcome: Outcome,
    /// 前の試みの失敗 (読めても最後のエラーに残る)。
    pub earlier: Option<Failure>,
}

/// 旗の語 `flags` で文字列 `text` を読む段取り。`capacity` は入れ物の大きさ (長さを聞くだけなら `None`)。
///
/// # 契約
/// - 後: 書くバイトはどれも `capacity` 以下で、長さを聞くだけなら何も書かない @test(writes_fit_the_buffer) @test(sake::guests cryptdec::the_default_host_matches_windows) @test(sake::guests cryptgrid::the_default_host_matches_windows) @test(sake::guests cryptline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗と大きさはどの値でも (試みを順に回すだけ)
#[must_use]
pub fn plan(text: &[u8], flags: u32, capacity: Option<usize>) -> Plan {
    let mut writes = Vec::new();
    let mut error = None;
    for &(number, attempt) in attempts(flags, marked(text)) {
        if attempt == Attempt::Binary {
            return Plan { writes, outcome: Outcome::Binary, earlier: error };
        }
        let reading = read(number, attempt, text, flags & STRICT != 0);
        let fits = capacity.is_none_or(|capacity| reading.bytes.len() <= capacity);
        let partial = matches!(attempt, Attempt::Hex | Attempt::Columns(_));
        if let Some(capacity) = capacity
            && (partial || (reading.whole && fits))
        {
            writes.push(reading.bytes.get(..capacity).absent(Absent::PastEnd, &reading.bytes).to_vec());
        }
        if reading.stumbled {
            error = Some(Failure::Data);
        }
        if reading.whole && fits {
            let outcome = Outcome::Read { length: reading.bytes.len(), skipped: reading.skipped, used: reading.used };
            return Plan { writes, outcome, earlier: error };
        }
        error = Some(if reading.whole { Failure::More } else { Failure::Data });
    }
    let failure = error.absent(Absent::Windows("cryptdec"), Failure::Data);
    Plan { writes, outcome: Outcome::Refused(failure), earlier: error }
}
