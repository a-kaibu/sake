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
//! 日本語の設定 (OEM と ANSI がどちらも 932) は実機で測っていないので、932 の一バイトの文字 (先頭のバイトでなく、
//! Windows 実機の 932 の表で文字のあるもの) だけを、測った 932 の表で文字へ読んでバイトへ戻して写す。二バイトの文字と
//! 文字の無いバイトは `Unsupported`。

use super::cp932::{self, Encoded, Invalid};
use super::{Length, read_units, western, western_unit};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::ctype::lower;
use crate::win::{Env, Reply, Windows};

/// バイトごとの写しの関数。
pub static APIS: [Api; 8] = [
    api!("user32", "OemToCharA", oem_to_char_a, 2),
    api!("user32", "CharToOemA", char_to_oem_a, 2),
    api!("user32", "OemToCharBuffA", oem_to_char_buff_a, 3),
    api!("user32", "CharToOemBuffA", char_to_oem_buff_a, 3),
    api!("user32", "CharLowerA", char_lower_a, 1),
    api!("user32", "CharLowerBuffA", char_lower_buff_a, 2),
    api!("user32", "CharLowerW", char_lower_w, 1),
    api!("user32", "CharNextA", char_next_a, 1),
];

include!(concat!(env!("OUT_DIR"), "/oem_table.rs"));

/// 一バイトの写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mapping {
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
/// - 前: なし
/// - 拒む: 932 の先頭のバイトか文字の無いバイトなら `None`
/// - 後: 測った 932 の表の文字 @test(the_charlower_scenario_translated_matches_windows)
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
/// - 前: なし
/// - 拒む: 932 の一バイトで表せない文字なら `None`
/// - 後: 測った 932 の表のバイト @test(the_charlower_scenario_translated_matches_windows)
fn japanese_byte(unit: u16) -> Option<u8> {
    match cp932::encode(unit, false) {
        Encoded::One(byte) => Some(byte),
        Encoded::Two(_, _) | Encoded::Default => None,
    }
}

/// ANSI のバイトの小文字。
///
/// # 契約
/// - 前: なし
/// - 拒む: 日本語の設定で、932 の一バイトの文字でないか、小文字が一バイトで表せなければ `None`
/// - 後: バイトを文字へ読み、LCMAP_LOWERCASE で写し、変わればバイトへ戻したもの (変わらなければ元のバイト) @test(the_charlower_scenario_translated_matches_windows)
fn lower_byte(pages: CodePage, byte: u8) -> Option<u8> {
    let unit = match pages {
        CodePage::Western => western_unit(byte),
        CodePage::Japanese => japanese_unit(byte)?,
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
/// - 前: なし
/// - 拒む: 日本語の設定で、932 の先頭のバイトか文字の無いバイトなら `None`
/// - 後: 西欧の設定の OEM は実機の表の値。日本語の設定の OEM は 932 の表で読んで戻したバイト。小文字は `lower_byte` @test(the_oemchar_scenario_translated_matches_windows) @test(the_charlower_scenario_translated_matches_windows)
fn map(pages: CodePage, mapping: Mapping, byte: u8) -> Option<u8> {
    let table = match (mapping, pages) {
        (Mapping::Lower, _) => return lower_byte(pages, byte),
        // 実機: 日本語の設定では OEM も ANSI も 932 で同じなので、写しは全部のバイトで恒等
        // (このマシンの oemchar 実測 — 0x00 から 0xff まで全部そのまま。二バイトの文字の先頭の
        // バイトも変わらない)。
        (Mapping::ToChar | Mapping::ToOem, CodePage::Japanese) => return Some(byte),
        (Mapping::ToChar, CodePage::Western) => &OEM_TO_CHAR,
        (Mapping::ToOem, CodePage::Western) => &CHAR_TO_OEM,
    };
    table.get(usize::from(byte)).copied()
}

/// 先が元の中 (元より後ろ) を指すか (Windows は 1 バイトずつ写すので、写した文字を元として読み直す)。
///
/// # 契約
/// - 前: なし
/// - 後: `from` < `to` < `from` + `len` なら真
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
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn rewrite(api: &'static str, mapping: Mapping, span: Length, win: &Windows, env: &mut Env<'_>, at: At, [from, to]: [u32; 2]) -> Result<Result<(), Reply>, End> {
    // 実機は読みも書きも検証しない — NULL・野性・読み取り専用のどれでも access violation
    // (membad プローブの clowerbuf/oem.*)。
    let bytes = match span {
        Length::Counted(count) => match crate::win::api::read_vec(win, env, at, from, crate::guest::host_len(count))? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(Err(reply)),
        },
        Length::Terminated => match crate::win::api::read_cstring(win, env, at, from)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(Err(reply)),
        },
    };
    if reads_back(from, bytes.len(), to) {
        // 実機は元の中の後ろの先でも 1 バイトずつ前へ写す — 写した文字が元を伸ばし続け、
        // 終わりの無い複写は触れないメモリで access violation に至る (bytemap.rs 頭の規則)。
        // 数えた長さなら写したばかりのバイトを読み直す繰り返しの模様になる。どちらも
        // バイトごとの複写で自然に再現できる。
        let mut offset = 0u32;
        loop {
            let index = crate::guest::host_len(offset);
            if index >= bytes.len() && matches!(span, Length::Counted(_)) {
                break;
            }
            let mut one = [0u8; 1];
            let byte = match env.mem(win.process, |mem| mem.read(Va::new(from.wrapping_add(offset)), &mut one))? {
                Ok(()) => one[0],
                Err(fault) => return Ok(Err(crate::win::Reply::Raise(crate::win::access_violation(at.eip, fault)))),
            };
            let mapped = match map(win.code_page, mapping, byte) {
                Some(mapped) => mapped,
                None => return Err(unsupported(api, "日本語の設定の、932 の二バイトの文字か文字の無いバイト")),
            };
            if let Err(fault) = env.mem(win.process, |mem| mem.write(Va::new(to.wrapping_add(offset)), &[mapped]))? {
                return Ok(Err(crate::win::Reply::Raise(crate::win::access_violation(at.eip, fault))));
            }
            // 終わりの 0 まで読む形は、写した 0 が複写を終わらせる (元を伸ばした分だけ先へ進む)
            if matches!(span, Length::Terminated) && byte == 0 {
                break;
            }
            offset = offset.wrapping_add(1);
        }
        return Ok(Ok(()));
    }
    let mut mapped = Vec::with_capacity(bytes.len());
    for byte in &bytes {
        match map(win.code_page, mapping, *byte) {
            Some(byte) => mapped.push(byte),
            None => return Err(unsupported(api, "日本語の設定の、932 の二バイトの文字か文字の無いバイト")),
        }
    }
    if let Err(reply) = crate::win::api::write_guest(win, env, at, to, &mapped)? {
        return Ok(Err(reply));
    }
    Ok(Ok(()))
}

