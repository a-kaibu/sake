//! プロパティシートのページ (comctl32 の `CreatePropertySheetPage` と `DestroyPropertySheetPage`)。
//!
//! Windows 実機 (808) で測った決まり (guest/proppage.h):
//! - ページは PROPSHEETPAGE の写しで、ハンドルは写しの 8 バイト前。受け取る dwSize は 40 (PROPSHEETPAGEA_V1_SIZE) から 4096、旗は下の 19 ビット
//!   まで。他は 0 を返し、最後のエラーは変えない。
//! - 文字列の欄は、旗で使うものだけを写しに替える (0xFFFF 以下の値は資源の番号なのでそのまま)。
//! - 呼び返しは PSPCB_ADDREF と PSPCB_RELEASE で、写しを渡す。ADDREF は dwSize が 40 より大きいときだけ。答えは使わない。
//! - W の写しの旗は下の 14 ビットだけになり、壊すときは写しの欄に従う。A の写しは渡したままの旗を見せ、壊すときは作ったときの欄に従う。


use sake_save::Save;
use sake::win::args::PropertyPage;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::callback::{Arg, Callback, Then};
use crate::Next;
use sake_comctl32_core::sheet::{AT_CALLBACK, AT_FLAGS, Duties, Header, SMALLEST, acceptable, text_fields};
use sake::win::leaf;
use crate::cases::Comctl32Case;
use crate::Comctl32;
use sake::win::ctx::Ctx;
use sake_kernel32::codepage::{Length, read_bytes, read_units};

/// プロパティシートのページの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "CreatePropertySheetPage", create_property_sheet_page),
    api!(Comctl32, "CreatePropertySheetPageA", create_property_sheet_page_a),
    api!(Comctl32, "CreatePropertySheetPageW", create_property_sheet_page_w),
    api!(Comctl32, "DestroyPropertySheetPage", destroy_property_sheet_page),
];

/// 写しの前の、ページの見出しの長さ (ハンドルは見出しの番地)。
const PAGE_HEAD: u32 = 8;
/// W の写しに残る旗。
const FLAGS_WIDE: u32 = 0x0000_3FFF;
/// PSPCB_ADDREF・PSPCB_RELEASE。
const PSPCB_ADDREF: u32 = 0;
const PSPCB_RELEASE: u32 = 1;
/// 資源の番号の最大 (IS_INTRESOURCE)。
const LARGEST_NUMBER: u32 = 0xFFFF;

/// 作ったページ一つの覚え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) struct SheetPage {
    /// 文字列の写しのブロック。
    #[save(1)]
    texts: Vec<u32>,
    /// A で作ったページの、作ったときの欄 (W は壊すときに写しから読む)。
    #[save(2)]
    kept: Option<Duties>,
}

/// CreatePropertySheetPage (A と同じ働きの、別の番地の関数)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: ANSI の文字列の写しを持つページ @test(sake::guests proppagen::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn create_property_sheet_page(ctx: &mut Ctx<'_, '_, Comctl32>, (source,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreatePropertySheetPage", source, false)
}

/// CreatePropertySheetPageA。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: ANSI の文字列の写しを持つページ @test(sake::guests proppage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn create_property_sheet_page_a(ctx: &mut Ctx<'_, '_, Comctl32>, (source,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreatePropertySheetPageA", source, false)
}

/// CreatePropertySheetPageW。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: UTF-16 の文字列の写しを持つページ @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn create_property_sheet_page_w(ctx: &mut Ctx<'_, '_, Comctl32>, (source,): (Va,)) -> Result<Reply, End> {
    create(ctx, "CreatePropertySheetPageW", source, true)
}

