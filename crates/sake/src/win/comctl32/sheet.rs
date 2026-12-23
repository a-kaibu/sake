//! プロパティシートのページ (comctl32 の `CreatePropertySheetPage` と `DestroyPropertySheetPage`)。
//!
//! Windows 実機 (808) で測った決まり (guest/proppage.h):
//! - ページは PROPSHEETPAGE の写しで、ハンドルは写しの 8 バイト前。受け取る dwSize は 40 (PROPSHEETPAGEA_V1_SIZE) から 4096、旗は下の 19 ビット
//!   まで。他は 0 を返し、最後のエラーは変えない。
//! - 文字列の欄は、旗で使うものだけを写しに替える (0xFFFF 以下の値は資源の番号なのでそのまま)。
//! - 呼び返しは PSPCB_ADDREF と PSPCB_RELEASE で、写しを渡す。ADDREF は dwSize が 40 より大きいときだけ。答えは使わない。
//! - W の写しの旗は下の 14 ビットだけになり、壊すときは写しの欄に従う。A の写しは渡したままの旗を見せ、壊すときは作ったときの欄に従う。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Comctl32Case;
use crate::win::comctl32::{Comctl32, needs};
use crate::win::ctx::Ctx;
use crate::win::kernel32::codepage::{Length, read_bytes, read_units};

/// プロパティシートのページの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "CreatePropertySheetPage", create_property_sheet_page),
    api!(Comctl32, "CreatePropertySheetPageA", create_property_sheet_page_a),
    api!(Comctl32, "CreatePropertySheetPageW", create_property_sheet_page_w),
    api!(Comctl32, "DestroyPropertySheetPage", destroy_property_sheet_page),
];

/// 写しの前の、ページの見出しの長さ (ハンドルは見出しの番地)。
const PAGE_HEAD: u32 = 8;
/// PROPSHEETPAGE の初めの版の大きさと、受け取る最大。
const SMALLEST: u32 = 40;
const LARGEST: u32 = 4096;
/// 受け取る旗と、W の写しに残る旗。
const FLAGS_KNOWN: u32 = 0x0007_FFFF;
const FLAGS_WIDE: u32 = 0x0000_3FFF;
/// PSP_DLGINDIRECT・PSP_USEICONID・PSP_USETITLE・PSP_USEREFPARENT・PSP_USECALLBACK・PSP_USEHEADERTITLE・PSP_USEHEADERSUBTITLE。
const PSP_DLGINDIRECT: u32 = 0x0001;
const PSP_USEICONID: u32 = 0x0004;
const PSP_USETITLE: u32 = 0x0008;
const PSP_USEREFPARENT: u32 = 0x0040;
const PSP_USECALLBACK: u32 = 0x0080;
const PSP_USEHEADERTITLE: u32 = 0x1000;
const PSP_USEHEADERSUBTITLE: u32 = 0x2000;
/// PSPCB_ADDREF・PSPCB_RELEASE。
const PSPCB_ADDREF: u32 = 0;
const PSPCB_RELEASE: u32 = 1;
/// 欄の位置: dwFlags・pszTemplate・pszIcon・pszTitle・pfnCallback (次の語が pcRefParent)・pszHeaderTitle・pszHeaderSubTitle。
const AT_FLAGS: u32 = 4;
const AT_TEMPLATE: u32 = 12;
const AT_ICON: u32 = 16;
const AT_TITLE: u32 = 20;
const AT_CALLBACK: u32 = 32;
const AT_HEADING: u32 = 40;
const AT_SUBHEADING: u32 = 44;
/// 資源の番号の最大 (IS_INTRESOURCE)。
const LARGEST_NUMBER: u32 = 0xFFFF;

/// 壊すときに使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Duties {
    /// dwFlags。
    flags: u32,
    /// pfnCallback。
    callback: u32,
    /// pcRefParent。
    references: u32,
}

