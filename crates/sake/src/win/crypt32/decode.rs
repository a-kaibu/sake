//! 文字列をバイトの列にする `CryptStringToBinaryA`・`CryptStringToBinaryW`。
//!
//! 全て Windows 実機 (guest/cryptdec.golden・guest/cryptgrid.golden・guest/cryptline.golden) で測った。
//! - 文字列が NULL か、長さの無い W の空の文字列なら、どの出力にも触れず ERROR_INVALID_PARAMETER。
//! - 知らない書式と旗、読めない文字列は ERROR_INVALID_DATA で、飛ばした字の数と使った書式を 0 にし、入れ物が NULL なら長さも 0 にする。
//! - BASE64 と BASE64URI は、文字列の初めの `-`・`_`・`+`・`/`・`=` がどちらの字かで選び直す (CRYPT_STRING_STRICT は選び直さない)。
//!   BASE64URI として読めないか入れ物に入らなければ、標準の字で読み直す。
//! - 見出しの書式は、最初の `-----BEGIN ` から `-----` までの後ろ、`-----END ` の前を標準の字で読む。名前は見ない。見出しの
//!   直前の `-` は 2 つまで見出しの一部で、飛ばした字にも Base64 の字にも入らない。
//! - ANY の書式は [`attempts`] の順に試す。前の試みが失敗していれば、読めても最後のエラーは前の失敗のまま。
//! - 入れ物が足りなければ ERROR_MORE_DATA で長さは変えない。十六進は入る所まで書き、他は何も書かない。
//! - BINARY は、入れ物の大きさだけ文字列のメモリをそのまま写す。旗の無い W の BINARY は、文字列を A として扱う。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::crypt32::base64::{self, Alphabet};
use crate::win::crypt32::hex::{self, Columns};
use crate::win::crypt32::{Crypt32, PERCENT_ESCAPE, STRICT, needs};
use crate::win::encoding::Encoding;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 文字列をバイトの列にする関数。
pub static APIS: [Api; 2] = [
    api!(Crypt32, "CryptStringToBinaryA", string_to_binary_a),
    api!(Crypt32, "CryptStringToBinaryW", string_to_binary_w),
];

/// CRYPT_STRING_BASE64。
const BASE64: u32 = 1;
/// CRYPT_STRING_BINARY。
const BINARY: u32 = 2;
/// CRYPT_STRING_BASE64URI。
const BASE64_URI: u32 = 0xD;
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
#[flux_rs::spec(fn(&[u8]) -> Option<Alphabet>)]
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
#[flux_rs::spec(fn(Alphabet, Option<Alphabet>, bool) -> &[(u32, Attempt)])]
const fn alphabets(requested: Alphabet, marked: Option<Alphabet>, strict: bool) -> &'static [(u32, Attempt)] {
    const EITHER: [(u32, Attempt); 2] = [URL_TRY, STANDARD_TRY];
    let chosen = match marked {
        Some(marked) => marked,
        None => requested,
    };
    match (strict, requested, chosen) {
        (true, Alphabet::Url, _) => EITHER.split_at(1).0,
        (true, Alphabet::Standard, _) | (false, _, Alphabet::Standard) => EITHER.split_at(1).1,
        (false, _, Alphabet::Url) => &EITHER,
    }
}

/// 旗の語 `flags` の書式の、初めの印の字が `marked` の文字列の試みと、使った書式として返す番号 (試す順)。
///
/// # 契約
/// - 後: 知らない書式と旗は空。BASE64_ANY は見出し・BASE64・BASE64URI、ANY はその後に BINARY、HEX_ANY は HEXADDR・HEXASCIIADDR・HEX・HEXASCII @kani(crypt_decode_attempts) @test(sake::guests cryptdec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (決まった表を選ぶだけ)
#[flux_rs::spec(fn(u32, Option<Alphabet>) -> &[(u32, Attempt)])]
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
    #[flux_rs::spec(fn(u32) -> Self)]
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
#[flux_rs::spec(fn(&[u8], &[u8]) -> Option<usize>)]
fn found(text: &[u8], mark: &[u8]) -> Option<usize> {
    (0..text.len()).find(|at| text.get(*at..).is_some_and(|rest| rest.starts_with(mark)))
}