/// OemToCharA と CharToOemA。
///
/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn convert(api: &'static str, mapping: Mapping, win: &Windows, env: &mut Env<'_>, at: At, [from, to]: [u32; 2]) -> Result<Reply, End> {
    if from == 0 || to == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if let Err(reply) = rewrite(api, mapping, Length::Terminated, win, env, at, [from, to])? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// OemToCharBuffA と CharToOemBuffA。
///
/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn convert_buff(api: &'static str, mapping: Mapping, win: &Windows, env: &mut Env<'_>, at: At, [from, to, length]: [u32; 3]) -> Result<Reply, End> {
    // 実機は NULL の元か先を FALSE で返し、野性は検証せず access violation (membad プローブの oemb.*)。
    if from == 0 || to == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if let Err(reply) = rewrite(api, mapping, Length::Counted(length), win, env, at, [from, to])? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の OemToCharA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn oem_to_char_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    convert("OemToCharA", Mapping::ToChar, win, env, at, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharToOemA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn char_to_oem_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 2]) -> Result<Reply, End> {
    convert("CharToOemA", Mapping::ToOem, win, env, at, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の OemToCharBuffA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn oem_to_char_buff_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    convert_buff("OemToCharBuffA", Mapping::ToChar, win, env, at, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharToOemBuffA と同じ答えと先の内容 @test(the_oemchar_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn char_to_oem_buff_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 3]) -> Result<Reply, End> {
    convert_buff("CharToOemBuffA", Mapping::ToOem, win, env, at, args)
}

/// 上位の語が 0 の引数 (一つの文字) の、下位の語。
///
/// # 契約
/// - 前: なし
/// - 拒む: 上位の語が 0 でなければ `None`
/// - 後: 下位の語
fn single(arg: u32) -> Option<u16> {
    u16::try_from(arg).ok()
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn char_lower_a(win: &mut Windows, env: &mut Env<'_>, at: At, [text]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CharLowerA";
    if let Some(unit) = single(text) {
        let Ok(byte) = u8::try_from(unit) else {
            return Err(unsupported(API, "実機で測っていない 0x100 以上の一つの文字"));
        };
        let Some(lowered) = lower_byte(win.code_page, byte) else {
            return Err(unsupported(API, "日本語の設定の、932 の二バイトの文字か文字の無いバイト"));
        };
        return Ok(Reply::Return(u32::from(lowered)));
    }
    if let Err(reply) = rewrite(API, Mapping::Lower, Length::Terminated, win, env, at, [text, text])? {
        return Ok(reply);
    }
    Ok(Reply::Return(text))
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerBuffA と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 写したバイトを書けなければ止める
fn char_lower_buff_a(win: &mut Windows, env: &mut Env<'_>, at: At, [text, length]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "CharLowerBuffA";
    if length == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は NULL でも野性でも access violation (membad プローブの clowerbuf.*)。
    if let Err(reply) = rewrite(API, Mapping::Lower, Length::Counted(length), win, env, at, [text, text])? {
        return Ok(reply);
    }
    Ok(Reply::Return(length))
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharLowerW と同じ答えと中身 @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 写した単位を書けなければ止める
fn char_lower_w(win: &mut Windows, env: &mut Env<'_>, at: At, [text]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CharLowerW";
    if let Some(unit) = single(text) {
        return Ok(Reply::Return(u32::from(lower(unit))));
    }
    // 実機は読めない・書けないメモリを access violation とする (membad プローブの clower.wild/ro)。
    let units = match super::read_units_raising(win, env, at, text, Length::Terminated)? {
        Ok(units) => units,
        Err(reply) => return Ok(reply),
    };
    let data: Vec<u8> = units.iter().flat_map(|unit| lower(*unit).to_le_bytes()).collect();
    if let Err(reply) = crate::win::api::write_guest(win, env, at, text, &data)? {
        return Ok(reply);
    }
    Ok(Reply::Return(text))
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharNextA と同じ答え @test(the_charlower_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
fn char_next_a(win: &mut Windows, env: &mut Env<'_>, at: At, [text]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CharNextA";
    // 実機は文字列を検証しない — NULL・野性のどれでも access violation (membad プローブの charnext.*)。
    let [byte] = match crate::win::api::read_bytes::<1>(win, env, at, text)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    match (byte, win.code_page) {
        (0, _) => Ok(Reply::Return(text)),
        (byte, CodePage::Japanese) if cp932::is_lead(byte) => Err(unsupported(API, "日本語の設定の、932 の先頭のバイト")),
        (_, CodePage::Western | CodePage::Japanese) => Ok(Reply::Return(text.wrapping_add(1))),
    }
}
