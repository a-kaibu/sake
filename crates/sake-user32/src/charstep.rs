//! 文字を一つ進む・戻る関数 (CharNextA・CharNextW・CharNextExA・CharPrevA・CharPrevW・CharPrevExA)。
//!
//! A の規則 (Windows 実機。guest/charlower.c・charprev.c・chartype.c・charpages.c・charedge.c の 1252 の golden と、日本語版の
//! 932 の ja-golden):
//! - 進む: 終わりの 0 ならその位置。先頭のバイトと 0 でない次のバイトなら 2 つ後ろ、他は 1 つ後ろ。
//! - 戻る: 今が初め以前なら今。今の 2 つ前から初めへ向かって先頭のバイトの続く数が奇数なら 2 つ前、偶数なら 1 つ前。初めから
//!   文字ごとに進み、次の文字の頭が今以上になる文字の頭と同じ (証明は `user_char_prev_offset`)。先頭のバイトは次のバイトが
//!   終わりの 0 でも 2 バイトの文字の頭。
//! - 先頭のバイトの範囲はコードページごとの表 (guest/charpages.golden から build.rs が作る)。CP_ACP・CP_OEMCP・CP_MACCP・
//!   CP_THREAD_ACP は設定のコードページ。使えないコードページは先頭のバイトが無いものとして動き、最後のエラーを
//!   ERROR_INVALID_PARAMETER にする (戻るときは 2 つ前のバイトを見たときだけ)。CharNextA・CharPrevA は CP_ACP と同じ。
//!   コードページは WORD で、上位の語は読まない。旗は見ない。
//!
//! W の規則 (guest/chartype.golden。日本語版も同じ): 印は、CT_CTYPE3 が C3_NONSPACING か C3_HIGHSURROGATE で C3_ALPHA でない
//! 単位。進むと、終わりの 0 ならその位置、他は一つ後ろから続く印を全て飛ばす。戻ると、今の前から続く印を飛ばした字の位置。
//! 初めまで全て印なら一つ前。
//!
//! 最後のエラーは、使えないコードページの他は変えない。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, unsupported};
use sake::win::args::{CodePageNumber, Flags};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32_core::ctype::{C3_ALPHA, C3_HIGHSURROGATE, C3_NONSPACING, ctype3};
use crate::User;
use sake_user32_core::charstep::{Cursor, Marked, Pair, is_lead, next_width, prev_units, prev_width};

include!(concat!(env!("OUT_DIR"), "/charpages_table.rs"));

/// 文字を進む・戻る関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CharNextA", char_next_a),
    row!(User32, "CharNextExA", char_next_ex_a, crate::frame::FirstUse::CALLED),
    row!(User32, "CharNextW", char_next_w, crate::frame::FirstUse::CALLED),
    row!(User32, "CharPrevA", char_prev_a, crate::frame::FirstUse::CALLED),
    row!(User32, "CharPrevExA", portable char_prev_ex_a, crate::frame::FirstUse::CALLED),
    row!(User32, "CharPrevW", char_prev_w, crate::frame::FirstUse::CALLED),
];

/// CP_ACP。
const CP_ACP: u32 = 0;
/// 日本語の設定のコードページ。
const JAPANESE_PAGE: u16 = 932;

/// 先頭のバイトの範囲 (始め, 終わり)。
type Leads = &'static [(u8, u8)];

/// コードページ `page` の先頭のバイトの範囲。0 から 3 は設定 `ansi` のコードページ。
///
/// # 契約
/// - 拒む: 使えないコードページなら `None`
/// - 後: 測った範囲 (先頭のバイトの無いコードページは空) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests japan::charpages::the_japanese_host_matches_windows)
pub(super) fn page_leads(page: u16, ansi: CodePage) -> Option<Leads> {
    let page = match (page, ansi) {
        (0..=3, CodePage::Western) => return Some(&[]),
        (0..=3, CodePage::Japanese) => JAPANESE_PAGE,
        _ => page,
    };
    if let Ok(index) = PAGE_LEADS.binary_search_by_key(&page, |&(with_leads, _)| with_leads) {
        return PAGE_LEADS.get(index).map(|&(_, leads)| leads);
    }
    let index = VALID_PAGES.partition_point(|&(_, end)| end < page);
    let &(start, _) = VALID_PAGES.get(index)?;
    if start <= page { Some(&[]) } else { None }
}

