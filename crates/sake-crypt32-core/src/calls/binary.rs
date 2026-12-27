//! 文字列をバイトの列にする `CryptStringToBinaryA`・`CryptStringToBinaryW`。
//!
//! 全て Windows 実機 (guest/cryptdec.golden・guest/cryptgrid.golden・guest/cryptline.golden) で測った。
//! - 文字列が NULL か、長さの無い W の空の文字列なら、どの出力にも触れず ERROR_INVALID_PARAMETER。
//! - 知らない書式と旗、読めない文字列は ERROR_INVALID_DATA で、飛ばした字の数と使った書式を 0 にし、入れ物が NULL なら長さも 0 にする。
//! - BASE64 と BASE64URI は、文字列の初めの `-`・`_`・`+`・`/`・`=` がどちらの字かで選び直す (CRYPT_STRING_STRICT は選び直さない)。
//!   BASE64URI として読めないか入れ物に入らなければ、標準の字で読み直す。
//! - 見出しの書式は、最初の `-----BEGIN ` から `-----` までの後ろ、`-----END ` の前を標準の字で読む。名前は見ない。見出しの
//!   直前の `-` は 2 つまで見出しの一部で、飛ばした字にも Base64 の字にも入らない。
//! - ANY の書式は [`crate::decode`] の順に試す。前の試みが失敗していれば、読めても最後のエラーは前の失敗のまま。
//! - 入れ物が足りなければ ERROR_MORE_DATA で長さは変えない。十六進は入る所まで書き、他は何も書かない。
//! - BINARY は、入れ物の大きさだけ文字列のメモリをそのまま写す。旗の無い W の BINARY は、文字列を A として扱う。

use sake_kernel32_core::codepage;
use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::memory::{put_length, read, word};
use super::{CryptStringCase, Encoding, Strings, case};
use crate::decode::{self, Failure, Outcome};
use crate::{BINARY, STRICT};

const FALSE: u32 = 0;
const TRUE: u32 = 1;

/// 関数の引数: 文字列、字数、旗、入れ物、大きさ、飛ばした数、使った書式。
pub type ToBinaryArgs = (Va, DataLength, Flags, Va, Va, Va, Va);