/// 見出しの前の `text` から、見出しの一部とみなす余りの `-` を除いたもの。
///
/// # 契約
/// - 後: 終わりの `-` を [`EXTRA_DASHES`] 個まで除いた `text` @test(two_dashes_before_a_header_belong_to_it)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> &[u8])]
fn without_extra(text: &[u8]) -> &[u8] {
    let mut rest = text;
    for _ in 0..EXTRA_DASHES {
        rest = rest.strip_suffix(b"-").unwrap_or(rest);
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
#[flux_rs::spec(fn(&[u8]) -> Option<(&[u8], usize)>)]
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
#[flux_rs::spec(fn(u32, Attempt, &[u8], bool) -> Reading)]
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

/// 出力の番地と入れ物。
#[derive(Debug, Clone, Copy)]
struct Outputs {
    /// 入れ物 (長さを聞くなら `None`)。
    bytes: Option<Va>,
    size: Va,
    /// 飛ばした字の数 (NULL なら書かない)。
    skipped: u32,
    /// 使った書式 (NULL なら書かない)。
    used: u32,
}

/// 読んだ文字列。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    /// 既定のコードページのバイト。
    text: Vec<u8>,
    /// BINARY の入れ物へ写すもの。
    raw: Raw,
}

/// BINARY の写し方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Raw {
    /// ゲストの文字列のメモリをそのまま写す。
    Guest(Va),
    /// 変換したバイトと、その後ろの 0 を写す。
    Converted,
    /// W の ANY は写せない。
    Refused,
}