impl Duties {
    /// 呼び返しを呼ぶなら、その番地。
    ///
    /// # 契約
    /// - 拒む: PSP_USECALLBACK の旗が無いか、番地が 0 なら `None`
    /// - 後: その番地 @kani(sheet_page_calls) @test(sake::guests proppagew::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの値はどれでも
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    const fn call(&self) -> Option<u32> {
        if self.flags & PSP_USECALLBACK != 0 && self.callback != 0 { Some(self.callback) } else { None }
    }

    /// 親の数を足し引きするなら、その番地。
    ///
    /// # 契約
    /// - 拒む: PSP_USEREFPARENT の旗が無いか、番地が 0 なら `None`
    /// - 後: その番地 @kani(sheet_page_calls) @test(sake::guests proppagew::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの値はどれでも
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    const fn counted(&self) -> Option<u32> {
        if self.flags & PSP_USEREFPARENT != 0 && self.references != 0 { Some(self.references) } else { None }
    }
}

/// 作ったページ一つの覚え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct SheetPage {
    /// 文字列の写しのブロック。
    texts: Vec<u32>,
    /// A で作ったページの、作ったときの欄 (W は壊すときに写しから読む)。
    kept: Option<Duties>,
}

/// 渡された大きさ `size` と旗 `flags` でページを作るか。
///
/// # 契約
/// - 後: 大きさが 40 から 4096 で、旗が下の 19 ビットに収まれば真 @kani(sheet_page_shape) @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも
#[flux_rs::spec(fn(u32, u32) -> bool)]
const fn acceptable(size: u32, flags: u32) -> bool {
    SMALLEST <= size && size <= LARGEST && flags & !FLAGS_KNOWN == 0
}

/// 旗 `flags` で写す文字列の欄の位置 (使わない所は `None`)。
///
/// # 契約
/// - 後: ひな型は PSP_DLGINDIRECT が無ければ、アイコン・題名・見出し・小見出しは旗があれば。欄は大きさ 48 までに収まる @kani(sheet_page_shape) @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも
#[flux_rs::spec(fn(u32) -> [Option<u32>; 5])]
const fn text_fields(flags: u32) -> [Option<u32>; 5] {
    [
        if flags & PSP_DLGINDIRECT == 0 { Some(AT_TEMPLATE) } else { None },
        if flags & PSP_USEICONID != 0 { Some(AT_ICON) } else { None },
        if flags & PSP_USETITLE != 0 { Some(AT_TITLE) } else { None },
        if flags & PSP_USEHEADERTITLE != 0 { Some(AT_HEADING) } else { None },
        if flags & PSP_USEHEADERSUBTITLE != 0 { Some(AT_SUBHEADING) } else { None },
    ]
}

/// CreatePropertySheetPage (A と同じ働きの、別の番地の関数)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: ANSI の文字列の写しを持つページ @test(sake::guests proppagen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn create_property_sheet_page(ctx: &mut Ctx<'_, '_, Comctl32>, (source,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreatePropertySheetPage", source, false)
}

/// CreatePropertySheetPageA。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: ANSI の文字列の写しを持つページ @test(sake::guests proppage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn create_property_sheet_page_a(ctx: &mut Ctx<'_, '_, Comctl32>, (source,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreatePropertySheetPageA", source, false)
}

/// CreatePropertySheetPageW。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: UTF-16 の文字列の写しを持つページ @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn create_property_sheet_page_w(ctx: &mut Ctx<'_, '_, Comctl32>, (source,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreatePropertySheetPageW", source, true)
}