/// 出力の番地と入れ物。
#[derive(Debug, Clone, Copy)]
struct Outputs {
    /// 入れ物 (長さを聞くなら `None`)。
    bytes: Option<Va>,
    size: Va,
    /// 飛ばした字の数 (NULL なら書かない)。
    skipped: Va,
    /// 使った書式 (NULL なら書かない)。
    used: Va,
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

/// ゲストの文字列 (字数が 0 なら終わりの 0 まで)。長さの無い W の空の文字列は `None`。
fn source(state: &mut Strings<'_>, encoding: Encoding, text: Va, count: u32, flags: u32) -> Result<Option<Source>, Halt> {
    let exhausted = || Halt::Exhausted(kome::Resource::HostMemory);
    let len = sake_num::host_len(count);
    if encoding == Encoding::Ansi || decode::copies_as_is(flags) {
        let bytes = if count == 0 { state.guest.c_string(text, usize::MAX)?.ok_or_else(exhausted)? } else { read(&mut state.guest, text, len)? };
        return Ok(Some(Source { text: bytes, raw: Raw::Guest(text) }));
    }
    let units: Vec<u16> = if count == 0 {
        state.guest.wide_string(text, usize::MAX)?.ok_or_else(exhausted)?
    } else {
        let bytes = read(&mut state.guest, text, decode::wide_bytes(len))?;
        bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
    };
    if units.is_empty() {
        return Ok(None);
    }
    let raw = if flags & STRICT == 0 { Raw::Refused } else { Raw::Converted };
    let narrowed = codepage::ansi(&units, state.code_page).ok_or_else(|| case(CryptStringCase::TextOutsideCodePage))?;
    Ok(Some(Source { text: narrowed, raw }))
}

/// 読めない理由の最後のエラー。
const fn failure(failure: Failure) -> WinError {
    match failure {
        Failure::Data => WinError::INVALID_DATA,
        Failure::More => WinError::MORE_DATA,
    }
}

/// CryptStringToBinary の A と W。
///
/// # 契約
/// - 拒む: W で、コードページに無い文字があれば `Refused`
/// - 後: 規則はこのファイルの先頭。文字列・大きさ・入れ物に触れられなければ access violation @test(base64_round_trips) @test(sake::guests cryptdec::the_default_host_matches_windows) @test(sake::guests cryptgrid::the_default_host_matches_windows) @test(sake::guests cryptline::the_default_host_matches_windows)
fn string_to_binary(mut state: Strings<'_>, (text, count, flags, bytes, size, skipped, used): ToBinaryArgs, encoding: Encoding) -> Result<Answer, Halt> {
    if text.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let Some(source) = source(&mut state, encoding, text, count.0, flags.0)? else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    let capacity = sake_num::host_len(word(&mut state.guest, size)?);
    let outputs = Outputs { bytes: (bytes.get() != 0).then_some(bytes), size, skipped, used };
    let made = decode::plan(&source.text, flags.0, outputs.bytes.map(|_| capacity));
    if let Some(place) = outputs.bytes {
        for bytes in &made.writes {
            state.guest.write(place, bytes)?;
        }
    }
    let earlier = made.earlier.map(failure);
    match made.outcome {
        Outcome::Binary => binary(&mut state, &source, outputs, capacity, earlier),
        Outcome::Read { length, skipped, used } => finished(&mut state, outputs, [length, skipped, sake_num::host_len(used)], earlier),
        Outcome::Refused(refusal) => refused(&mut state, outputs, failure(refusal)),
    }
}

/// BINARY の試み。`error` は前の試みの失敗。
fn binary(state: &mut Strings<'_>, source: &Source, outputs: Outputs, capacity: usize, error: Option<WinError>) -> Result<Answer, Halt> {
    let from = match source.raw {
        Raw::Refused => return refused(state, outputs, WinError::RAW_WIDE_REFUSED),
        Raw::Guest(from) => Some(from),
        Raw::Converted => None,
    };
    let used = sake_num::host_len(BINARY);
    let Some(place) = outputs.bytes else {
        return finished(state, outputs, [source.text.len(), 0, used], error);
    };
    let copied = if let Some(from) = from {
        read(&mut state.guest, from, capacity)?
    } else {
        let mut copied = source.text.clone();
        copied.resize(capacity, 0);
        copied
    };
    state.guest.write(place, &copied)?;
    finished(state, outputs, [capacity, 0, used], error)
}

/// 読めた答え: 長さ・飛ばした字の数・使った書式 `values` を書いて TRUE。`error` が在れば最後のエラーに残す。
fn finished(state: &mut Strings<'_>, outputs: Outputs, values: [usize; 3], error: Option<WinError>) -> Result<Answer, Halt> {
    report(state, [outputs.size, outputs.skipped, outputs.used], values)?;
    Ok(match error {
        Some(error) => Answer::fail(error, TRUE),
        None => Answer::new(TRUE),
    })
}

/// 読めない答え: 飛ばした字の数と使った書式を 0 に、長さを聞かれていれば長さも 0 にして、最後のエラー `error` で FALSE。
fn refused(state: &mut Strings<'_>, outputs: Outputs, error: WinError) -> Result<Answer, Halt> {
    let size = if outputs.bytes.is_none() { outputs.size } else { Va::new(0) };
    report(state, [size, outputs.skipped, outputs.used], [0; 3])?;
    Ok(Answer::fail(error, FALSE))
}

/// `places` のうち NULL でない番地へ、同じ位置の値を書く。
fn report(state: &mut Strings<'_>, places: [Va; 3], values: [usize; 3]) -> Result<(), Halt> {
    for (place, value) in places.into_iter().zip(values) {
        if place.get() != 0 {
            put_length(&mut state.guest, place, value)?;
        }
    }
    Ok(())
}

/// `CryptStringToBinaryA`。
pub fn string_to_binary_a(state: Strings<'_>, args: ToBinaryArgs) -> Result<Answer, Halt> {
    string_to_binary(state, args, Encoding::Ansi)
}

/// `CryptStringToBinaryW`。
pub fn string_to_binary_w(state: Strings<'_>, args: ToBinaryArgs) -> Result<Answer, Halt> {
    string_to_binary(state, args, Encoding::Wide)
}
