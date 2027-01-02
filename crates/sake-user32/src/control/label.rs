//! コントロールの描く文字と寸法 ([`super::paint`])。

use sake_gdi32::Hgdi;
use sake_gdi32::look::TextSize;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;

use super::super::needs;
use super::look::{self, Label};
use super::paint::API;
use crate::User;
use crate::cases::User32Case;

/// `byte` は ANSI コードページ `code_page` で二バイトの文字の頭のバイトか。
///
/// # 契約
/// - 後: 932 なら頭のバイトの範囲、1252 なら常に偽 @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(sake::run::CodePage, u8) -> bool)]
pub(crate) const fn leads(code_page: sake::run::CodePage, byte: u8) -> bool {
    match code_page {
        sake::run::CodePage::Western => false,
        sake::run::CodePage::Japanese => sake::win::kernel32::codepage::cp932::is_lead(byte),
    }
}

/// 文字の無い絵。
pub(crate) const BLANK: Label = Label { text: Vec::new(), size: TextSize { width: 0, height: 0, ascent: 0 }, underline: None };

/// `prefix` なら & を次の文字の下線の印にした、描く文字 ([`look::mnemonic`])。
///
/// # 契約
/// - 後: `prefix` でなければ `text` のままで印なし @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(crate) fn shown(text: &[u8], prefix: bool, code_page: sake::run::CodePage) -> look::Mnemonic {
    if prefix { look::mnemonic(text, |byte| leads(code_page, byte)) } else { look::Mnemonic { text: text.to_vec(), marked: None } }
}

/// 描く文字と寸法。
///
/// # 契約
/// - 拒む: 制御文字のある文字なら `ControlTextMarks`、大きさ `room` に収まらない文字なら `ControlTextLargerThanControl`、寸法を引けなければ `End`
/// - 後: `prefix` なら & を解いた文字と、その寸法と、下線の位置。空の文字は測らずに [`BLANK`] @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests paintkids::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi, &[u8], bool, (i64, i64)) -> Result<Label, End>)]
pub(crate) fn label(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8], prefix: bool, room: (i64, i64)) -> Result<Label, End> {
    if text.iter().any(u8::is_ascii_control) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let found = shown(text, prefix, ctx.core().code_page);
    // 空の文字は測らない: 選んだフォントが描けないフォントでも、Windows は空のコントロールを描く (Windows 実機 guest/paintkids.golden)。
    if found.text.is_empty() {
        return Ok(BLANK);
    }
    let size = needs::text_size(ctx, dc, &found.text)?;
    if size.width > room.0 || (size.width > 0 && size.height > room.1) {
        return Err(unsupported(API, User32Case::ControlTextLargerThanControl));
    }
    let underline = match found.marked {
        Some((from, to)) => {
            let before = found.text.get(..from).ok_or(state("下線の文字の位置"))?;
            let letter = found.text.get(from..to).ok_or(state("下線の文字の位置"))?;
            Some((needs::text_size(ctx, dc, before)?.width, needs::text_size(ctx, dc, letter)?.width))
        }
        None => None,
    };
    Ok(Label { text: found.text, size, underline })
}