/// 日本語の設定の一字の幅の性質: CP932 の先頭のバイトに続くバイトがあれば 2、ほかのバイトは 1、終わりの 0 は 0。
#[cfg(any(test, kani))]
pub(super) fn japanese_steps_hold(first: u8, second: u8) {
    let step = match first {
        0 => 0,
        _ if sake_kernel32_core::codepage::cp932::is_lead(first) && second != 0 => 2,
        _ => 1,
    };
    let leads = page_leads(0, CodePage::Japanese).absent(Absent::NotFound, &[]);
    assert_eq!(next_width(Pair { first, second }, is_lead(leads, first)), step);
}

/// 前の字に付く印の単位か (CharNextW・CharPrevW が飛ばす)。
///
/// # 契約
/// - 後: CT_CTYPE3 が C3_NONSPACING か C3_HIGHSURROGATE で、C3_ALPHA でなければ真 @test(sake::guests chartype::the_default_host_matches_windows)
fn is_mark(unit: u16) -> bool {
    let kind = ctype3(unit);
    kind & (C3_NONSPACING | C3_HIGHSURROGATE) != 0 && kind & C3_ALPHA == 0
}

/// ゲストの一バイト。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<u8, End>)]
fn byte_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u32) -> Result<u8, End> {
    let found = abi::read_value::<[u8; 1]>(ctx.process(), ctx.env(), Va::new(at)).or_none()?;
    found.map(|[byte]| byte).ok_or(unsupported(api, User32Case::UnreadableWritableMemory))
}

/// ゲストの一単位。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<u16, End>)]
fn unit_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u32) -> Result<u16, End> {
    let found = abi::read_value::<[u8; 2]>(ctx.process(), ctx.env(), Va::new(at)).or_none()?;
    found.map(u16::from_le_bytes).ok_or(unsupported(api, User32Case::UnreadableWritableMemory))
}

/// CharNextA と CharNextExA。
///
/// # 契約
/// - 拒む: NULL と読めないメモリは `Unsupported`
/// - 後: 終わりの 0 ならその位置、先頭のバイトと 0 でない次のバイトなら 2 つ後ろ、他は 1 つ後ろ。使えないコードページなら最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows) @test(sake::guests japan::charlower::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, u32, u32) -> Result<Reply, End>)]
fn next_byte_char(api: &'static str, ctx: &mut Ctx<'_, '_, User>, page: u32, text: u32) -> Result<Reply, End> {
    if text == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNull));
    }
    let leads = page_leads(sake::guest::low_half(page), ctx.core().code_page);
    let first = byte_at(ctx, api, text)?;
    let lead = is_lead(leads.absent(Absent::NotFound, &[]), first);
    // 次のバイトは先頭のバイトのときだけ読む (終わりの 0 の後ろは読まない)。
    let second = if lead { byte_at(ctx, api, text.wrapping_add(1))? } else { 0 };
    let next = Cursor(text).forward(next_width(Pair { first, second }, lead)).0;
    if leads.is_none() { ctx.fail(WinError::INVALID_PARAMETER, next) } else { Ok(Reply::Return(next)) }
}

/// 呼び出したスレッドの渡したコードページの番号の指す番号 ([`sake::win::Windows::thread_page`])。
///
/// # 契約
/// - 拒む: Unicode だけの地域の CP_THREAD_ACP は `Unsupported`
/// - 後: CP_THREAD_ACP は設定した地域の ANSI コードページ、他は渡した番号 @test(sake::guests thrlocale::the_default_host_matches_windows)
fn named(ctx: &Ctx<'_, '_, User>, api: &'static str, page: u32) -> Result<u32, End> {
    ctx.core().thread_page(ctx.thread(), page).ok_or(unsupported(api, User32Case::UnicodeOnlyThreadLocale))
}

