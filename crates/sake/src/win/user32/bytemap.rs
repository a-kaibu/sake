//! user32 のバイトごとの写し: OemToCharA・CharToOemA・OemToCharBuffA・CharToOemBuffA (OEM と ANSI の文字の変換) と
//! CharLowerA・CharLowerBuffA・CharLowerW (小文字への写し)、CharNextA (次の文字)。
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
//! - CharNextA (guest/charlower.golden): 終わりの 0 ならその位置、他は一つ後ろ (1252 には先頭のバイトが無い)。
//! - どれも最後のエラーは変えない。
//!
//! 日本語版 Windows 実機 (OEM と ANSI がどちらも 932、guest/oemchar.ja-golden・guest/charlower.ja-golden):
//! - OEM と ANSI は同じコードページなので、どのバイトもそのまま写す (先頭のバイトも文字の無いバイトも)。
//! - CharLowerA の一つの文字は、932 の表で一つの文字に読めればその小文字 (一バイトに戻せるとき)、先頭のバイトは
//!   そのまま。0x80 以上の一バイトの文字には小文字が無いので、変わるのは ASCII だけ。
//! - CharLowerA・CharLowerBuffA の文字列は、932 の列として読み (変換できない組と終わりの先頭のバイトは U+30FB)、
//!   小文字にして 932 へ戻し、元の長さで切る (1 バイトの文字列の先頭のバイトは 0x81、U+30FB の 81 45 の前半)。
//! - CharNextA は先頭のバイトと 0 でない次のバイトなら 2 つ後ろ、先頭のバイトの次が 0 なら 1 つ後ろ。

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
use crate::win::kernel32::ctype::lower;
use crate::win::Reply;

/// バイトごとの写しの関数。
pub static APIS: [Api; 8] = [
    api!(User32, "OemToCharA", oem_to_char_a),
    api!(User32, "CharToOemA", char_to_oem_a),
    api!(User32, "OemToCharBuffA", oem_to_char_buff_a),
    api!(User32, "CharToOemBuffA", char_to_oem_buff_a),
    api!(User32, "CharLowerA", char_lower_a),
    api!(User32, "CharLowerBuffA", char_lower_buff_a),
    api!(User32, "CharLowerW", char_lower_w),
    api!(User32, "CharNextA", char_next_a),
];

include!(concat!(env!("OUT_DIR"), "/oem_table.rs"));

/// 一バイトの写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mapping {
    /// OEM から ANSI (OemToChar*)。
    ToChar,
    /// ANSI から OEM (CharToOem*)。
    ToOem,
    /// ANSI の小文字 (CharLower*)。
    Lower,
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

/// ANSI のバイトの小文字 (CharLowerA の一つの文字)。
///
/// # 契約
/// - 拒む: 小文字が一バイトで表せなければ `None`
/// - 後: バイトを文字へ読み、LCMAP_LOWERCASE で写し、変わればバイトへ戻したもの (変わらなければ元のバイト)。日本語の設定の先頭のバイトは元のバイト @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests charlower_matches_japanese_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(CodePage, u8) -> Option<u8>)]
pub(super) fn lower_byte(pages: CodePage, byte: u8) -> Option<u8> {
    let unit = match pages {
        CodePage::Western => western_unit(byte),
        CodePage::Japanese => match japanese_unit(byte) {
            Some(unit) => unit,
            None => return Some(byte),
        },
    };
    let lowered = lower(unit);
    if lowered == unit {
        return Some(byte);
    }
    match pages {
        CodePage::Western => western(lowered),
        CodePage::Japanese => japanese_byte(lowered),
    }
}

