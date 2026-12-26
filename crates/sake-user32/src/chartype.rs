//! 文字の種類 (IsCharAlphaA・IsCharAlphaW・IsCharAlphaNumericA・W、IsCharUpperA・W、IsCharLowerA・W)。
//!
//! Windows 実機 (guest/chartype.golden は 1252、guest/chartype.ja-golden は日本語版の 932) で測った規則:
//! - 種類は CT_CTYPE1 の印 (C1_ALPHA・C1_DIGIT・C1_UPPER・C1_LOWER) と同じ。仮名 (CT_CTYPE3 の C3_KATAKANA・C3_HIRAGANA) だけは
//!   C1_ALPHA があっても英字と数えない。
//! - A は下位のバイトを ANSI コードページの一バイトの文字に読んで引く。932 の先頭のバイトはどれでもない (932 で真になるのは
//!   ASCII だけ)。W は下位の語を引く。
//! - 答えは 0 か 1 で、最後のエラーは変えない。

use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE};
use sake::win::ctx::Ctx;
use sake::win::kernel32::ctype::{C3_HIRAGANA, C3_KATAKANA, ctype1, ctype3};
use crate::User;
use crate::bytemap::ansi_unit;

/// 文字の種類の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "IsCharAlphaA", is_char_alpha_a, crate::frame::FirstUse::CALLED),
    row!(User32, "IsCharAlphaW", is_char_alpha_w, crate::frame::FirstUse::CALLED),
    row!(User32, "IsCharAlphaNumericA", is_char_alpha_numeric_a, crate::frame::FirstUse::CALLED),
    row!(User32, "IsCharAlphaNumericW", is_char_alpha_numeric_w, crate::frame::FirstUse::CALLED),
    row!(User32, "IsCharUpperW", is_char_upper_w, crate::frame::FirstUse::CALLED),
    row!(User32, "IsCharLowerW", is_char_lower_w, crate::frame::FirstUse::CALLED),
    row!(User32, "IsCharUpperA", is_char_upper_a, crate::frame::FirstUse::CALLED),
    row!(User32, "IsCharLowerA", is_char_lower_a, crate::frame::FirstUse::CALLED),
];

/// CT_CTYPE1 の C1_UPPER。
const C1_UPPER: u16 = 0x1;
/// CT_CTYPE1 の C1_LOWER。
const C1_LOWER: u16 = 0x2;
/// CT_CTYPE1 の C1_DIGIT。
const C1_DIGIT: u16 = 0x4;
/// CT_CTYPE1 の C1_ALPHA。
const C1_ALPHA: u16 = 0x100;

/// CT_CTYPE1 の印 `kind` と CT_CTYPE3 の印 `script` の字に、印 `wanted` のどれかがあるか。
///
/// # 契約
/// - 後: どれかがあれば真。仮名の C1_ALPHA は無いものとする @kani(user_char_kinds)
///
/// 篩型で絞らない: 印はどの値でも (ビットを比べるだけ)
pub(super) const fn counts(kind: u16, script: u16, wanted: u16) -> bool {
    let kana = script & (C3_KATAKANA | C3_HIRAGANA) != 0;
    let kind = if kana { kind & !C1_ALPHA } else { kind };
    kind & wanted != 0
}

/// 単位 `unit` に、CT_CTYPE1 の印 `wanted` のどれかがあるか (仮名は英字と数えない)。
///
/// # 契約
/// - 後: CT_CTYPE1 の印のどれかがあれば真。仮名の C1_ALPHA は印と数えない @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
fn is_kind(unit: u16, wanted: u16) -> bool {
    counts(ctype1(unit), ctype3(unit), wanted)
}

/// 真偽の答え。
const fn answer(yes: bool) -> Reply {
    Reply::Return(if yes { TRUE } else { FALSE })
}

/// A の引数の種類。
///
/// # 契約
/// - 後: 下位のバイトを `pages` の一バイトの文字に読んで [`is_kind`]。先頭のバイトか文字の無いバイトなら FALSE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn byte_kind(pages: CodePage, text: u32, wanted: u16) -> Reply {
    let [byte, ..] = text.to_le_bytes();
    answer(ansi_unit(pages, byte).is_some_and(|unit| is_kind(unit, wanted)))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位の語が英字 (仮名を除く) なら TRUE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_alpha_w(_: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(unit_kind(text.get(), C1_ALPHA))
}

/// W の引数の種類。
///
/// # 契約
/// - 後: 下位の語の字で [`is_kind`] @test(sake::guests dlgtextw::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn unit_kind(text: u32, wanted: u16) -> Reply {
    let [low, high, ..] = text.to_le_bytes();
    answer(is_kind(u16::from_le_bytes([low, high]), wanted))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位のバイトの文字が英字なら TRUE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_alpha_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(byte_kind(ctx.core().code_page, text.get(), C1_ALPHA))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位のバイトの文字が英字か数字なら TRUE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_alpha_numeric_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(byte_kind(ctx.core().code_page, text.get(), C1_ALPHA | C1_DIGIT))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位のバイトの文字が大文字なら TRUE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_upper_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(byte_kind(ctx.core().code_page, text.get(), C1_UPPER))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位のバイトの文字が小文字なら TRUE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_lower_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(byte_kind(ctx.core().code_page, text.get(), C1_LOWER))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位の語が英字か数字なら TRUE @test(sake::guests dlgtextw::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_alpha_numeric_w(_: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(unit_kind(text.get(), C1_ALPHA | C1_DIGIT))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位の語が大文字なら TRUE @test(sake::guests dlgtextw::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_upper_w(_: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(unit_kind(text.get(), C1_UPPER))
}

/// # 契約
/// - 拒む: なし
/// - 後: 下位の語が小文字なら TRUE @test(sake::guests dlgtextw::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn is_char_lower_w(_: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    Ok(unit_kind(text.get(), C1_LOWER))
}
