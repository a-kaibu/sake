//! user32 のバイトごとの写し: OemToCharA・CharToOemA・OemToCharBuffA・CharToOemBuffA (OEM と ANSI の文字の変換) と
//! CharLowerA・CharLowerBuffA・CharLowerW・CharLowerBuffW (小文字への写し)、CharUpperA・CharUpperBuffA・CharUpperW・
//! CharUpperBuffW (大文字への写し)。大文字は小文字と同じ形で LCMAP_UPPERCASE の写し (guest/charupper.golden・charupper.ja-golden)。
//!
//! Windows 実機 (CI は OEM 437・ANSI 1252) で測った規則:
//! - OEM と ANSI (guest/oemchar.golden): バイトごとの写しで、表 (`OEM_TO_CHAR`・`CHAR_TO_OEM`) は golden から build.rs が
//!   作る (build/oem.rs)。OemToCharA・CharToOemA は元の終わりの 0 まで写し (0 も書く)、TRUE を返す。同じ場所へも写せる。
//!   元か先 (か両方) が NULL なら FALSE。元の一つ後ろへ写すと、Windows は 1 バイトずつ写しながら元の終わりの 0 を探すので、
//!   写した文字が元を伸ばし続けて access violation で止まる。sake はこの例外を作らないので、先が元の中 (元より後ろ) を
//!   指せば `Unsupported`。Buff の形はちょうど長さのバイトを写す (終わりの 0 の後ろも写す)。長さ 0 は何も書かずに TRUE。
//! - 小文字 (guest/charlower.golden): CharLowerA の一バイトの写しは、ANSI のバイトを UTF-16 の文字へ読み、LCMapStringW の
//!   LCMAP_LOWERCASE の写し (guest/casemap.golden) で小文字にし、ANSI のバイトへ戻したもの (1252 の 256 バイトの全てで
//!   実機と同じ)。上位の語が 0 の引数は一つの文字で、写した文字を返す (NULL は 0)。他は終わりの 0 まで同じ場所で写し、
//!   元のポインタを返す。CharLowerBuffA はちょうど長さのバイト (終わりの 0 の後ろも) を写して長さを返す (NULL と長さ 0
//!   は 0)。CharLowerW は LCMapStringW の LCMAP_LOWERCASE と全ての単位で同じ。
//!   CharLowerBuffW・CharUpperBuffW はちょうど長さの単位 (終わりの 0 の後ろも) を同じ写しで写して長さを返す (guest/chartype.golden)。
//! - どれも最後のエラーは変えない。
//!
//! 日本語版 Windows 実機 (OEM と ANSI がどちらも 932、guest/oemchar.ja-golden・guest/charlower.ja-golden):
//! - OEM と ANSI は同じコードページなので、どのバイトもそのまま写す (先頭のバイトも文字の無いバイトも)。
//! - CharLowerA の一つの文字は、932 の表で一つの文字に読めればその小文字 (一バイトに戻せるとき)、先頭のバイトは
//!   そのまま。0x80 以上の一バイトの文字には小文字が無いので、変わるのは ASCII だけ。
//! - CharLowerA・CharLowerBuffA (と Upper) の文字列は、終わりの 0 も含めて 932 の列として読み (変換できない組と終わりの
//!   先頭のバイトは U+30FB。先頭のバイトと終わりの 0 も一つの組で U+30FB)、小文字にして 932 へ戻し、元の長さ (終わりの
//!   0 を含む) で切る。`a` 82 0 は `A` 81 45 (終わりの 0 を上書きする)、1 バイトの文字列の先頭のバイトは 81 45 の前半の
//!   0x81 になる (guest/charlower.ja-golden・charupper.ja-golden の str.lead_end と as)。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use crate::win::kernel32::codepage::cp932::{self, Encoded, Invalid};
use crate::win::kernel32::codepage::{CP932_INFO, Length, encode_into, read_bytes, read_units, western, western_unit};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::kernel32::ctype::{lower, upper};
use crate::win::Reply;
#[cfg(any(test, kani))]
use crate::win::user32::charstep::{is_lead, next_width, page_leads};

