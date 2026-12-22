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

use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::ctype::{C3_ALPHA, C3_HIGHSURROGATE, C3_NONSPACING, ctype3};
use crate::win::user32::User;

include!(concat!(env!("OUT_DIR"), "/charpages_table.rs"));

/// 文字を進む・戻る関数。
pub static APIS: [Api; 6] = [
    api!(User32, "CharNextA", char_next_a),
    api!(User32, "CharNextExA", char_next_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharNextW", char_next_w, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharPrevA", char_prev_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharPrevExA", char_prev_ex_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "CharPrevW", char_prev_w, crate::win::api::FirstUse::CALLED),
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
/// - 後: 測った範囲 (先頭のバイトの無いコードページは空) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests charpages_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16, CodePage) -> Option<&[(u8, u8)]>)]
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

/// `byte` が範囲 `leads` の先頭のバイトか。
///
/// # 契約
/// - 後: どれかの範囲に入れば真 @kani(user_char_prev_offset)
///
/// 篩型で絞らない: バイトはどの値でも (範囲と比べるだけ)
#[flux_rs::spec(fn(&[(u8, u8)], u8) -> bool)]
pub(super) fn is_lead(leads: &[(u8, u8)], byte: u8) -> bool {
    for &(start, end) in leads {
        if start <= byte && byte <= end {
            return true;
        }
    }
    false
}

/// CharNextA が進むバイト数。
///
/// # 契約
/// - 後: 終わりの 0 なら 0、先頭のバイト (`lead`) と 0 でない次のバイトなら 2、他は 1 @kani(user_japanese_byte_maps) @test(sake::guests charlower_matches_japanese_windows)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8, bool, u8) -> u32)]
pub(super) const fn next_width(first: u8, lead: bool, second: u8) -> u32 {
    match (first, lead, second) {
        (0, _, _) => 0,
        (_, true, 1..) => 2,
        (_, true, 0) | (_, false, _) => 1,
    }
}

/// 今の 2 つ前から初めへ向かって先頭のバイトが `leads` 個続くときの、前の文字のバイトの数。
///
/// # 契約
/// - 後: 奇数なら 2、偶数なら 1 @kani(user_char_prev_offset) @test(sake::guests charprev_matches_japanese_windows)
///
/// 篩型で絞らない: 数はどの値でも (偶奇を見るだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn prev_width(leads: u32) -> u32 {
    (leads & 1).wrapping_add(1)
}

/// 初めから `len` 単位の今の前に印が `marks` 個続くときに、CharPrevW が戻る単位の数。
///
/// # 契約
/// - 後: 初めまで全て印なら 1、他は印と字の数 @kani(user_char_prev_units) @test(sake::guests chartype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べて足すだけ)
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(super) const fn prev_units(len: u32, marks: u32) -> u32 {
    if marks >= len { 1 } else { marks.wrapping_add(1) }
}

/// 前の字に付く印の単位か (CharNextW・CharPrevW が飛ばす)。
///
/// # 契約
/// - 後: CT_CTYPE3 が C3_NONSPACING か C3_HIGHSURROGATE で、C3_ALPHA でなければ真 @test(sake::guests chartype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> bool)]
fn is_mark(unit: u16) -> bool {
    let kind = ctype3(unit);
    kind & (C3_NONSPACING | C3_HIGHSURROGATE) != 0 && kind & C3_ALPHA == 0
}

/// ゲストの一バイト。
///
/// # 契約
/// - 拒む: 読めない番地は `Unsupported`
/// - 後: `at` のバイト
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<u8, End>)]
fn byte_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u32) -> Result<u8, End> {
    let found = abi::read_value::<[u8; 1]>(ctx.process(), ctx.env(), Va::new(at)).or_none()?;
    found.map(|[byte]| byte).ok_or(unsupported(api, User32Case::UnreadableWritableMemory))
}

/// ゲストの一単位。
///
/// # 契約
/// - 拒む: 読めない番地は `Unsupported`
/// - 後: `at` の UTF-16 の単位
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<u16, End>)]
fn unit_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u32) -> Result<u16, End> {
    let found = abi::read_value::<[u8; 2]>(ctx.process(), ctx.env(), Va::new(at)).or_none()?;
    found.map(u16::from_le_bytes).ok_or(unsupported(api, User32Case::UnreadableWritableMemory))
}

