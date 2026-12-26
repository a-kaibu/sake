//! バイトの列を文字列にする `CryptBinaryToStringA`・`CryptBinaryToStringW`。
//!
//! 全て Windows 実機 (guest/cryptenc.golden) で測った。
//! - データが NULL か大きさが 0 なら、長さに触れず ERROR_INVALID_PARAMETER。知らない書式と旗も ERROR_INVALID_PARAMETER で、
//!   CRYPT_STRING_PERCENTESCAPE と十六進の書式の組は ERROR_INVALID_DATA。どちらも、入れ物が NULL なら長さを 0 にする。
//! - 入れ物が NULL なら終わりの 0 を含む長さを、書ければ含まない長さを返す。BINARY には終わりの 0 が無い。
//! - 入れ物が足りなければ ERROR_MORE_DATA。W は何も書かず (大きさ 0 なら ERROR_INVALID_PARAMETER)、A は入る所まで書く。どこで切れる
//!   かは書式の部分ごとに決まる ([`Pieces`])。長さは入れ物の大きさのままで、Base64 の字が全て入っていれば要る長さ。
//! - CRYPT_STRING_HASHDATA は、データの代わりにその SHA-1 を書く。
//! - CRYPT_STRING_PERCENTESCAPE は BASE64 と見出しの書式の `+`・`/`・`=` を `%2B`・`%2F`・`%3D` にし、BASE64_ANY などでは何も変えない。

use sake::win::args::{DataLength, Flags};
use sha1::{Digest, Sha1};

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake_crypt32_core::encode::{self, Refused};
use sake_crypt32_core::{HASH_DATA, PERCENT_ESCAPE};
use crate::crypt32::{Crypt32, needs};
use sake::win::encoding::Encoding;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// バイトの列を文字列にする関数。
pub static APIS: [Api; 2] = [
    api!(Crypt32, "CryptBinaryToStringA", binary_to_string_a),
    api!(Crypt32, "CryptBinaryToStringW", binary_to_string_w),
];

/// `CryptBinaryToStringA(データ, 大きさ, 旗, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`binary_to_string`] の A @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End>)]
fn binary_to_string_a(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End> {
    binary_to_string(ctx, "CryptBinaryToStringA", Encoding::Ansi, args)
}

/// `CryptBinaryToStringW(データ, 大きさ, 旗, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: コードページの文字にならないバイトを文字にするなら `Unsupported`、kome の失敗なら `End`
/// - 後: [`binary_to_string`] の W @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End>)]
fn binary_to_string_w(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End> {
    binary_to_string(ctx, "CryptBinaryToStringW", Encoding::Wide, args)
}

/// CryptBinaryToString の A と W。
///
/// # 契約
/// - 拒む: W で、コードページの文字にならないバイトを文字にするなら `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭。データ・長さ・入れ物に触れられなければ access violation @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &str, Encoding, (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End>)]
fn binary_to_string(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, encoding: Encoding, (data, size, flags, text, length): (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End> {
    if data.get() == 0 || size.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let style = match encode::style(flags.0) {
        Ok(style) => style,
        Err(refused) => {
            let error = match refused {
                Refused::Parameter => WinError::INVALID_PARAMETER,
                Refused::Data => WinError::INVALID_DATA,
            };
            if text.get() == 0
                && let Err(reply) = ctx.write_or_raise(length, &[0; 4])?
            {
                return Ok(reply);
            }
            return ctx.fail(error, FALSE);
        }
    };
    let bytes = match ctx.read_vec_or_raise(data, host_len(size.0))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let made = if flags.0 & HASH_DATA == 0 { encode::pieces(&bytes, style) } else { encode::pieces(&Sha1::digest(&bytes), style) };
    let binary = style.is_binary();
    let needed = made.needed(style);
    if text.get() == 0 {
        return answer(ctx, length, needed, None);
    }
    let capacity = match ctx.read_or_raise::<u32>(length)? {
        Ok(capacity) => host_len(capacity),
        Err(reply) => return Ok(reply),
    };
    if capacity < needed {
        return match encoding {
            Encoding::Wide if capacity == 0 => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
            Encoding::Wide => answer(ctx, length, made.short(capacity).1, Some(WinError::MORE_DATA)),
            Encoding::Ansi => {
                let (bytes, count) = made.short(capacity);
                match ctx.write_or_raise(text, &bytes)? {
                    Ok(()) => answer(ctx, length, count, Some(WinError::MORE_DATA)),
                    Err(reply) => Ok(reply),
                }
            }
        };
    }
    let mut out = made.into_text();
    let count = out.len();
    if !binary {
        out.push(0);
    }
    // 旗の無い W の BINARY は、データのバイトをそのまま写す。
    if encoding == Encoding::Wide && !(binary && flags.0 & (HASH_DATA | PERCENT_ESCAPE) == 0) {
        out = needs::widened(ctx, api, &out)?.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    }
    match ctx.write_or_raise(text, &out)? {
        Ok(()) => answer(ctx, length, count, None),
        Err(reply) => Ok(reply),
    }
}

/// 長さ `count` を `length` へ書き、`error` があれば FALSE とそのエラー、無ければ TRUE を返す。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない長さとスレッド環境へ書けないときは `End`
/// - 後: 触れられない `length` は access violation、他は長さを書いた答え @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長さを書いた後で止まる
///
/// 篩型で絞らない: 長さはどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, Va, usize, Option<WinError>) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Crypt32>, length: Va, count: usize, error: Option<WinError>) -> Result<Reply, End> {
    let count = u32::try_from(count).map_err(|_| End::Limit(kome::Resource::HostMemory))?;
    if let Err(reply) = ctx.write_or_raise(length, &count.to_le_bytes())? {
        return Ok(reply);
    }
    match error {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}
