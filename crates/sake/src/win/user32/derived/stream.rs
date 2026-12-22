//! RICHEDIT と RichEdit20A の EM_STREAMIN: ゲストの呼び返しから文書を読む。
//!
//! Windows 実機 (guest/richview.golden・guest/richja.ja-golden・guest/rich20.golden・guest/rich20ja.ja-golden):
//! - SF_TEXT は、0xFFE バイトずつ、呼び返しが 0 バイトを渡すまで呼ぶ。文書は読んだものに替わり、読んだバイト数を返す。
//! - SF_RTF は、0xFFC バイトを一度呼び、RTF でなければ文書を空にし、dwError を -16 にして 0 を返す。プロセスで最初の SF_RTF は、呼び返しの
//!   前に最後のエラーを 0 にする。
//! - 変えた印は [`super::rich::modified_after`]。どちらも終わりに最後のエラーを ERROR_INVALID_HANDLE にする。

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::cp932;
use crate::win::user32::User;
use crate::win::state;
use super::super::Hwnd;
use super::rich::Change;

/// 断る訳に書く名前。
const API: &str = "EM_STREAMIN";
/// EDITSTREAM の dwError の位置。
const ERROR_OFFSET: u32 = 4;
/// RTF でない文書の dwError。
const NOT_RTF: u32 = (-16i32).cast_unsigned();
/// RTF の文書の始まり。
const RTF_START: &[u8] = b"{\\rtf";
/// 呼び返しが書く前の、渡したバイト数の欄 (書かずに戻ったことが分かる値)。
const UNWRITTEN: u32 = u32::MAX;

/// 文書の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// SF_TEXT。
    Text,
    /// SF_RTF。
    Rtf,
}

impl Format {
    /// EM_STREAMIN の wParam の形式。
    ///
    /// # 契約
    /// - 拒む: SF_TEXT (1) と SF_RTF (2) の他は `None`
    /// - 後: その形式 @kani(user_stream_formats)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<Format>)]
    pub const fn of(wparam: u32) -> Option<Format> {
        match wparam {
            1 => Some(Format::Text),
            2 => Some(Format::Rtf),
            _ => None,
        }
    }

    /// 呼び返しに一度に頼むバイト数。
    ///
    /// # 契約
    /// - 後: SF_TEXT は 0xFFE、SF_RTF は 0xFFC @kani(user_stream_formats)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn chunk(self) -> u32 {
        match self {
            Format::Text => 0x0FFE,
            Format::Rtf => 0x0FFC,
        }
    }
}

/// 途中の EM_STREAMIN。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Streaming {
    /// 読み込むウィンドウ。
    hwnd: Hwnd,
    /// EDITSTREAM の番地。
    stream: u32,
    /// 呼び返しに渡す値。
    cookie: u32,
    /// 呼び返し。
    callback: u32,
    /// 形式。
    format: Format,
    /// 読んだ文書。
    text: Vec<u8>,
}

/// 文書のバイトが、読み戻すと同じになると測ったものだけか: ASCII の字とタブと改行と、932 の字のうち UTF-16 から同じバイトに戻るもの。
///
/// # 契約
/// - 後: 他の制御の字、932 でないコードページの ASCII でない字、字の途中で終わる文書、同じバイトに戻らない字があれば偽 @test(only_characters_that_come_back_are_plain)
///
/// 篩型で絞らない: 文字はどの長さでも (読むだけ)
#[must_use]
#[flux_rs::spec(fn(CodePage, &[u8]) -> bool)]
pub(super) fn plain(code_page: CodePage, text: &[u8]) -> bool {
    let mut rest = text;
    while let Some((first, tail)) = rest.split_first() {
        if first.is_ascii() {
            if first.is_ascii_control() && !matches!(first, b'\t' | b'\r' | b'\n') {
                return false;
            }
            rest = tail;
            continue;
        }
        if code_page != CodePage::Japanese {
            return false;
        }
        let Ok((unit, after)) = cp932::decode_one(*first, tail, cp932::Invalid::Fail) else { return false };
        let same = match cp932::encode(unit, false) {
            cp932::Encoded::One(byte) => byte == *first && after.len() == tail.len(),
            cp932::Encoded::Two(lead, trail) => lead == *first && tail.first() == Some(&trail),
            cp932::Encoded::Default => false,
        };
        if !same {
            return false;
        }
        rest = after;
    }
    true
}

/// EM_STREAMIN を始める。
///
/// # 契約
/// - 拒む: SF_TEXT と SF_RTF でない形式、0 でない dwError、NULL の呼び返し (Windows で測っていない) なら `End`。EDITSTREAM を読めなければ access violation
/// - 後: (プロセスで最初の SF_RTF なら最後のエラーを 0 にして) 呼び返しを [`Format::chunk`] の大きさで呼び、[`returned`] に続ける @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests richja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最初の SF_RTF の印を付けた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, wparam: u32, stream: u32) -> Result<Reply, End> {
    let format = Format::of(wparam).ok_or(unsupported(API, User32Case::UnmeasuredStream))?;
    let [cookie, error, callback] = match ctx.read_or_raise::<[u32; 3]>(Va::new(stream))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if error != 0 || callback == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredStream));
    }
    if format == Format::Rtf && !core::mem::replace(&mut ctx.dll_mut().local.rich_read, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(ask(Streaming { hwnd, stream, cookie, callback, format, text: Vec::new() }))
}