/// PROPSHEETPAGE `source` の写しのページを作る (`wide` なら文字列は UTF-16)。
///
/// # 契約
/// - 拒む: 大きさに入らない見出しの旗、読めない文字列、取れないヒープは `Unsupported`。kome の失敗は `End`。読めない構造体と書けない親の数はアクセス違反の答え
/// - 後: [`acceptable`] でなければ 0。他は写しを作り、親の数を 1 足し、大きさが 40 より大きければ PSPCB_ADDREF を呼び、ハンドルを返す。最後のエラーは変えない @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Va, bool) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, source: Va, wide: bool) -> Result<Reply, End> {
    let [size, flags] = match ctx.read_or_raise::<[u32; 2]>(source)? {
        Ok(words) => words,
        Err(raise) => return Ok(raise),
    };
    if !acceptable(size, flags) {
        return Ok(Reply::Return(0));
    }
    let [callback, references] = match ctx.read_or_raise::<[u32; 2]>(Va::new(source.get().wrapping_add(AT_CALLBACK)))? {
        Ok(words) => words,
        Err(raise) => return Ok(raise),
    };
    let duties = Duties { flags, callback, references };
    let mut copy = read_bytes(ctx.process(), ctx.env(), source.get(), Length::Counted(size))?.ok_or(unsupported(api, Comctl32Case::UnreadablePage))?;
    let mut texts = Vec::new();
    for at in text_fields(flags).into_iter().flatten() {
        let field = word_at(&mut copy, at).ok_or(unsupported(api, Comctl32Case::HeadingOutsidePage))?;
        let text = u32::from_le_bytes(*field);
        if text > LARGEST_NUMBER {
            let bytes = text_bytes(ctx, text, wide)?.ok_or(unsupported(api, Comctl32Case::UnreadablePage))?;
            let block = block_of(ctx, api, &bytes)?;
            *field = block.to_le_bytes();
            texts.push(block);
        }
    }
    if wide && let Some(field) = word_at(&mut copy, AT_FLAGS) {
        *field = (flags & FLAGS_WIDE).to_le_bytes();
    }
    if let Some(count) = duties.counted()
        && let Err(raise) = add(ctx, count, 1)?
    {
        return Ok(raise);
    }
    let mut block = vec![0; crate::guest::host_len(PAGE_HEAD)];
    block.append(&mut copy);
    let page = block_of(ctx, api, &block)?;
    ctx.dll_mut().pages.insert(page, SheetPage { texts, kept: (!wide).then_some(duties) });
    Ok(match duties.call() {
        Some(target) if size > SMALLEST => call(target, PSPCB_ADDREF, page, Then::Value(page)),
        _ => Reply::Return(page),
    })
}

/// DestroyPropertySheetPage。
///
/// # 契約
/// - 拒む: 作ったページでないハンドルは `Unsupported`。kome の失敗は `End`
/// - 後: 呼び返しがあれば PSPCB_RELEASE を呼び、続きは [`released`]。無ければすぐ [`released`] @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`released`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (u32,)) -> Result<Reply, End>)]
fn destroy_property_sheet_page(ctx: &mut Ctx<'_, '_, Comctl32>, (page,): (u32,)) -> Result<Reply, End> {
    let duties = duties_of(ctx, page)?;
    match duties.call() {
        Some(target) => Ok(call(target, PSPCB_RELEASE, page, Then::SheetPage(page))),
        None => released(ctx, page),
    }
}

