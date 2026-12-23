//! 8.3 の名前の調べ (kernel32 の `CheckNameLegalDOS8Dot3A`・`CheckNameLegalDOS8Dot3W`)。
//!
//! Windows 実機 (guest/localeids.golden の legal) で測った: 名前を大文字の OEM のバイトにし、8 バイトまでの名前と、点と 3 バイトまでの
//! 拡張子なら使える。空の名前と `.`・`..` も使える。名前と拡張子の終わりの空白、二つ目の点、OEM に無い文字と [`OEM_UPPER`] に無い記号は使えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Kernel32;
use super::folders::Chars;
use super::lookup::read_units;
use super::names::NamePage;

/// 8.3 の名前を調べる関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CheckNameLegalDOS8Dot3A", check_name_legal_a),
    api!(Kernel32, "CheckNameLegalDOS8Dot3W", check_name_legal_w),
];

include!(concat!(env!("OUT_DIR"), "/oem_upper_table.rs"));

/// 8.3 の名前の最大の長さ。
const NAME_LIMIT: usize = 12;
/// 空白と点。
const SPACE: u8 = b' ';
const DOT: u8 = b'.';

/// OEM のバイトの名前 `name` が 8.3 の形か。
///
/// # 契約
/// - 後: 空・`.`・`..` か、8 バイトまでの空でない名前だけか、それに点と 3 バイトまでの空でない拡張子が続き、点は一つまでで、名前も拡張子も空白で終わらなければ真 @kani(dos_name_shapes) @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn dos_shaped(name: &[u8]) -> bool {
    if name.is_empty() || name == [DOT] || name == [DOT, DOT] {
        return true;
    }
    let (mut base, mut extension, mut last) = (0_usize, None, SPACE);
    for &byte in name {
        if byte == DOT {
            if last == SPACE || extension.is_some() {
                return false;
            }
            extension = Some(0_usize);
        } else {
            match extension.as_mut() {
                Some(count) => *count = count.saturating_add(1),
                None => base = base.saturating_add(1),
            }
        }
        last = byte;
    }
    last != SPACE && last != DOT && base <= 8 && extension.is_none_or(|count| count <= 3)
}

/// 単位 `unit` の大文字の OEM のバイト。
///
/// # 契約
/// - 拒む: 名前に使えない文字は `None`
/// - 後: 空白と点はそのまま、他は [`OEM_UPPER`] のバイト @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
fn oem_upper(unit: u16) -> Option<u8> {
    if unit == u16::from(SPACE) {
        return Some(SPACE);
    }
    let index = OEM_UPPER.binary_search_by_key(&unit, |(known, _)| *known).ok()?;
    OEM_UPPER.get(index).map(|(_, byte)| *byte)
}

/// 名前 `name` の、大文字の OEM のバイト。
///
/// # 契約
/// - 拒む: 932 の設定で ASCII の外の文字を含む名前は `Err`
/// - 後: 8.3 の名前なら大文字の OEM のバイト、使えない名前は `None` @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[u16], CodePage) -> Result<Option<Vec<u8>>, Kernel32Case>)]
fn oem_name(name: &[u16], code_page: CodePage) -> Result<Option<Vec<u8>>, Kernel32Case> {
    if code_page == CodePage::Japanese && name.iter().any(|unit| *unit >= 0x80) {
        return Err(Kernel32Case::NonAsciiName);
    }
    if name.len() > NAME_LIMIT {
        return Ok(None);
    }
    let bytes: Option<Vec<u8>> = name.iter().map(|unit| oem_upper(*unit)).collect();
    Ok(bytes.filter(|bytes| dos_shaped(bytes)))
}

/// 二つの関数の引数 (名前・OEM の入れ物・その大きさ・空白を含むかの出力・使えるかの出力)。
type Asked = (u32, u32, u32, u32, u32);

/// 二つの関数の手順。
///
/// # 契約
/// - 拒む: [`read_units`] と [`oem_name`] の拒むものは `Unsupported`。読み書きできなければアクセス違反の返事
/// - 後: 名前か使えるかの番地が NULL、NULL の入れ物に大きさがあれば FALSE と ERROR_INVALID_PARAMETER、使える名前と終わりの 0 が入れ物に収まらなければ何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER。他は TRUE で、使える名前なら NULL でない出力に OEM の名前と空白を含むかを書いてから使えるかに 1、使えなければ 0 だけを書く (最後のエラーは変えない) @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Asked) -> Result<Reply, End>)]
fn check_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, oem, size, spaces, legal): Asked) -> Result<Reply, End> {
    if name == 0 || legal == 0 || (oem == 0 && size != 0) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let code_page = ctx.core().code_page;
    let name = match read_units(ctx, api, chars, NamePage::ansi(code_page), name)? {
        Ok(name) => name.unwrap_or_default(),
        Err(reply) => return Ok(reply),
    };
    let found = oem_name(&name, code_page).map_err(|case| unsupported(api, case))?;
    if let Some(bytes) = &found {
        let spaced = u32::from(bytes.contains(&SPACE)).to_le_bytes();
        let mut text = bytes.clone();
        text.push(0);
        if oem != 0 && crate::guest::host_len(size) < text.len() {
            return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
        }
        for (at, value) in [(oem, text.as_slice()), (spaces, spaced.as_slice())] {
            if at != 0 && let Err(reply) = ctx.write_or_raise(Va::new(at), value)? {
                return Ok(reply);
            }
        }
    }
    let answer = u32::from(found.is_some()).to_le_bytes();
    Ok(ctx.write_or_raise(Va::new(legal), &answer)?.err().unwrap_or(Reply::Return(TRUE)))
}

/// `CheckNameLegalDOS8Dot3A(名前, OEM の入れ物, 大きさ, 空白を含むか, 使えるか)`。
///
/// # 契約
/// - 拒む: [`check_name`] の拒むもの
/// - 後: [`check_name`] の答え @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn check_name_legal_a(ctx: &mut Ctx<'_, '_, Kernel32>, asked: Asked) -> Result<Reply, End> {
    check_name(ctx, "CheckNameLegalDOS8Dot3A", Chars::Ansi, asked)
}

/// `CheckNameLegalDOS8Dot3W(名前, OEM の入れ物, 大きさ, 空白を含むか, 使えるか)`。
///
/// # 契約
/// - 拒む: [`check_name`] の拒むもの
/// - 後: [`check_name`] の答え @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn check_name_legal_w(ctx: &mut Ctx<'_, '_, Kernel32>, asked: Asked) -> Result<Reply, End> {
    check_name(ctx, "CheckNameLegalDOS8Dot3W", Chars::Wide, asked)
}
