//! 文字セットとコードページとフォントの署名の対応 (gdi32 の `TranslateCharsetInfo`)。
//!
//! 全て Windows 実機 (guest/charset.golden と guest/gdifault.golden) で測った。組の表は golden から build.rs が作る。
//! 失敗は、組が無いだけなら最後のエラーを変えず、知らないロケールと他のフラグは ERROR_INVALID_PARAMETER を書く。

#[cfg(kani)]
mod proofs;

use super::Gdi;
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

include!(concat!(env!("OUT_DIR"), "/charset_table.rs"));

/// 文字セットの組の関数。
pub static APIS: [Api; 1] = [
    api!(Gdi32, "TranslateCharsetInfo", translate_charset_info),
];

/// TCI_SRCCHARSET・TCI_SRCCODEPAGE・TCI_SRCFONTSIG・TCI_SRCLOCALE。
const SOURCE_CHARSET: u32 = 1;
const SOURCE_CODEPAGE: u32 = 2;
const SOURCE_SIGNATURE: u32 = 3;
const SOURCE_LOCALE: u32 = 0x1000;
/// ロケールの組の、二つ目の語 (0x10000 より小さい一つ目の語のとき)。
const OEM_BITS: u32 = 0x0030_0030;

/// 文字セットの組 (CHARSETINFO の 0 でない欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Set {
    /// 文字セット。
    pub charset: u32,
    /// コードページ。
    pub page: u32,
    /// fsCsb の二語。
    pub bits: [u32; 2],
}

/// 組を引く鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    /// 文字セット。
    Charset(u32),
    /// コードページ。
    Page(u32),
    /// fsCsb の一つ目の語。
    Bits(u32),
}

/// 鍵 `key` の組。
///
/// # 契約
/// - 拒む: 組が無ければ `None`
/// - 後: 鍵の欄が等しい組 (二つのビットや 0 の語はどの組とも等しくない)。二つ目の語は 0 @kani(gdi_charset_keys) @test(sake::guests charset::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 鍵はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Key) -> Option<Set>)]
pub(super) fn set_of(key: Key) -> Option<Set> {
    for (charset, page, bits) in CHARSETS {
        let same = match key {
            Key::Charset(wanted) => charset == wanted,
            Key::Page(wanted) => page == wanted,
            Key::Bits(wanted) => bits == wanted,
        };
        if same {
            return Some(Set { charset, page, bits: [bits, 0] });
        }
    }
    None
}

/// ロケールの組の、fsCsb の二つ目の語。
///
/// # 契約
/// - 後: 一つ目の語 `bits` が 0x10000 以上 (東アジアとタイ) ならその値、他は 0x300030 @kani(gdi_charset_oem)
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn oem_bits(bits: u32) -> u32 {
    if bits >= 0x1_0000 { bits } else { OEM_BITS }
}

/// ロケールの引き方の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// コードページ (0 は Unicode だけのロケール)。
    Page(u32),
    /// 知らないロケール。
    Unknown,
    /// 測っていない番号。
    Unmeasured,
}

/// ロケール `locale` のコードページ。`pages` は機械の既定の ANSI コードページ。
///
/// # 契約
/// - 後: LOCALE_NEUTRAL・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT は機械のコードページ。測った範囲 (順番 0 と 1、0xA0 より前の言語、0x20 より前の地域) の番号は表のコードページか `Unknown`。範囲の外と、日本語の機械での言語 0 の他の番号は `Unmeasured` @kani(gdi_charset_place) @test(sake::guests charset::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号はどの値でも (測っていない番号は `Unmeasured`)
#[flux_rs::spec(fn(u32, CodePage) -> Place)]
pub(super) fn place(locale: u32, pages: CodePage) -> Place {
    let [low, high, sort, top] = locale.to_le_bytes();
    let primary = u16::from_le_bytes([low, high]) & 0x3FF;
    if top != 0 || sort > 1 || primary >= 0xA0 || high >= 0x80 {
        return Place::Unmeasured;
    }
    if let CodePage::Japanese = pages {
        match (locale, primary) {
            (0 | 0x400 | 0x800, _) => return Place::Page(932),
            (_, 0) => return Place::Unmeasured,
            _ => {}
        }
    }
    match LOCALES.binary_search_by(|(known, _)| known.cmp(&locale)) {
        Ok(at) => LOCALES.get(at).map_or(Place::Unknown, |(_, page)| Place::Page(*page)),
        Err(_) => Place::Unknown,
    }
}

/// # 契約
/// - 拒む: 測っていないロケール、NULL でない読めない署名か書けない出力先 (Windows で測っていない) なら `End`
/// - 後: 鍵 (フラグ 1 は `source` の下の 16 ビットの文字セット、2 はコードページ、3 は指す DWORD の fsCsb、0x1000 はロケール) の組を CHARSETINFO に書いて TRUE。組が無いか、NULL の署名か NULL の出力先なら何も書かずに FALSE (最後のエラーは変えない)。知らないロケールと他のフラグは ERROR_INVALID_PARAMETER で FALSE @test(sake::guests charset::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn translate_charset_info(ctx: &mut Ctx<'_, '_, Gdi>, (source, info, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "TranslateCharsetInfo";
    let found = match flags {
        SOURCE_CHARSET => set_of(Key::Charset(source & 0xFFFF)),
        SOURCE_CODEPAGE => set_of(Key::Page(source)),
        SOURCE_SIGNATURE if source == 0 => None,
        SOURCE_SIGNATURE => {
            let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(source), 4).or_unsupported(API, Gdi32Case::UnreadableSignature)?;
            bytes.first_chunk::<4>().and_then(|word| set_of(Key::Bits(u32::from_le_bytes(*word))))
        }
        SOURCE_LOCALE => match place(source, ctx.core().code_page) {
            Place::Page(page) => set_of(Key::Page(page)).map(|set| Set { bits: [set.bits[0], oem_bits(set.bits[0])], ..set }),
            Place::Unknown => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
            Place::Unmeasured => return Err(unsupported(API, Gdi32Case::UnmeasuredLocale)),
        },
        _ => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let Some(set) = found.filter(|_| info != 0) else {
        return Ok(Reply::Return(FALSE));
    };
    let words = [set.charset, set.page, 0, 0, 0, 0, set.bits[0], set.bits[1]];
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(info), &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}