/// PSPCB_RELEASE の呼び返しが戻った後の、ページ `page` の片付け。
///
/// # 契約
/// - 拒む: 呼び返しが壊したページは `Unsupported`。kome の失敗は `End`。書けない親の数はアクセス違反の答え
/// - 後: 親の数を 1 引き、写しと文字列を返して TRUE。最後のエラーは変えない @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 親の数を書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32) -> Result<Reply, End>)]
pub(in crate::win) fn released(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<Reply, End> {
    let duties = duties_of(ctx, page)?;
    if let Some(count) = duties.counted()
        && let Err(raise) = add(ctx, count, u32::MAX)?
    {
        return Ok(raise);
    }
    if let Some(known) = ctx.dll_mut().pages.remove(&page) {
        for block in known.texts.into_iter().chain([page]) {
            needs::heap_free(ctx, block);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// ページ `page` を壊すときに使う欄。
///
/// # 契約
/// - 拒む: 作ったページでないハンドルは `Unsupported`。kome の失敗は `End`
/// - 後: A のページは作ったときの欄、W のページは写しの今の欄 @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写しを読む途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32) -> Result<Duties, End>)]
fn duties_of(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<Duties, End> {
    const API: &str = "DestroyPropertySheetPage";
    let known = ctx.dll().pages.get(&page).ok_or(unsupported(API, Comctl32Case::UnknownPage))?;
    if let Some(kept) = known.kept {
        return Ok(kept);
    }
    let copy = page.wrapping_add(PAGE_HEAD);
    let flags = ctx.read_or_raise::<[u32; 1]>(Va::new(copy.wrapping_add(AT_FLAGS)))?;
    let rest = ctx.read_or_raise::<[u32; 2]>(Va::new(copy.wrapping_add(AT_CALLBACK)))?;
    match (flags, rest) {
        (Ok([flags]), Ok([callback, references])) => Ok(Duties { flags, callback, references }),
        (Err(_), _) | (_, Err(_)) => Err(unsupported(API, Comctl32Case::UnknownPage)),
    }
}

/// 写し `page` を渡して呼び返し `target` に `message` を知らせる。
///
/// # 契約
/// - 後: 引数はウィンドウ 0・知らせ・写しの番地 @test(sake::guests proppage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの番地はどの値でも
#[flux_rs::spec(fn(u32, u32, u32, Then) -> Reply)]
fn call(target: u32, message: u32, page: u32, then: Then) -> Reply {
    let args = vec![Arg::Value(0), Arg::Value(message), Arg::Value(page.wrapping_add(PAGE_HEAD))];
    Reply::Call(Callback { target, args, then })
}

/// 番地 `count` の数に `by` を足す (32 ビットで回る)。
///
/// # 契約
/// - 拒む: kome の失敗は `End`。読み書きできない番地はアクセス違反の答え
/// - 後: 数が `by` だけ増える @test(sake::guests proppage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32, u32) -> Result<Result<(), Reply>, End>)]
fn add(ctx: &mut Ctx<'_, '_, Comctl32>, count: u32, by: u32) -> Result<Result<(), Reply>, End> {
    match ctx.read_or_raise::<[u32; 1]>(Va::new(count))? {
        Ok([value]) => ctx.write_or_raise(Va::new(count), &value.wrapping_add(by).to_le_bytes()),
        Err(raise) => Ok(Err(raise)),
    }
}

/// 写し `copy` の `at` バイト目の語。
///
/// # 契約
/// - 拒む: 写しの外なら `None`
/// - 後: 4 バイトの欄
/// - 変える: copy
///
/// 篩型で絞らない: 位置はどの値でも (外なら拒む)
#[flux_rs::spec(fn(&mut [u8], u32) -> Option<&mut [u8; 4]>)]
fn word_at(copy: &mut [u8], at: u32) -> Option<&mut [u8; 4]> {
    copy.get_mut(crate::guest::host_len(at)..)?.first_chunk_mut()
}

/// 文字列 `text` の、終わりの 0 までのバイト (`wide` なら UTF-16)。
///
/// # 契約
/// - 拒む: 読めなければ `None`。kome の失敗は `End`
/// - 後: 終わりの 0 を含む @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32, bool) -> Result<Option<Vec<u8>>, End>)]
fn text_bytes(ctx: &mut Ctx<'_, '_, Comctl32>, text: u32, wide: bool) -> Result<Option<Vec<u8>>, End> {
    if wide {
        let units = read_units(ctx.process(), ctx.env(), text, Length::Terminated)?;
        Ok(units.map(|units| units.iter().flat_map(|unit| unit.to_le_bytes()).collect()))
    } else {
        read_bytes(ctx.process(), ctx.env(), text, Length::Terminated)
    }
}

/// `bytes` の写しのヒープのブロック。
///
/// # 契約
/// - 拒む: 取れないヒープは `Unsupported`。kome の失敗は `End`
/// - 後: `bytes` を書いた新しいブロックの番地 @test(sake::guests proppage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: 列はどの長さでも (大きさを確かめて写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &[u8]) -> Result<u32, End>)]
fn block_of(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bytes: &[u8]) -> Result<u32, End> {
    let size = u32::try_from(bytes.len()).map_err(|_| unsupported(api, Comctl32Case::OutOfHeap))?;
    let block = needs::heap_alloc(ctx, size)?.ok_or(unsupported(api, Comctl32Case::OutOfHeap))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(api, Comctl32Case::OutOfHeap)?;
    Ok(block)
}