/// 呼び返しを一度呼ぶ答え。
///
/// # 契約
/// - 後: (値、置き場、頼むバイト数、渡したバイト数の欄) を渡して呼ぶ @test(sake::guests richview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Streaming) -> Reply)]
fn ask(streaming: Streaming) -> Reply {
    let size = streaming.format.chunk();
    let args = vec![
        Arg::Value(streaming.cookie),
        Arg::Block(vec![0; crate::guest::host_len(size)]),
        Arg::Value(size),
        Arg::Block(UNWRITTEN.to_le_bytes().to_vec()),
    ];
    Reply::Call(Callback { target: streaming.callback, args, then: Then::Stream(Box::new(streaming)) })
}

/// 呼び返しが戻った。
///
/// # 契約
/// - 拒む: 0 でない答え、書かないか頼んだより多いバイト数、RTF の文書、始まりだけでは RTF か分からない文書、[`plain`] でない文書、呼び返しの中で壊したウィンドウ (どれも Windows で測っていない) なら `End`
/// - 後: SF_TEXT は、0 バイトを渡されるまで呼び続け、文書を替えて読んだバイト数を返す。SF_RTF は、文書を空にし dwError を -16 にして 0 を返す。終わりの最後のエラーは ERROR_INVALID_HANDLE @test(sake::guests richview::the_default_host_matches_windows) @test(sake::guests richja_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文書を替えた後で dwError か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの答えはどの値でも (受け取って確かめるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Streaming, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, mut streaming: Streaming, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let unmeasured = unsupported(API, User32Case::UnmeasuredStream);
    let [buffer, count] = contents else { return Err(state("EM_STREAMIN の呼び返しの中身")) };
    let count = u32::from_le_bytes(count.as_slice().try_into().map_err(|_| state("EM_STREAMIN のバイト数の欄"))?);
    let Some(given) = usize::try_from(count).ok().and_then(|count| buffer.get(..count)).filter(|_| result == 0) else {
        return Err(unmeasured);
    };
    streaming.text.extend_from_slice(given);
    let Streaming { hwnd, stream, format, .. } = streaming;
    match format {
        Format::Text if !given.is_empty() => {
            // 字の途中で切れた呼び返しの後の Windows の数え方は測っていない。
            if plain(ctx.core().code_page, given) { Ok(ask(streaming)) } else { Err(unsupported(API, User32Case::UnmeasuredRichCharacters)) }
        }
        Format::Text => {
            let read = u32::try_from(streaming.text.len()).map_err(|_| state("読んだ文書の長さ"))?;
            super::rich::replace(ctx.dll_mut(), hwnd, Change::Read, streaming.text)?;
            ctx.fail(WinError::INVALID_HANDLE, read)
        }
        Format::Rtf => {
            if given.len() < RTF_START.len() || given.starts_with(RTF_START) {
                return Err(unsupported(API, User32Case::RtfDocument));
            }
            super::rich::replace(ctx.dll_mut(), hwnd, Change::Refused, Vec::new())?;
            if let Err(reply) = ctx.write_or_raise(Va::new(stream.wrapping_add(ERROR_OFFSET)), &NOT_RTF.to_le_bytes())? {
                return Ok(reply);
            }
            ctx.fail(WinError::INVALID_HANDLE, 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CodePage, plain};

    /// 読み戻して同じになる字だけを文書に受ける。
    #[test]
    fn only_characters_that_come_back_are_plain() {
        assert!(plain(CodePage::Western, b"one\ttwo\r\n"));
        assert!(!plain(CodePage::Western, b"\x82\xa0"));
        assert!(plain(CodePage::Japanese, b"\x82\xa0 \xb6\x83\x5c\r\n"));
        assert!(!plain(CodePage::Japanese, b"\x82"), "字の途中で終わる");
        assert!(!plain(CodePage::Japanese, b"\x81\xad"), "無い字");
        assert!(!plain(CodePage::Japanese, b"\xed\x40"), "別のバイトに戻る字 (NEC 選定 IBM 拡張文字)");
        assert!(!plain(CodePage::Western, b"\0"));
        assert!(!plain(CodePage::Western, b"\x0b"));
    }
}

#[cfg(kani)]
mod proofs {
    use super::Format;

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_stream_formats() {
        let wparam: u32 = kani::any();
        match Format::of(wparam) {
            Some(format) => assert!(wparam == 1 && format == Format::Text && format.chunk() == 0xFFE || wparam == 2 && format == Format::Rtf && format.chunk() == 0xFFC),
            None => assert!(wparam != 1 && wparam != 2),
        }
    }
}