/// 一バイトの写し。
///
/// # 契約
/// - 拒む: 小文字が一バイトで表せなければ `None`
/// - 後: 西欧の設定の OEM は実機の表の値。日本語の設定の OEM はそのままのバイト。小文字は `lower_byte` @test(the_oemchar_scenario_translated_matches_windows) @test(the_charlower_scenario_translated_matches_windows) @test(sake::guests oemchar_matches_japanese_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(CodePage, Mapping, u8) -> Option<u8>)]
pub(super) fn map(pages: CodePage, mapping: Mapping, byte: u8) -> Option<u8> {
    let table = match (mapping, pages) {
        (Mapping::Lower, _) => return lower_byte(pages, byte),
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
    let mapped = if mapping == Mapping::Lower && ctx.core().code_page == CodePage::Japanese {
        japanese_lower(&bytes)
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

/// 日本語の設定の、932 の文字列の小文字 (終わりの 0 があればその前まで写し、0 はそのまま)。
///
/// # 契約
/// - 後: 932 の列として読み (変換できない組は U+30FB)、LCMAP_LOWERCASE で写して 932 へ戻し (似た文字への置き換えあり)、元の長さで切ったバイト @test(sake::guests charlower_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
fn japanese_lower(bytes: &[u8]) -> Vec<u8> {
    let text = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    let units: Vec<u16> = cp932::decode(text, Invalid::Replace).unwrap_or_default().into_iter().map(lower).collect();
    let [default, _] = CP932_INFO.default_char;
    let mut out = encode_into(&units, true, default, None).bytes;
    out.truncate(text.len());
    out.extend_from_slice(bytes.get(text.len()..).unwrap_or_default());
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

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_lower_a(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CharLowerA";
    if let Some(unit) = single(text) {
        let Ok(byte) = u8::try_from(unit) else {
            return Err(unsupported(API, User32Case::UnmeasuredWideChar));
        };
        let Some(lowered) = lower_byte(ctx.core().code_page, byte) else {
            return Err(unsupported(API, User32Case::Cp932DoubleByteOrUnmapped));
        };
        return Ok(Reply::Return(u32::from(lowered)));
    }
    rewrite(API, Mapping::Lower, Length::Terminated, ctx, [text, text])?;
    Ok(Reply::Return(text))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerBuffA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写したバイトを書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_lower_buff_a(ctx: &mut Ctx<'_, '_, User>, (text, length): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CharLowerBuffA";
    if length == 0 {
        return Ok(Reply::Return(0));
    }
    if text == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredNullNonzeroLength));
    }
    rewrite(API, Mapping::Lower, Length::Counted(length), ctx, [text, text])?;
    Ok(Reply::Return(length))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerW と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した単位を書けなければ止める
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_lower_w(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CharLowerW";
    if let Some(unit) = single(text) {
        return Ok(Reply::Return(u32::from(lower(unit))));
    }
    let Some(units) = read_units(ctx.process(), ctx.env(), text, Length::Terminated)? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let data: Vec<u8> = units.iter().flat_map(|unit| lower(*unit).to_le_bytes()).collect();
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(text), &data).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    }
    Ok(Reply::Return(text))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharNextA と同じ答え @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_next_a(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CharNextA";
    if text == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredNull));
    }
    let Some(bytes) = read_bytes(ctx.process(), ctx.env(), text, Length::Counted(1))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let pages = ctx.core().code_page;
    let Some(first) = bytes.first().copied() else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    // 次のバイトは先頭のバイトのときだけ読む (終わりの 0 の後ろは読まない)。
    let second = if pages == CodePage::Japanese && cp932::is_lead(first) {
        let Some(next) = read_bytes(ctx.process(), ctx.env(), text.wrapping_add(1), Length::Counted(1))? else {
            return Err(unsupported(API, User32Case::UnreadableWritableMemory));
        };
        next.first().copied().ok_or(unsupported(API, User32Case::UnreadableWritableMemory))?
    } else {
        0
    };
    Ok(Reply::Return(text.wrapping_add(next_offset(pages, first, second))))
}

/// CharNextA が進むバイト数。
///
/// # 契約
/// - 後: 終わりの 0 なら 0。日本語の設定で 932 の先頭のバイトと 0 でない次のバイトなら 2。他は 1 @test(sake::guests charlower::the_default_host_matches_windows) @test(sake::guests charlower_matches_japanese_windows)
///
/// 篩型で絞らない: 字やバイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, u8, u8) -> u32)]
pub(super) fn next_offset(pages: CodePage, first: u8, second: u8) -> u32 {
    match (first, pages) {
        (0, _) => 0,
        (_, CodePage::Japanese) if cp932::is_lead(first) && second != 0 => 2,
        (_, CodePage::Western | CodePage::Japanese) => 1,
    }
}

/// 日本語の設定の一バイトの写しの性質: OEM と ANSI はそのまま、CharLowerA の一つの文字は ASCII の大文字だけを小文字に、
/// CharNextA は先頭のバイトと 0 でない次のバイトのときだけ 2 つ進む (日本語版 Windows 実機)。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(japanese_oem_and_ansi_bytes_stay)
///
/// 篩型で絞らない: バイトはどの値でも (表を引いて比べるだけ)
#[cfg(any(test, kani))]
#[flux_rs::spec(fn(u8, u8))]
pub(super) fn japanese_byte_maps_hold(first: u8, second: u8) {
    assert_eq!(map(CodePage::Japanese, Mapping::ToChar, first), Some(first));
    assert_eq!(map(CodePage::Japanese, Mapping::ToOem, first), Some(first));
    let lowered = if first.is_ascii() { u8::try_from(lower(u16::from(first))).ok() } else { Some(first) };
    assert_eq!(lower_byte(CodePage::Japanese, first), lowered);
    let step = match first {
        0 => 0,
        _ if cp932::is_lead(first) && second != 0 => 2,
        _ => 1,
    };
    assert_eq!(next_offset(CodePage::Japanese, first, second), step);
}

#[cfg(test)]
mod tests {

    /// 日本語の設定の一バイトの写しは、日本語版 Windows 実機 (guest/oemchar.ja-golden・guest/charlower.ja-golden) と同じ
    /// (Kani の `user_japanese_byte_maps` と同じ性質を、全てのバイトで確かめる)。
    #[test]
    fn japanese_oem_and_ansi_bytes_stay() {
        for first in 0..=u8::MAX {
            for second in [0, 0x40, first] {
                super::japanese_byte_maps_hold(first, second);
            }
        }
    }
}