/// CharNextA と CharNextExA。
///
/// # 契約
/// - 拒む: NULL と読めないメモリは `Unsupported`
/// - 後: 終わりの 0 ならその位置、先頭のバイトと 0 でない次のバイトなら 2 つ後ろ、他は 1 つ後ろ。使えないコードページなら最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows) @test(sake::guests charlower_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, u32, u32) -> Result<Reply, End>)]
fn next_byte_char(api: &'static str, ctx: &mut Ctx<'_, '_, User>, page: u32, text: u32) -> Result<Reply, End> {
    if text == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNull));
    }
    let leads = page_leads(word(page), ctx.core().code_page);
    let first = byte_at(ctx, api, text)?;
    let lead = is_lead(leads.unwrap_or(&[]), first);
    // 次のバイトは先頭のバイトのときだけ読む (終わりの 0 の後ろは読まない)。
    let second = if lead { byte_at(ctx, api, text.wrapping_add(1))? } else { 0 };
    let next = text.wrapping_add(next_width(first, lead, second));
    if leads.is_none() { ctx.fail(WinError::INVALID_PARAMETER, next) } else { Ok(Reply::Return(next)) }
}

/// CharPrevA と CharPrevExA。
///
/// # 契約
/// - 拒む: NULL の初めと読めないメモリは `Unsupported`
/// - 後: 今が初め以前なら今、他は [`prev_width`] だけ前。使えないコードページで今が初めから 2 バイト以上後ろなら、最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests charprev_matches_japanese_windows) @test(sake::guests charedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, u32, (u32, u32)) -> Result<Reply, End>)]
fn prev_byte_char(api: &'static str, ctx: &mut Ctx<'_, '_, User>, page: u32, (start, current): (u32, u32)) -> Result<Reply, End> {
    if start == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNull));
    }
    if current <= start {
        return Ok(Reply::Return(current));
    }
    let before = current.wrapping_sub(start).wrapping_sub(1);
    let found = page_leads(word(page), ctx.core().code_page);
    let leads = found.unwrap_or(&[]);
    let mut run = 0u32;
    if !leads.is_empty() {
        while run < before && is_lead(leads, byte_at(ctx, api, current.wrapping_sub(2).wrapping_sub(run))?) {
            run = run.wrapping_add(1);
        }
    }
    let previous = current.wrapping_sub(prev_width(run));
    if found.is_none() && before != 0 { ctx.fail(WinError::INVALID_PARAMETER, previous) } else { Ok(Reply::Return(previous)) }
}

/// 引数の下位の語 (WORD の引数。上位の語は呼ぶ側の残り)。
///
/// # 契約
/// - 後: 下位の 16 ビット
///
/// 篩型で絞らない: 語はどの値でも (バイトを取り出すだけ)
#[flux_rs::spec(fn(u32) -> u16)]
const fn word(value: u32) -> u16 {
    let [low, high, ..] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharNextA と同じ答え @test(sake::guests charlower::the_default_host_matches_windows) @test(sake::guests charlower_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_next_a(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    next_byte_char("CharNextA", ctx, CP_ACP, text)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharNextExA と同じ答えと最後のエラー @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn char_next_ex_a(ctx: &mut Ctx<'_, '_, User>, (page, text, _flags): (u32, u32, u32)) -> Result<Reply, End> {
    next_byte_char("CharNextExA", ctx, page, text)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharPrevA と同じ答え @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests charprev_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_prev_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    prev_byte_char("CharPrevA", ctx, CP_ACP, args)
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の CharPrevExA と同じ答えと最後のエラー @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn char_prev_ex_a(ctx: &mut Ctx<'_, '_, User>, (page, start, current, _flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    prev_byte_char("CharPrevExA", ctx, page, (start, current))
}

/// # 契約
/// - 拒む: NULL と読めないメモリは `Unsupported`
/// - 後: 終わりの 0 ならその位置、他は一つ後ろから続く印 ([`is_mark`]) を全て飛ばした位置 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn char_next_w(ctx: &mut Ctx<'_, '_, User>, (text,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CharNextW";
    if text == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredNull));
    }
    if unit_at(ctx, API, text)? == 0 {
        return Ok(Reply::Return(text));
    }
    let mut next = text.wrapping_add(2);
    while is_mark(unit_at(ctx, API, next)?) {
        next = next.wrapping_add(2);
    }
    Ok(Reply::Return(next))
}

/// # 契約
/// - 拒む: NULL の初め、初めと今の間が奇数のバイト、読めないメモリは `Unsupported`
/// - 後: 今が初め以前なら今、他は今の前に続く印 ([`is_mark`]) の数から [`prev_units`] 単位だけ前 @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests chartype_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn char_prev_w(ctx: &mut Ctx<'_, '_, User>, (start, current): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CharPrevW";
    if start == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredNull));
    }
    if current <= start {
        return Ok(Reply::Return(current));
    }
    let span = current.wrapping_sub(start);
    if span & 1 != 0 {
        return Err(unsupported(API, User32Case::OddCharPrevSpan));
    }
    let len = span >> 1;
    let mut marks = 0u32;
    while marks < len && is_mark(unit_at(ctx, API, current.wrapping_sub(marks.wrapping_add(1).wrapping_mul(2)))?) {
        marks = marks.wrapping_add(1);
    }
    Ok(Reply::Return(current.wrapping_sub(prev_units(len, marks).wrapping_mul(2))))
}