/// バイトごとの写しの関数。
pub static APIS: [Api; 12] = [
    api!(User32, "OemToCharA", oem_to_char_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharToOemA", char_to_oem_a),
    api!(User32, "OemToCharBuffA", oem_to_char_buff_a),
    api!(User32, "CharToOemBuffA", char_to_oem_buff_a),
    api!(User32, "CharLowerA", char_lower_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharLowerBuffA", char_lower_buff_a),
    api!(User32, "CharLowerBuffW", char_lower_buff_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharLowerW", char_lower_w),
    api!(User32, "CharUpperA", char_upper_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharUpperBuffA", char_upper_buff_a),
    api!(User32, "CharUpperBuffW", char_upper_buff_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharUpperW", char_upper_w),
];

include!(concat!(env!("OUT_DIR"), "/oem_table.rs"));

/// 一バイトの写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mapping {
    /// OEM から ANSI (OemToChar*)。
    ToChar,
    /// ANSI から OEM (CharToOem*)。
    ToOem,
    /// ANSI の小文字か大文字 (CharLower*・CharUpper*)。
    Letter(Letter),
}

/// 小文字か大文字か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Letter {
    /// LCMAP_LOWERCASE (CharLower*)。
    Lower,
    /// LCMAP_UPPERCASE (CharUpper*)。
    Upper,
}

impl Letter {
    /// UTF-16 の一つの単位の写し。
    ///
    /// # 契約
    /// - 後: 小文字は LCMAP_LOWERCASE、大文字は LCMAP_UPPERCASE の写し @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests charupper::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 字はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Self, u16) -> u16)]
    pub(super) fn apply(self, unit: u16) -> u16 {
        match self {
            Self::Lower => lower(unit),
            Self::Upper => upper(unit),
        }
    }
}

/// 日本語の設定の、932 の一バイトの文字。
///
/// # 契約
/// - 拒む: 932 の先頭のバイトか文字の無いバイトなら `None`
/// - 後: 測った 932 の表の文字 @test(the_charlower_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u8) -> Option<u16>)]
fn japanese_unit(byte: u8) -> Option<u16> {
    if cp932::is_lead(byte) {
        return None;
    }
    let (unit, _) = cp932::decode_one(byte, &[], Invalid::Fail).ok()?;
    Some(unit)
}

/// ANSI コードページの一バイトの文字。
///
/// # 契約
/// - 拒む: 日本語の設定で、932 の先頭のバイトか文字の無いバイトなら `None`
/// - 後: 1252 か 932 の表の文字 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(CodePage, u8) -> Option<u16>)]
pub(super) fn ansi_unit(pages: CodePage, byte: u8) -> Option<u16> {
    match pages {
        CodePage::Western => Some(western_unit(byte)),
        CodePage::Japanese => japanese_unit(byte),
    }
}

/// 日本語の設定の、文字の 932 の一バイト。
///
/// # 契約
/// - 拒む: 932 の一バイトで表せない文字なら `None`
/// - 後: 測った 932 の表のバイト @test(the_charlower_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
fn japanese_byte(unit: u16) -> Option<u8> {
    match cp932::encode(unit, false) {
        Encoded::One(byte) => Some(byte),
        Encoded::Two(_, _) | Encoded::Default => None,
    }
}

/// ANSI のバイトの小文字か大文字 (CharLowerA・CharUpperA の一つの文字)。
///
/// # 契約
/// - 拒む: 日本語の設定で、写した文字が一バイトで表せなければ `None`
/// - 後: バイトを文字へ読み、LCMAP_LOWERCASE か LCMAP_UPPERCASE で写し、変わればバイトへ戻したもの (変わらなければ元のバイト)。西欧の設定で写した文字が 1252 に無ければ元のバイト (µ の大文字 U+039C、guest/charupper.golden の a1.0x000000b0)。日本語の設定の先頭のバイトは元のバイト @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests charlower_matches_japanese_windows) @test(sake::guests charupper_matches_japanese_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(CodePage, Letter, u8) -> Option<u8>)]
pub(super) fn letter_byte(pages: CodePage, letter: Letter, byte: u8) -> Option<u8> {
    let Some(unit) = ansi_unit(pages, byte) else { return Some(byte) };
    let mapped = letter.apply(unit);
    if mapped == unit {
        return Some(byte);
    }
    match pages {
        CodePage::Western => Some(western(mapped).unwrap_or(byte)),
        CodePage::Japanese => japanese_byte(mapped),
    }
}

/// 一バイトの写し。
///
/// # 契約
/// - 拒む: 小文字が一バイトで表せなければ `None`
/// - 後: 西欧の設定の OEM は実機の表の値。日本語の設定の OEM はそのままのバイト。小文字と大文字は `letter_byte` @test(the_oemchar_scenario_translated_matches_windows) @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests oemchar_matches_japanese_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(CodePage, Mapping, u8) -> Option<u8>)]
pub(super) fn map(pages: CodePage, mapping: Mapping, byte: u8) -> Option<u8> {
    let table = match (mapping, pages) {
        (Mapping::Letter(letter), _) => return letter_byte(pages, letter, byte),
        (Mapping::ToChar | Mapping::ToOem, CodePage::Japanese) => return Some(byte),
        (Mapping::ToChar, CodePage::Western) => &OEM_TO_CHAR,
        (Mapping::ToOem, CodePage::Western) => &CHAR_TO_OEM,
    };
    table.get(usize::from(byte)).copied()
}

/// 先が元の中 (元より後ろ) を指すか (Windows は 1 バイトずつ写すので、写した文字を元として読み直す)。
///
/// # 契約
/// - 後: `from` < `to` < `from` + `len` なら真
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, usize, u32) -> bool)]
fn reads_back(from: u32, len: usize, to: u32) -> bool {
    let end = u64::from(from).saturating_add(u64::try_from(len).unwrap_or(u64::MAX));
    from < to && u64::from(to) < end
}