/// PROPSHEETPAGE `source` の写しのページを作る (`wide` なら文字列は UTF-16)。
///
/// # 契約
/// - 拒む: 大きさに入らない見出しの旗、読めない文字列、取れないヒープは `Unsupported`。kome の失敗は `End`。読めない構造体と書けない親の数はアクセス違反の答え
/// - 後: [`acceptable`] でなければ 0。他は写しを作り、親の数を 1 足し、大きさが 40 より大きければ PSPCB_ADDREF を呼び、ハンドルを返す。最後のエラーは変えない @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Va, bool) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, source: Va, wide: bool) -> Result<Reply, End> {
    let [size, flags] = match ctx.read_or_raise::<[u32; 2]>(source)? {
        Ok(words) => words,
        Err(raise) => return Ok(raise),
    };
    if !acceptable(Header { size, flags }) {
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
    let mut block = vec![0; sake::guest::host_len(PAGE_HEAD)];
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
/// - 失敗: 変えうる ctx — [`released`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (PropertyPage,)) -> Result<Reply, End>)]
fn destroy_property_sheet_page(ctx: &mut Ctx<'_, '_, Comctl32>, (page,): (PropertyPage,)) -> Result<Reply, End> {
    let duties = duties_of(ctx, page.0)?;
    match duties.call() {
        Some(target) => Ok(call(target, PSPCB_RELEASE, page.0, leaf::then::<Comctl32>(&Next::Released(page.0)))),
        None => released(ctx, page.0),
    }
}

/// 閉じるシートの持つ、写しが `copy` のページを壊す。呼び返しがあれば PSPCB_RELEASE を呼んで `then` を続ける。
///
/// # 契約
/// - 拒む: 作ったページでない写し、呼び返しの無いページ (シートで測っていない) は `Unsupported`
/// - 後: PSPCB_RELEASE の呼び返し。戻った後の片付けは [`released`] に写しの 8 バイト前のハンドルを渡す @test(sake::guests sheetone::the_default_host_matches_windows)
pub(crate) fn release_of(ctx: &mut Ctx<'_, '_, Comctl32>, copy: u32, then: Then) -> Result<Reply, End> {
    let page = handle_of(copy);
    let target = duties_of(ctx, page)?.call().ok_or(unsupported("PropertySheetA", Comctl32Case::SheetPageShape))?;
    Ok(call(target, PSPCB_RELEASE, page, then))
}

/// PSPCB_RELEASE の呼び返しが戻った後の、ページ `page` の片付け。
///
/// # 契約
/// - 拒む: 呼び返しが壊したページは `Unsupported`。kome の失敗は `End`。書けない親の数はアクセス違反の答え
/// - 後: 親の数を 1 引き、写しと文字列を返して TRUE。最後のエラーは変えない @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32) -> Result<Reply, End>)]
pub(crate) fn released(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<Reply, End> {
    let duties = duties_of(ctx, page)?;
    if let Some(count) = duties.counted()
        && let Err(raise) = add(ctx, count, u32::MAX)?
    {
        return Ok(raise);
    }
    if let Some(known) = ctx.dll_mut().pages.remove(&page) {
        for block in known.texts.into_iter().chain([page]) {
            ctx.heap_return(block, "プロパティシートのページのブロック")?;
        }
    }
    Ok(Reply::Return(TRUE))
}

/// ページ `page` を壊すときに使う欄。
///
/// # 契約
/// - 拒む: 作ったページでないハンドルは `Unsupported`。kome の失敗は `End`
/// - 後: A のページは作ったときの欄、W のページは写しの今の欄 @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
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

/// ハンドル `page` のページが CreatePropertySheetPageW のものか。
///
/// # 契約
/// - 拒む: 作ったページでなければ `None`
/// - 後: W で作ったページなら真 @test(sake::guests sheetwide::the_default_host_matches_windows)
pub(crate) fn wide_of(ctx: &Ctx<'_, '_, Comctl32>, page: u32) -> Option<bool> {
    ctx.dll().pages.get(&page).map(|page| page.kept.is_none())
}

/// ハンドル `page` のページの写し (PROPSHEETPAGE) の番地。
///
/// # 契約
/// - 拒む: 作ったページでなければ `None`
/// - 後: 写しの番地 @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(crate) fn copy_of(ctx: &Ctx<'_, '_, Comctl32>, page: u32) -> Option<u32> {
    ctx.dll().pages.contains_key(&page).then(|| page.wrapping_add(PAGE_HEAD))
}

/// 写し `copy` のページのハンドル。
pub(crate) const fn handle_of(copy: u32) -> u32 {
    copy.wrapping_sub(PAGE_HEAD)
}

/// 写し `page` を渡して呼び返し `target` に `message` を知らせる。
///
/// # 契約
/// - 後: 引数はウィンドウ 0・知らせ・写しの番地 @test(sake::guests proppage::the_default_host_matches_windows)
fn call(target: u32, message: u32, page: u32, then: Then) -> Reply {
    let args = vec![Arg::Value(0), Arg::Value(message), Arg::Value(page.wrapping_add(PAGE_HEAD))];
    Reply::Call(Callback { target, args, then })
}

/// 番地 `count` の数に `by` を足す (32 ビットで回る)。
///
/// # 契約
/// - 拒む: kome の失敗は `End`。読み書きできない番地はアクセス違反の答え
/// - 後: 数が `by` だけ増える @test(sake::guests proppage::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, u32, u32) -> Result<Result<(), Reply>, End>)]
fn add(ctx: &mut Ctx<'_, '_, Comctl32>, count: u32, by: u32) -> Result<Result<(), Reply>, End> {
    match ctx.read_or_raise::<[u32; 1]>(Va::new(count))? {
        Ok([value]) => ctx.write_or_raise(Va::new(count), &value.wrapping_add(by).to_le_bytes()),
        Err(raise) => Ok(Err(raise)),
    }
}

/// 写し `copy` の `at` バイト目の語。
#[flux_rs::spec(fn(&mut [u8], u32) -> Option<&mut [u8; 4]>)]
fn word_at(copy: &mut [u8], at: u32) -> Option<&mut [u8; 4]> {
    copy.get_mut(sake::guest::host_len(at)..)?.first_chunk_mut()
}

/// 文字列 `text` の、終わりの 0 までのバイト (`wide` なら UTF-16)。
///
/// # 契約
/// - 拒む: 読めなければ `None`。kome の失敗は `End`
/// - 後: 終わりの 0 を含む @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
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
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &[u8]) -> Result<u32, End>)]
pub(crate) fn block_of(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bytes: &[u8]) -> Result<u32, End> {
    let size = u32::try_from(bytes.len()).map_err(|_| unsupported(api, Comctl32Case::OutOfHeap))?;
    let block = ctx.heap_alloc(size)?.ok_or(unsupported(api, Comctl32Case::OutOfHeap))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(api, Comctl32Case::OutOfHeap)?;
    Ok(block)
}