/// `CryptStringToBinaryA(文字列, 字数, 旗, 入れ物, 大きさ, 飛ばした数, 使った書式)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`string_to_binary`] の A @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End>)]
fn string_to_binary_a(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End> {
    string_to_binary(ctx, "CryptStringToBinaryA", Encoding::Ansi, args)
}

/// `CryptStringToBinaryW(文字列, 字数, 旗, 入れ物, 大きさ, 飛ばした数, 使った書式)`。
///
/// # 契約
/// - 拒む: コードページに無い文字があれば `Unsupported`、kome の失敗なら `End`
/// - 後: [`string_to_binary`] の W @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End>)]
fn string_to_binary_w(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End> {
    string_to_binary(ctx, "CryptStringToBinaryW", Encoding::Wide, args)
}

/// ゲストの文字列 (字数が 0 なら終わりの 0 まで)。
///
/// # 契約
/// - 拒む: W で、コードページに無い文字があれば `Unsupported`、kome の失敗なら `End`
/// - 後: 触れられなければ access violation の答え、長さの無い W の空の文字列は `None`、他は読んだ文字列 @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地と字数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &str, Encoding, Va, u32, u32) -> Result<Result<Option<Source>, Reply>, End>)]
fn source(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, encoding: Encoding, text: Va, count: u32, flags: u32) -> Result<Result<Option<Source>, Reply>, End> {
    let at = ctx.at();
    let process = ctx.process();
    let len = host_len(count);
    if encoding == Encoding::Ansi || flags & !PERCENT_ESCAPE == BINARY {
        let bytes = if count == 0 { abi::read_c_string(process, ctx.env(), text, usize::MAX).map(Option::unwrap_or_default) } else { abi::read_vec(process, ctx.env(), text, len) };
        return Ok(bytes.or_raise(at)?.map(|bytes| Some(Source { text: bytes, raw: Raw::Guest(text) })));
    }
    let units = if count == 0 {
        abi::read_wide(process, ctx.env(), text, usize::MAX).map(|wide| wide.map_or_else(Vec::new, crate::text::Wide::into_units))
    } else {
        abi::read_vec(process, ctx.env(), text, len.saturating_mul(2)).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
    };
    let units: Vec<u16> = match units.or_raise(at)? {
        Ok(units) => units,
        Err(reply) => return Ok(Err(reply)),
    };
    if units.is_empty() {
        return Ok(Ok(None));
    }
    let raw = if flags & STRICT == 0 { Raw::Refused } else { Raw::Converted };
    Ok(Ok(Some(Source { text: needs::narrowed(ctx, api, &units)?, raw })))
}

/// CryptStringToBinary の A と W。
///
/// # 契約
/// - 拒む: W で、コードページに無い文字があれば `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭。文字列・大きさ・入れ物に触れられなければ access violation @test(sake::guests cryptdec::the_default_host_matches_windows) @test(sake::guests cryptgrid::the_default_host_matches_windows) @test(sake::guests cryptline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &str, Encoding, (Va, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End>)]
fn string_to_binary(
    ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, encoding: Encoding, (text, count, flags, bytes, size, skipped, used): (Va, u32, u32, u32, Va, u32, u32),
) -> Result<Reply, End> {
    if text.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let source = match source(ctx, api, encoding, text, count, flags)? {
        Ok(Some(source)) => source,
        Ok(None) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Err(reply) => return Ok(reply),
    };
    let capacity = match ctx.read_or_raise::<u32>(size)? {
        Ok(capacity) => host_len(capacity),
        Err(reply) => return Ok(reply),
    };
    let outputs = Outputs { bytes: (bytes != 0).then_some(Va::new(bytes)), size, skipped, used };
    let mut error = None;
    for &(number, attempt) in attempts(flags, marked(&source.text)) {
        if attempt == Attempt::Binary {
            return binary(ctx, &source, outputs, capacity, error);
        }
        let reading = read(number, attempt, &source.text, flags & STRICT != 0);
        let fits = outputs.bytes.is_none() || reading.bytes.len() <= capacity;
        let partial = matches!(attempt, Attempt::Hex | Attempt::Columns(_));
        if let Some(place) = outputs.bytes
            && (partial || (reading.whole && fits))
            && let Err(reply) = ctx.write_or_raise(place, reading.bytes.get(..capacity).unwrap_or(&reading.bytes))?
        {
            return Ok(reply);
        }
        if reading.stumbled {
            error = Some(WinError::INVALID_DATA);
        }
        if reading.whole && fits {
            return finished(ctx, outputs, [reading.bytes.len(), reading.skipped, host_len(reading.used)], error);
        }
        error = Some(if reading.whole { WinError::MORE_DATA } else { WinError::INVALID_DATA });
    }
    refused(ctx, outputs, error.unwrap_or(WinError::INVALID_DATA))
}

/// BINARY の試み。`error` は前の試みの失敗。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 長さを聞かれれば字数、入れ物があれば `capacity` バイトを全て写してその大きさ。W の ANY は ERROR_INVALID_USER_BUFFER @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (写せる所まで)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &Source, Outputs, usize, Option<WinError>) -> Result<Reply, End>)]
fn binary(ctx: &mut Ctx<'_, '_, Crypt32>, source: &Source, outputs: Outputs, capacity: usize, error: Option<WinError>) -> Result<Reply, End> {
    let from = match source.raw {
        Raw::Refused => return refused(ctx, outputs, WinError::INVALID_USER_BUFFER),
        Raw::Guest(from) => Some(from),
        Raw::Converted => None,
    };
    let Some(place) = outputs.bytes else {
        return finished(ctx, outputs, [source.text.len(), 0, host_len(BINARY)], error);
    };
    let at = ctx.at();
    let copied = if let Some(from) = from {
        match abi::read_vec(ctx.process(), ctx.env(), from, capacity).or_raise(at)? {
            Ok(copied) => copied,
            Err(reply) => return Ok(reply),
        }
    } else {
        let mut copied = source.text.clone();
        copied.resize(capacity, 0);
        copied
    };
    match ctx.write_or_raise(place, &copied)? {
        Ok(()) => finished(ctx, outputs, [capacity, 0, host_len(BINARY)], error),
        Err(reply) => Ok(reply),
    }
}

/// 読めた答え: 長さ・飛ばした字の数・使った書式 `values` を書いて TRUE。`error` が在れば最後のエラーに残す。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない値とスレッド環境へ書けないときは `End`
/// - 後: 長さと、NULL でない二つの出力を書いた答え。触れられなければ access violation @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, Outputs, [usize; 3], Option<WinError>) -> Result<Reply, End>)]
fn finished(ctx: &mut Ctx<'_, '_, Crypt32>, outputs: Outputs, values: [usize; 3], error: Option<WinError>) -> Result<Reply, End> {
    if let Err(reply) = report(ctx, [outputs.size.get(), outputs.skipped, outputs.used], values)? {
        return Ok(reply);
    }
    match error {
        Some(error) => ctx.fail(error, TRUE),
        None => Ok(Reply::Return(TRUE)),
    }
}

/// 読めない答え: 飛ばした字の数と使った書式を 0 に、長さを聞かれていれば長さも 0 にして、最後のエラー `error` で FALSE。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: 入れ物が在れば長さは変えない。触れられなければ access violation @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, Outputs, WinError) -> Result<Reply, End>)]
fn refused(ctx: &mut Ctx<'_, '_, Crypt32>, outputs: Outputs, error: WinError) -> Result<Reply, End> {
    let size = if outputs.bytes.is_none() { outputs.size.get() } else { 0 };
    match report(ctx, [size, outputs.skipped, outputs.used], [0; 3])? {
        Ok(()) => ctx.fail(error, FALSE),
        Err(reply) => Ok(reply),
    }
}

/// `places` のうち NULL でない番地へ、同じ位置の値を書く。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない値と kome の失敗は `End`
/// - 後: 全て書いた。触れられなければ access violation の答え @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, [u32; 3], [usize; 3]) -> Result<Result<(), Reply>, End>)]
fn report(ctx: &mut Ctx<'_, '_, Crypt32>, places: [u32; 3], values: [usize; 3]) -> Result<Result<(), Reply>, End> {
    for (place, value) in places.into_iter().zip(values) {
        let value = u32::try_from(value).map_err(|_| End::Limit(kome::Resource::HostMemory))?;
        if place != 0
            && let Err(reply) = ctx.write_or_raise(Va::new(place), &value.to_le_bytes())?
        {
            return Ok(Err(reply));
        }
    }
    Ok(Ok(()))
}