/// 元の `span` のバイトを写して先へ書く (NULL は呼ぶ側で調べてある)。
///
/// # 契約
/// - 前: `from` と `to` は NULL でない @caller
/// - 拒む: 読めない・書けないメモリ、元の中の後ろの先、写せないバイトは `Unsupported`
/// - 後: 先へ写したバイト (終わりの 0 まで読むなら 0 も) @test(the_oemchar_scenario_translated_matches_windows) @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, Mapping, Length, &mut Ctx<User>, [u32; 2]) -> Result<(), End>)]
fn rewrite(api: &'static str, mapping: Mapping, span: Length, ctx: &mut Ctx<'_, '_, User>, [from, to]: [u32; 2]) -> Result<(), End> {
    let Some(bytes) = read_bytes(ctx.process(), ctx.env(), from, span)? else {
        return Err(unsupported(api, User32Case::UnreadableWritableMemory));
    };
    if reads_back(from, bytes.len(), to) {
        return Err(unsupported(api, User32Case::DestInsideSourceTail));
    }
    let mapped = if let (Mapping::Letter(letter), CodePage::Japanese) = (mapping, ctx.core().code_page) {
        japanese_letters(&bytes, letter)
    } else {
        let mut mapped = Vec::with_capacity(bytes.len());
        for byte in &bytes {
            match map(ctx.core().code_page, mapping, *byte) {
                Some(byte) => mapped.push(byte),
                None => return Err(unsupported(api, User32Case::Cp932DoubleByteOrUnmapped)),
            }
        }
        mapped
    };
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(to), &mapped).or_fault()?.is_err() {
        return Err(unsupported(api, User32Case::UnreadableWritableMemory));
    }
    Ok(())
}

/// 日本語の設定の、932 の文字列の小文字か大文字 (終わりの 0 も列の一つの文字として読む)。
///
/// # 契約
/// - 後: 終わりの 0 も含めて 932 の列として読み (変換できない組は U+30FB、先頭のバイトと終わりの 0 も一つの組)、`letter` で写して 932 へ戻し (似た文字への置き換えあり)、元の長さで切ったバイト @test(sake::guests charlower_matches_japanese_windows) @test(sake::guests charupper_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Letter) -> Vec<u8>)]
fn japanese_letters(bytes: &[u8], letter: Letter) -> Vec<u8> {
    let units: Vec<u16> = cp932::decode(bytes, Invalid::Replace).unwrap_or_default().into_iter().map(|unit| letter.apply(unit)).collect();
    let [default, _] = CP932_INFO.default_char;
    let mut out = encode_into(&units, CodePage::Japanese, true, default, None).bytes;
    out.truncate(bytes.len());
    out
}

/// OemToCharA と CharToOemA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, Mapping, &mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
fn convert(api: &'static str, mapping: Mapping, ctx: &mut Ctx<'_, '_, User>, [from, to]: [u32; 2]) -> Result<Reply, End> {
    if from == 0 || to == 0 {
        return Ok(Reply::Return(FALSE));
    }
    rewrite(api, mapping, Length::Terminated, ctx, [from, to])?;
    Ok(Reply::Return(TRUE))
}