/// CharPrevA と CharPrevExA。
///
/// # 契約
/// - 拒む: NULL の初めと読めないメモリは `Unsupported`
/// - 後: 今が初め以前なら今、他は [`prev_width`] だけ前。使えないコードページで今が初めから 2 バイト以上後ろなら、最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests japan::charprev::the_japanese_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, u32, (Va, Va)) -> Result<Reply, End>)]
fn prev_byte_char(api: &'static str, ctx: &mut Ctx<'_, '_, User>, page: u32, (start, current): (Va, Va)) -> Result<Reply, End> {
    if start.get() == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNull));
    }
    if current <= start {
        return Ok(Reply::Return(current.get()));
    }
    let here = Cursor(current.get());
    let before = Cursor(current.get()).back(1).since(Cursor(start.get()));
    let found = page_leads(sake::guest::low_half(page), ctx.core().code_page);
    let leads = found.absent(Absent::NotFound, &[]);
    let mut run = 0u32;
    if !leads.is_empty() {
        while run < before && is_lead(leads, byte_at(ctx, api, here.back(2).back(run).0)?) {
            run = run.wrapping_add(1);
        }
    }
    let previous = here.back(prev_width(run)).0;
    if found.is_none() && before != 0 { ctx.fail(WinError::INVALID_PARAMETER, previous) } else { Ok(Reply::Return(previous)) }
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharNextA と同じ答え @test(sake::guests charlower::the_default_host_matches_windows) @test(sake::guests japan::charlower::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn char_next_a(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    next_byte_char("CharNextA", ctx, CP_ACP, text.get())
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharNextExA と同じ答えと最後のエラー @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (CodePageNumber, Va, Flags)) -> Result<Reply, End>)]
fn char_next_ex_a(ctx: &mut Ctx<'_, '_, User>, (page, text, _flags): (CodePageNumber, Va, Flags)) -> Result<Reply, End> {
    let page = named(ctx, "CharNextExA", page.0)?;
    next_byte_char("CharNextExA", ctx, page, text.get())
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharPrevA と同じ答え @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests japan::charprev::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va)) -> Result<Reply, End>)]
fn char_prev_a(ctx: &mut Ctx<'_, '_, User>, args: (Va, Va)) -> Result<Reply, End> {
    prev_byte_char("CharPrevA", ctx, CP_ACP, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharPrevExA と同じ答えと最後のエラー @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (CodePageNumber, Va, Va, Flags)) -> Result<Reply, End>)]
fn char_prev_ex_a(ctx: &mut Ctx<'_, '_, User>, (page, start, current, _flags): (CodePageNumber, Va, Va, Flags)) -> Result<Reply, End> {
    let page = named(ctx, "CharPrevExA", page.0)?;
    prev_byte_char("CharPrevExA", ctx, page, (start, current))
}

/// # 契約
/// - 拒む: NULL と読めないメモリは `Unsupported`
/// - 後: 終わりの 0 ならその位置、他は一つ後ろから続く印 ([`is_mark`]) を全て飛ばした位置 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn char_next_w(ctx: &mut Ctx<'_, '_, User>, (text,): (Va,)) -> Result<Reply, End> {
    const API: &str = "CharNextW";
    if text.get() == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredNull));
    }
    if unit_at(ctx, API, text.get())? == 0 {
        return Ok(Reply::Return(text.get()));
    }
    let mut next = text.wrapping_add(2);
    while is_mark(unit_at(ctx, API, next.get())?) {
        next = next.wrapping_add(2);
    }
    Ok(Reply::Return(next.get()))
}

/// # 契約
/// - 拒む: NULL の初め、初めと今の間が奇数のバイト、読めないメモリは `Unsupported`
/// - 後: 今が初め以前なら今、他は今の前に続く印 ([`is_mark`]) の数から [`prev_units`] 単位だけ前 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va)) -> Result<Reply, End>)]
fn char_prev_w(ctx: &mut Ctx<'_, '_, User>, (start, current): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "CharPrevW";
    if start.get() == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredNull));
    }
    if current <= start {
        return Ok(Reply::Return(current.get()));
    }
    let here = Cursor(current.get());
    let span = here.since(Cursor(start.get()));
    if span & 1 != 0 {
        return Err(unsupported(API, User32Case::OddCharPrevSpan));
    }
    let len = span >> 1;
    let mut marks = 0u32;
    while marks < len && is_mark(unit_at(ctx, API, here.back_units(marks.wrapping_add(1)).0)?) {
        marks = marks.wrapping_add(1);
    }
    Ok(Reply::Return(here.back_units(prev_units(Marked { len, marks })).0))
}

#[cfg(test)]
mod tests {
    /// 日本語の設定の一字の幅は CP932 の先頭のバイトの規則と同じ (Kani の `user_japanese_char_steps` と同じ性質を、全ての
    /// 先頭のバイトで確かめる)。
    #[test]
    fn japanese_steps_follow_the_lead_bytes() {
        for first in 0..=u8::MAX {
            for second in [0, 0x40, first] {
                super::japanese_steps_hold(first, second);
            }
        }
    }
}
