//! 8.3 の名前の調べ (kernel32 の `CheckNameLegalDOS8Dot3A`・`CheckNameLegalDOS8Dot3W`)。
//!
//! Windows 実機 (guest/localeids.golden の legal) で測った: 名前を大文字の OEM のバイトにし、8 バイトまでの名前と、点と 3 バイトまでの
//! 拡張子なら使える。空の名前と `.`・`..` も使える。名前と拡張子の終わりの空白、二つ目の点、OEM に無い文字と [`OEM_UPPER`] に無い記号は使えない。

use sake_num::{Absent, OrAbsent as _};

use sake_kernel32_core::files::dosname::{SPACE, short_name};
use sake::win::args::DataLength;
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake::win::kernel32::Kernel32;
use crate::folders::Chars;
use sake::win::kernel32::names::NamePage;
use sake::win::abi::{self, Guest};
use sake::win::kernel32::path::{PathError, decode};

/// 8.3 の名前を調べる関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CheckNameLegalDOS8Dot3A", check_name_legal_a),
    api!(Kernel32, "CheckNameLegalDOS8Dot3W", check_name_legal_w),
];


/// 読む文字列の長さの上限 (Windows の UNICODE_STRING に収まる単位の数)。
const MAX_TEXT: usize = 0x7FFF;

/// 関数 `api` の文字列の引数 `text` を UTF-16 の単位にして読む。
///
/// # 契約
/// - 拒む: [`MAX_TEXT`] を超える長さか、[`decode`] の扱わない文字なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 単位の並び (A 版は `page` で読む)。NULL は `None`。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests searchpath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, NamePage, u32) -> Result<Result<Option<Vec<u16>>, Reply>, End>)]
fn read_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, page: NamePage, text: u32) -> Result<Result<Option<Vec<u16>>, Reply>, End> {
    if text == 0 {
        return Ok(Ok(None));
    }
    let at = ctx.at();
    match chars {
        Chars::Wide => match abi::read_wide(ctx.process(), ctx.env(), Va::new(text), MAX_TEXT).or_raise(at)? {
            Ok(units) => Ok(Ok(Some(units.ok_or_else(|| unsupported(api, Kernel32Case::TextTooLong))?.units().to_vec()))),
            Err(reply) => Ok(Err(reply)),
        },
        Chars::Ansi => match read_name_bytes(ctx, api, text)? {
            Ok(bytes) => match decode(&bytes, page) {
                Ok(units) => Ok(Ok(Some(units))),
                Err(PathError::Guest(_)) => Err(unsupported(api, Kernel32Case::InvalidName)),
                Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
            },
            Err(reply) => Ok(Err(reply)),
        },
    }
}

/// 関数 `api` の ANSI の文字列の引数 `text` (NULL でない) のバイト。
///
/// # 契約
/// - 拒む: [`MAX_TEXT`] を超える長さなら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 終わりの 0 の前のバイトの並び。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests searchpath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn read_name_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, text: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let at = ctx.at();
    abi::read_name(ctx.process(), ctx.env(), Va::new(text), MAX_TEXT, unsupported(api, Kernel32Case::TextTooLong)).or_raise(at)
}

/// SearchPathA・SearchPathW の引数。
/// 名前 `name` の、大文字の OEM のバイト。
///
/// # 契約
/// - 拒む: 932 の設定で ASCII の外の文字を含む名前は `Err`
/// - 後: 8.3 の名前なら大文字の OEM のバイト、使えない名前は `None` @test(sake::guests localeids::the_default_host_matches_windows)
fn oem_name(name: &[u16], code_page: CodePage) -> Result<Option<Vec<u8>>, Kernel32Case> {
    if code_page == CodePage::Japanese && name.iter().any(|unit| *unit >= 0x80) {
        return Err(Kernel32Case::NonAsciiName);
    }
    Ok(short_name(name))
}

/// 二つの関数の引数 (名前・OEM の入れ物・その大きさ・空白を含むかの出力・使えるかの出力)。
type Asked = (Va, Va, DataLength, Va, Va);

/// 二つの関数の手順。
///
/// # 契約
/// - 拒む: [`read_units`] と [`oem_name`] の拒むものは `Unsupported`。読み書きできなければアクセス違反の返事
/// - 後: 名前か使えるかの番地が NULL、NULL の入れ物に大きさがあれば FALSE と ERROR_INVALID_PARAMETER、使える名前と終わりの 0 が入れ物に収まらなければ何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER。他は TRUE で、使える名前なら NULL でない出力に OEM の名前と空白を含むかを書いてから使えるかに 1、使えなければ 0 だけを書く (最後のエラーは変えない) @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Asked) -> Result<Reply, End>)]
fn check_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, oem, size, spaces, legal): Asked) -> Result<Reply, End> {
    if name.get() == 0 || legal.get() == 0 || (oem.get() == 0 && size.0 != 0) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let code_page = ctx.core().code_page;
    let name = match read_units(ctx, api, chars, NamePage::ansi(code_page), name.get())? {
        Ok(name) => name.absent_default(Absent::Omitted),
        Err(reply) => return Ok(reply),
    };
    let found = oem_name(&name, code_page).map_err(|case| unsupported(api, case))?;
    if let Some(bytes) = &found {
        let spaced = u32::from(bytes.contains(&SPACE)).to_le_bytes();
        let mut text = bytes.clone();
        text.push(0);
        if oem.get() != 0 && sake::guest::host_len(size.0) < text.len() {
            return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
        }
        for (at, value) in [(oem, text.as_slice()), (spaces, spaced.as_slice())] {
            if at.get() != 0 && let Err(reply) = ctx.write_or_raise(at, value)? {
                return Ok(reply);
            }
        }
    }
    let answer = u32::from(found.is_some()).to_le_bytes();
    Ok(Reply::after(ctx.write_or_raise(legal, &answer)?, Reply::Return(TRUE)))
}

/// `CheckNameLegalDOS8Dot3A(名前, OEM の入れ物, 大きさ, 空白を含むか, 使えるか)`。
///
/// # 契約
/// - 拒む: [`check_name`] の拒むもの
/// - 後: [`check_name`] の答え @test(sake::guests localeids::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Asked) -> Result<Reply, End>)]
fn check_name_legal_a(ctx: &mut Ctx<'_, '_, Kernel32>, asked: Asked) -> Result<Reply, End> {
    check_name(ctx, "CheckNameLegalDOS8Dot3A", Chars::Ansi, asked)
}

/// `CheckNameLegalDOS8Dot3W(名前, OEM の入れ物, 大きさ, 空白を含むか, 使えるか)`。
///
/// # 契約
/// - 拒む: [`check_name`] の拒むもの
/// - 後: [`check_name`] の答え @test(sake::guests localeids::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Asked) -> Result<Reply, End>)]
fn check_name_legal_w(ctx: &mut Ctx<'_, '_, Kernel32>, asked: Asked) -> Result<Reply, End> {
    check_name(ctx, "CheckNameLegalDOS8Dot3W", Chars::Wide, asked)
}