/// OemToCharBuffA と CharToOemBuffA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, Mapping, &mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn convert_buff(api: &'static str, mapping: Mapping, ctx: &mut Ctx<'_, '_, User>, [from, to, length]: [u32; 3]) -> Result<Reply, End> {
    if from == 0 || to == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNullSourceOrDest));
    }
    rewrite(api, mapping, Length::Counted(length), ctx, [from, to])?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の OemToCharA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
fn oem_to_char_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    convert("OemToCharA", Mapping::ToChar, ctx, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharToOemA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 2]) -> Result<Reply, End>)]
fn char_to_oem_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 2]) -> Result<Reply, End> {
    convert("CharToOemA", Mapping::ToOem, ctx, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の OemToCharBuffA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn oem_to_char_buff_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    convert_buff("OemToCharBuffA", Mapping::ToChar, ctx, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharToOemBuffA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 3]) -> Result<Reply, End>)]
fn char_to_oem_buff_a(ctx: &mut Ctx<'_, '_, User>, args: [u32; 3]) -> Result<Reply, End> {
    convert_buff("CharToOemBuffA", Mapping::ToOem, ctx, args)
}

/// 上位の語が 0 の引数 (一つの文字) の、下位の語。
///
/// # 契約
/// - 拒む: 上位の語が 0 でなければ `None`
/// - 後: 下位の語
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Option<u16>)]
fn single(arg: u32) -> Option<u16> {
    u16::try_from(arg).ok()
}

/// CharLowerA と CharUpperA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerA・CharUpperA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests charupper_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, Letter, &mut Ctx<User>, u32) -> Result<Reply, End>)]
fn letters_a(api: &'static str, letter: Letter, ctx: &mut Ctx<'_, '_, User>, text: u32) -> Result<Reply, End> {
    if let Some(unit) = single(text) {
        let Ok(byte) = u8::try_from(unit) else {
            return Err(unsupported(api, User32Case::UnmeasuredWideChar));
        };
        let Some(mapped) = letter_byte(ctx.core().code_page, letter, byte) else {
            return Err(unsupported(api, User32Case::Cp932DoubleByteOrUnmapped));
        };
        return Ok(Reply::Return(u32::from(mapped)));
    }
    rewrite(api, Mapping::Letter(letter), Length::Terminated, ctx, [text, text])?;
    Ok(Reply::Return(text))
}

/// CharLowerBuffA と CharUpperBuffA。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerBuffA・CharUpperBuffA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests charupper_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, Letter, &mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn letters_buff_a(api: &'static str, letter: Letter, ctx: &mut Ctx<'_, '_, User>, (text, length): (u32, u32)) -> Result<Reply, End> {
    if length == 0 {
        return Ok(Reply::Return(0));
    }
    if text == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNullNonzeroLength));
    }
    rewrite(api, Mapping::Letter(letter), Length::Counted(length), ctx, [text, text])?;
    Ok(Reply::Return(length))
}

/// CharLowerW と CharUpperW。
///
/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerW・CharUpperW と同じ答えと中身 (LCMapStringW と全ての単位で同じ) @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests charupper_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した単位を書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, Letter, &mut Ctx<User>, u32) -> Result<Reply, End>)]
fn letters_w(api: &'static str, letter: Letter, ctx: &mut Ctx<'_, '_, User>, text: u32) -> Result<Reply, End> {
    if let Some(unit) = single(text) {
        return Ok(Reply::Return(u32::from(letter.apply(unit))));
    }
    rewrite_units(api, letter, Length::Terminated, ctx, text)?;
    Ok(Reply::Return(text))
}

/// 単位の列 `span` を同じ場所で写す。
///
/// # 契約
/// - 拒む: 読めないか書けないメモリは `Unsupported`
/// - 後: `text` からの単位を `letter` で写したもの @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests chartype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した単位を書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, Letter, Length, &mut Ctx<User>, u32) -> Result<(), End>)]
fn rewrite_units(api: &'static str, letter: Letter, span: Length, ctx: &mut Ctx<'_, '_, User>, text: u32) -> Result<(), End> {
    let Some(units) = read_units(ctx.process(), ctx.env(), text, span)? else {
        return Err(unsupported(api, User32Case::UnreadableWritableMemory));
    };
    let data: Vec<u8> = units.iter().flat_map(|unit| letter.apply(*unit).to_le_bytes()).collect();
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(text), &data).or_fault()?.is_err() {
        return Err(unsupported(api, User32Case::UnreadableWritableMemory));
    }
    Ok(())
}

