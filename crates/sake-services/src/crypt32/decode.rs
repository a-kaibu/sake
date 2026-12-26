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

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest, GuestError};
use sake::win::state;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::{DataLength, Flags};
use sake_crypt32_core::decode::{self, Failure, Outcome};
use sake_crypt32_core::{BINARY, STRICT};
use crate::crypt32::{Crypt32, needs};
use sake::win::encoding::Encoding;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// 文字列をバイトの列にする関数。
pub static APIS: [Api; 2] = [
    api!(Crypt32, "CryptStringToBinaryA", string_to_binary_a),
    api!(Crypt32, "CryptStringToBinaryW", string_to_binary_w),
];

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
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, DataLength, Flags, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn string_to_binary_a(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, DataLength, Flags, Va, Va, Va, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, DataLength, Flags, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn string_to_binary_w(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, DataLength, Flags, Va, Va, Va, Va)) -> Result<Reply, End> {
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
    if encoding == Encoding::Ansi || decode::copies_as_is(flags) {
        let bytes = if count == 0 { abi::read_c_string(process, ctx.env(), text, usize::MAX).and_then(|found| found.ok_or(GuestError::End(state("終わりの無い文字列")))) } else { abi::read_vec(process, ctx.env(), text, len) };
        return Ok(bytes.or_raise(at)?.map(|bytes| Some(Source { text: bytes, raw: Raw::Guest(text) })));
    }
    let units = if count == 0 {
        abi::read_wide(process, ctx.env(), text, usize::MAX).and_then(|found| found.map(sake::text::Wide::into_units).ok_or(GuestError::End(state("終わりの無い文字列"))))
    } else {
        abi::read_vec(process, ctx.env(), text, decode::wide_bytes(len)).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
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
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &str, Encoding, (Va, DataLength, Flags, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn string_to_binary(
    ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, encoding: Encoding, (text, count, flags, bytes, size, skipped, used): (Va, DataLength, Flags, Va, Va, Va, Va),
) -> Result<Reply, End> {
    if text.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let source = match source(ctx, api, encoding, text, count.0, flags.0)? {
        Ok(Some(source)) => source,
        Ok(None) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Err(reply) => return Ok(reply),
    };
    let capacity = match ctx.read_or_raise::<u32>(size)? {
        Ok(capacity) => host_len(capacity),
        Err(reply) => return Ok(reply),
    };
    let outputs = Outputs { bytes: (bytes.get() != 0).then_some(bytes), size, skipped: skipped.get(), used: used.get() };
    let made = decode::plan(&source.text, flags.0, outputs.bytes.map(|_| capacity));
    if let Some(place) = outputs.bytes {
        for bytes in &made.writes {
            if let Err(reply) = ctx.write_or_raise(place, bytes)? {
                return Ok(reply);
            }
        }
    }
    let earlier = made.earlier.map(failure);
    match made.outcome {
        Outcome::Binary => binary(ctx, &source, outputs, capacity, earlier),
        Outcome::Read { length, skipped, used } => finished(ctx, outputs, [length, skipped, host_len(used)], earlier),
        Outcome::Refused(refusal) => refused(ctx, outputs, failure(refusal)),
    }
}

/// 読めない理由の最後のエラー。
///
/// # 契約
/// - 後: 読めないのは ERROR_INVALID_DATA、足りないのは ERROR_MORE_DATA @test(sake::guests cryptdec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
const fn failure(failure: Failure) -> WinError {
    match failure {
        Failure::Data => WinError::INVALID_DATA,
        Failure::More => WinError::MORE_DATA,
    }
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
        Raw::Refused => return refused(ctx, outputs, WinError::RAW_WIDE_REFUSED),
        Raw::Guest(from) => Some(from),
        Raw::Converted => None,
    };
    let Some(place) = outputs.bytes else {
        return finished(ctx, outputs, [source.text.len(), 0, host_len(BINARY)], error);
    };
    let copied = if let Some(from) = from {
        match ctx.read_vec_or_raise(from, capacity)? {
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
