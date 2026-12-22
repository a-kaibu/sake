//! 前の文字へ戻る CharPrevA (RealLive の体験版はパスの文字列を後ろからたどる)。
//!
//! Windows 実機 (guest/charprev.golden は 1252、guest/charprev.ja-golden は日本語版の 932) で測った規則:
//! - CharPrevA(初め, 今) は初めから文字ごとに進み、次の文字の頭が今以上になる文字の頭を返す。932 では先頭のバイトは
//!   次のバイトが何でも (終わりの 0 でも) 2 バイトの文字の頭なので、2 バイトの文字の中を指す今にはその文字の頭を返し、
//!   終わりの先頭のバイトと 0 の組の次には先頭のバイトを返す。終わりの 0 は止まらずに 1 バイトの文字として進む。
//!   1252 は 1 バイトずつなので今の 1 つ前。
//! - 今が初め以前なら今を返す。最後のエラーは変えない。
//!
//! 測っていない使い方 (NULL の初め、読めない文字列、長すぎる間) は `Unsupported`。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::kernel32::codepage::cp932;
use crate::win::kernel32::codepage::{Length, read_bytes};
use crate::end::End;
use crate::run::CodePage;
use crate::win::api::{Api, api, unsupported};
use crate::win::Reply;

/// 前の文字へ戻る関数。
pub static APIS: [Api; 1] = [
    api!(User32, "CharPrevA", char_prev_a, crate::win::api::FirstUse::CALLED),
];

/// 読む初めから今までの最大のバイトの数。
const SPAN_LIMIT: u32 = 1 << 20;

/// # 契約
/// - 拒む: NULL の初め、読めない文字列、[`SPAN_LIMIT`] を超える間は `Unsupported`。kome の失敗は `End`
/// - 後: 今が初め以前なら今。他は初めから今までのバイトの [`prev_offset`] を初めに足した位置。最後のエラーは変えない @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests charprev_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_prev_a(ctx: &mut Ctx<'_, '_, User>, (start, current): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CharPrevA";
    if start == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredNull));
    }
    if current <= start {
        return Ok(Reply::Return(current));
    }
    let span = current.wrapping_sub(start);
    if span > SPAN_LIMIT {
        return Err(unsupported(API, User32Case::LongCharPrevSpan));
    }
    let Some(bytes) = read_bytes(ctx.process(), ctx.env(), start, Length::Counted(span))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let offset = u32::try_from(prev_offset(ctx.core().code_page, &bytes)).map_err(|_| unsupported(API, User32Case::LongCharPrevSpan))?;
    Ok(Reply::Return(start.wrapping_add(offset)))
}

/// 初めから今までのバイト `span` で、CharPrevA が返す位置の初めからの差。
///
/// # 契約
/// - 後: 空なら 0。他は初めから文字ごと (932 の先頭のバイトは 2、他は 1) に進んだ文字の頭のうち、次の文字の頭が `span` の長さ以上になる最初のもの (長さより小さい) @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests charprev_matches_japanese_windows) @kani(user_char_prev_offset)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(CodePage, &[u8]) -> usize)]
pub(super) fn prev_offset(pages: CodePage, span: &[u8]) -> usize {
    let mut at = 0usize;
    while let Some(&byte) = span.get(at) {
        let next = at.saturating_add(char_width(pages, byte));
        if next >= span.len() {
            return at;
        }
        at = next;
    }
    at
}

/// 頭のバイト `byte` の文字のバイトの数 (CharPrevA の進み方)。
///
/// # 契約
/// - 後: 日本語の設定で 932 の先頭のバイトなら 2、他は 1 (終わりの 0 も 1) @test(sake::guests charprev_matches_japanese_windows) @kani(user_char_prev_offset)
///
/// 篩型で絞らない: 字やバイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, u8) -> usize)]
pub(super) const fn char_width(pages: CodePage, byte: u8) -> usize {
    match pages {
        CodePage::Japanese if cp932::is_lead(byte) => 2,
        CodePage::Japanese | CodePage::Western => 1,
    }
}