/// CharLowerBuffW と CharUpperBuffW。
///
/// # 契約
/// - 拒む: 長さのある NULL、読めないか書けないメモリは `Unsupported`
/// - 後: ちょうど長さの単位 (終わりの 0 の後ろも) を写して長さを返す。長さ 0 は何もせずに 0 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した単位を書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, Letter, &mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn letters_buff_w(api: &'static str, letter: Letter, ctx: &mut Ctx<'_, '_, User>, (text, length): (u32, u32)) -> Result<Reply, End> {
    if length == 0 {
        return Ok(Reply::Return(0));
    }
    if text == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNullNonzeroLength));
    }
    rewrite_units(api, letter, Length::Counted(length), ctx, text)?;
    Ok(Reply::Return(length))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_lower_a(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    letters_a("CharLowerA", Letter::Lower, ctx, text)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerBuffA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_lower_buff_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    letters_buff_a("CharLowerBuffA", Letter::Lower, ctx, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerW と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_lower_w(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    letters_w("CharLowerW", Letter::Lower, ctx, text)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharUpperA と同じ答えと中身 @test(sake::guests charupper::the_default_host_matches_windows) @test(sake::guests charupper_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_upper_a(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    letters_a("CharUpperA", Letter::Upper, ctx, text)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharUpperBuffA と同じ答えと中身 @test(sake::guests charupper::the_default_host_matches_windows) @test(sake::guests charupper_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_upper_buff_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    letters_buff_a("CharUpperBuffA", Letter::Upper, ctx, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharUpperW と同じ答えと中身 @test(sake::guests charupper::the_default_host_matches_windows) @test(sake::guests charupper_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_upper_w(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    letters_w("CharUpperW", Letter::Upper, ctx, text)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerBuffW と同じ答えと中身 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_lower_buff_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    letters_buff_w("CharLowerBuffW", Letter::Lower, ctx, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharUpperBuffW と同じ答えと中身 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したものを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_upper_buff_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    letters_buff_w("CharUpperBuffW", Letter::Upper, ctx, args)
}

/// 日本語の設定の一バイトの写しの性質: OEM と ANSI はそのまま、CharLowerA の一つの文字は ASCII の大文字だけを小文字に、
/// CharNextA は 932 の先頭のバイトと 0 でない次のバイトのときだけ 2 つ進む (日本語版 Windows 実機)。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(japanese_oem_and_ansi_bytes_stay)
///
/// 篩型で絞らない: バイトはどの値でも (表を引いて比べるだけ)
#[cfg(any(test, kani))]
#[flux_rs::spec(fn(Mapping, u8, u8))]
pub(super) fn japanese_byte_maps_hold(mapping: Mapping, first: u8, second: u8) {
    // 写し方ごとに表を引くと、証明の式に同じ表が何度も載る (Kani が 6.9 GB 使った)。写し方も引数にして一度だけ引く。
    let wanted = match mapping {
        Mapping::Letter(letter) if first.is_ascii() => u8::try_from(letter.apply(u16::from(first))).ok(),
        Mapping::ToChar | Mapping::ToOem | Mapping::Letter(_) => Some(first),
    };
    assert_eq!(map(CodePage::Japanese, mapping, first), wanted);
    let step = match first {
        0 => 0,
        _ if cp932::is_lead(first) && second != 0 => 2,
        _ => 1,
    };
    let leads = page_leads(0, CodePage::Japanese).unwrap_or(&[]);
    assert_eq!(next_width(first, is_lead(leads, first), second), step);
}

#[cfg(test)]
mod tests {
    use super::{Letter, Mapping};

    /// 日本語の設定の一バイトの写しは、日本語版 Windows 実機 (guest/oemchar.ja-golden・guest/charlower.ja-golden) と同じ
    /// (Kani の `user_japanese_byte_maps` と同じ性質を、全てのバイトで確かめる)。
    #[test]
    fn japanese_oem_and_ansi_bytes_stay() {
        for first in 0..=u8::MAX {
            for mapping in [Mapping::ToChar, Mapping::ToOem, Mapping::Letter(Letter::Lower), Mapping::Letter(Letter::Upper)] {
                for second in [0, 0x40, first] {
                    super::japanese_byte_maps_hold(mapping, first, second);
                }
            }
        }
    }
}
