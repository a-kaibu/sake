//! プロパティシートの本体 (comctl32 の `PropertySheetA`)。
//!
//! シートは user32 の `DialogBoxIndirectParamA` で開くモーダルのダイアログで、手続きは comctl32 の `PropSheetDlgProc`。枠のひな形
//! ([`sake_comctl32_core::sheet::template`]) は PSCB_PRECREATE の呼び返しへ書き換えられる形で渡し、タブのコントロールは
//! WM_INITDIALOG で作る。その後、始めのページを user32 の `CreateDialogIndirectParamA` で作り、ページの大きさに合わせてシートと
//! 子を置き直して PSN_SETACTIVE を送る。順は Windows 実機 (guest/sheetinit.golden・guest/sheetpage.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::{Api, Dll, TRUE, api, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::codepage::{Length, read_bytes, read_units};
use sake::win::kernel32::codepage;
use sake::win::leaf;
use sake_comctl32_core::sheet::{layout, template};
use sake_save::Save;

mod activation;
mod apply;
mod closing;
mod messages;
mod opening;
mod placing;
mod state;
mod switching;

use activation::{activate, choose};
use apply::{apply_now, changed, current};
use closing::*;
use messages::*;
use placing::*;
use switching::{switch, uncovered};
pub use state::{After, Closing, Frame, Open, Sheet, Slot, Switch};
use state::Notice;

use crate::cases::Comctl32Case;
use crate::sheet::{block_of, copy_of, wide_of};
use crate::{Comctl32, Next};

pub static APIS: [Api; 3] = [
    api!(Comctl32, "PropertySheet", property_sheet_a),
    api!(Comctl32, "PropertySheetA", property_sheet_a),
    api!(Comctl32, "PropertySheetW", property_sheet_w),
];

/// 呼んだ関数の戻りを待つ段 (役割ごとのモジュールの段)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// [`opening`] の段。
    #[save(1)]
    Opening(#[save(1)] opening::Stage),
    /// [`placing`] の段。
    #[save(2)]
    Placing(#[save(1)] placing::Stage),
    /// [`activation`] の段。
    #[save(3)]
    Activation(#[save(1)] activation::Stage),
    /// [`closing`] の段。
    #[save(4)]
    Closing(#[save(1)] closing::Stage),
    /// [`apply`] の段。
    #[save(5)]
    Apply(#[save(1)] apply::Stage),
    /// [`switching`] の段。
    #[save(6)]
    Switching(#[save(1)] switching::Stage),
}

impl From<opening::Stage> for Stage {
    fn from(stage: opening::Stage) -> Self {
        Stage::Opening(stage)
    }
}

impl From<placing::Stage> for Stage {
    fn from(stage: placing::Stage) -> Self {
        Stage::Placing(stage)
    }
}

impl From<activation::Stage> for Stage {
    fn from(stage: activation::Stage) -> Self {
        Stage::Activation(stage)
    }
}

impl From<closing::Stage> for Stage {
    fn from(stage: closing::Stage) -> Self {
        Stage::Closing(stage)
    }
}

impl From<apply::Stage> for Stage {
    fn from(stage: apply::Stage) -> Self {
        Stage::Apply(stage)
    }
}

impl From<switching::Stage> for Stage {
    fn from(stage: switching::Stage) -> Self {
        Stage::Switching(stage)
    }
}


/// user32 の関数 `name` を引数 `args` で呼び、戻ったら `stage` を続ける。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: impl Into<Stage>) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    Ok(call(target, args, stage))
}

fn call(target: u32, args: Vec<u32>, stage: impl Into<Stage>) -> Reply {
    let args = args.into_iter().map(Arg::Value).collect();
    Reply::Call(Callback { target, args, then: after(stage) })
}

fn after(stage: impl Into<Stage>) -> Then {
    leaf::then::<Comctl32>(&Next::Sheet(stage.into()))
}

/// `address` の 4 バイトの語を `N` 個。読めなければ `End`。
fn words<const N: usize>(ctx: &mut Ctx<'_, '_, Comctl32>, address: u32) -> Result<[u32; N], End>
where
    [u32; N]: sake::win::abi::Layout,
{
    match ctx.read_or_raise::<[u32; N]>(Va::new(address))? {
        Ok(words) => Ok(words),
        Err(_) => Err(unsupported(API, Comctl32Case::SheetShape)),
    }
}

/// PropertySheetA(header)。
///
/// # 契約
/// - 拒む: [`open_sheet`] の拒むもの
/// - 後: A のページのシートを開く @test(sake::guests sheetinit::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn property_sheet_a(ctx: &mut Ctx<'_, '_, Comctl32>, (header,): (Va,)) -> Result<Reply, End> {
    open_sheet(ctx, header, false)
}

/// PropertySheetW(header)。
///
/// # 契約
/// - 拒む: [`open_sheet`] の拒むもの
/// - 後: 題名とタブの見出しとページが UTF-16 のシートを開く。枠のダイアログは ANSI @test(sake::guests sheetwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn property_sheet_w(ctx: &mut Ctx<'_, '_, Comctl32>, (header,): (Va,)) -> Result<Reply, End> {
    open_sheet(ctx, header, true)
}

/// PROPSHEETHEADER `header` のシートを開く (`wide` は PropertySheetW)。
///
/// # 契約
/// - 拒む: 測った形 (持ち主の無い、PSH_USECALLBACK だけの、ハンドルのページ) の他と、シートと違う A・W のページなら `End`
/// - 後: 枠のひな形を作り、PSCB_PRECREATE を呼ぶ @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ひな形のブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Va, bool) -> Result<Reply, End>)]
fn open_sheet(ctx: &mut Ctx<'_, '_, Comctl32>, header: Va, wide: bool) -> Result<Reply, End> {
    let [_size, flags, parent, instance, _icon, caption, pages, start, list, callback] = words::<10>(ctx, header.get())?;
    if flags != PSH_USECALLBACK || parent != 0 || callback == 0 {
        return Err(unsupported(API, Comctl32Case::SheetShape));
    }
    if pages == 0 || start != 0 {
        return Err(unsupported(API, Comctl32Case::SheetPages));
    }
    // シートの大きさは始めのページから決める。大きさの違うページの混じる形は測っていない。
    let mut copies = Vec::new();
    for handle in handles(ctx, list, pages)? {
        if wide_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))? != wide {
            return Err(unsupported(API, Comctl32Case::MixedPages));
        }
        copies.push(copy_of(ctx, handle).ok_or(unsupported(API, Comctl32Case::UnknownPage))?);
    }
    let page = copies.first().copied().ok_or(unsupported(API, Comctl32Case::SheetPages))?;
    let size = extent_of(ctx, page)?;
    for copy in copies {
        if extent_of(ctx, copy)? != size {
            return Err(unsupported(API, Comctl32Case::SheetPages));
        }
    }
    let block = block_of(ctx, API, &template::frame())?;
    let sheet = Sheet { instance, caption, callback, page, list, pages, wide };
    Ok(call(callback, vec![0, PSCB_PRECREATE, block], opening::Stage::Precreated { sheet, block }))
}

/// シートのダイアログの手続き。下の他は DefDlgProc に任せる (FALSE を返す)。
///
/// # 契約
/// - 拒む: WM_INITDIALOG の欄が読めないか、PSBTN_OK・PSBTN_CANCEL・PSBTN_APPLYNOW の PSM_PRESSBUTTON と PSM_CHANGED・PSM_GETCURRENTPAGEHWND・ハンドルを渡さない PSM_SETCURSEL の他の PSM のメッセージ (測っていない) なら `End`
/// - 後: WM_INITDIALOG は題名を置き、タブを作り、PSCB_INITIALIZED を呼ぶ @test(sake::guests sheetinit::the_default_host_matches_windows)。PSM_PRESSBUTTON の OK は今のページへ PSN_KILLACTIVE を送る @test(sake::guests sheetone::the_default_host_matches_windows)。Cancel は PSN_QUERYCANCEL を送る @test(sake::guests sheetcancel::the_default_host_matches_windows)。OK と Cancel の WM_COMMAND も同じ @test(sake::guests sheetcommand::the_default_host_matches_windows)。適用はシートを開いたまま今のページを見せ直す @test(sake::guests sheetapply::the_default_host_matches_windows)。PSM_SETCURSEL はページを切り替える @test(sake::guests sheettabs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn sheet_dialog_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match message.0 {
        WM_INITDIALOG => {}
        // ページの見せ隠しの間の背景の消去は、WM_CTLCOLORDLG を送らずに 0 を答える (guest/sheettabs.golden の erased 0)。
        WM_ERASEBKGND if ctx.dll().sheets.get(&hwnd.0).is_some_and(|open| open.switching) => return Ok(Reply::Return(TRUE)),
        // 切り替えで隠したページには、次の描画の消去の前に WM_NCPAINT が届く (guest/sheettabs.golden)。
        WM_PAINT if ctx.dll().sheets.get(&hwnd.0).is_some_and(|open| open.hidden != 0) => return uncovered(ctx, hwnd.0),
        PSM_PRESSBUTTON if wparam.0 == PSBTN_OK => return accept(ctx, hwnd.0),
        PSM_PRESSBUTTON if wparam.0 == PSBTN_CANCEL => return cancel(ctx, hwnd.0),
        PSM_SETCURSEL if lparam.0 == 0 => return switch(ctx, hwnd.0, wparam.0),
        PSM_PRESSBUTTON if wparam.0 == PSBTN_APPLYNOW => return apply_now(ctx, hwnd.0),
        PSM_CHANGED => return changed(ctx, hwnd.0, wparam.0),
        PSM_GETCURRENTPAGEHWND => return current(ctx, hwnd.0),
        PSM_FIRST..=PSM_LAST => return Err(unsupported(API, Comctl32Case::SheetMessage)),
        // ボタンの BN_CLICKED は、同じボタンの PSM_PRESSBUTTON と同じ順で閉じる。
        WM_COMMAND if wparam.0 == IDOK => return accept(ctx, hwnd.0),
        WM_COMMAND if wparam.0 == IDCANCEL => return cancel(ctx, hwnd.0),
        _ => return Ok(Reply::Return(0)),
    }
    let [instance, caption, callback, page, list, pages, wide] = words::<7>(ctx, lparam.0)?;
    let hwnd = hwnd.0;
    let sheet = Sheet { instance, caption, callback, page, list, pages, wide: wide != 0 };
    title_sheet(ctx, sheet, hwnd)
}

/// シート `hwnd` に題名を置く。枠のダイアログは ANSI (guest/sheetwide.golden の unicode の行) なので、W の題名は既定の ANSI
/// コードページのブロックに変えて渡す。
///
/// # 契約
/// - 拒む: W の題名が読めないか、既定の ANSI コードページにできなければ `End`
/// - 後: SetWindowTextA の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Sheet, u32) -> Result<Reply, End>)]
fn title_sheet(ctx: &mut Ctx<'_, '_, Comctl32>, sheet: Sheet, hwnd: u32) -> Result<Reply, End> {
    let (caption, held) = if sheet.wide {
        let units = read_units(ctx.process(), ctx.env(), sheet.caption, Length::Terminated)?;
        let code_page = ctx.core().code_page;
        let mut bytes = units.and_then(|units| codepage::ansi(&units, code_page)).ok_or(unsupported(API, Comctl32Case::CaptionNotAnsi))?;
        bytes.push(0);
        let block = block_of(ctx, API, &bytes)?;
        (block, block)
    } else {
        (sheet.caption, 0)
    };
    user32(ctx, "SetWindowTextA", vec![hwnd, caption], opening::Stage::Titled { sheet, hwnd, held })
}

/// phpage の配列 `list` の `count` 個のハンドル。
///
/// # 契約
/// - 拒む: 読めない配列は `End`
fn handles(ctx: &mut Ctx<'_, '_, Comctl32>, list: u32, count: u32) -> Result<Vec<u32>, End> {
    let mut handles = Vec::new();
    let mut at = list;
    for _ in 0..count {
        let [handle] = words::<1>(ctx, at)?;
        handles.push(handle);
        at = at.wrapping_add(4);
    }
    Ok(handles)
}

/// ページの写し `page` のひな形の大きさ (cx と cy の 4 バイト)。
fn extent_of(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<u32, End> {
    let [_, _, _, pointer, ..] = page_fields(ctx, page)?;
    let [size] = words::<1>(ctx, pointer.wrapping_add(14))?;
    Ok(size)
}

/// 開いているシート `hwnd`。
fn open_of(ctx: &Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Open, End> {
    ctx.dll().sheets.get(&hwnd).cloned().ok_or(unsupported(API, Comctl32Case::SheetMessage))
}

/// `from` 番目からのウィンドウのある始めのページ (番号とウィンドウ)。
fn created_from(open: &Open, from: u32) -> Option<(u32, u32)> {
    let mut index = 0_u32;
    for page in &open.pages {
        if index >= from && page.window != 0 {
            return Some((index, page.window));
        }
        index = index.saturating_add(1);
    }
    None
}

/// `end` 番目より前のウィンドウのある終わりのページ (番号とウィンドウ)。
fn created_before(open: &Open, end: u32) -> Option<(u32, u32)> {
    let mut index = 0_u32;
    let mut found = None;
    for page in &open.pages {
        if index < end && page.window != 0 {
            found = Some((index, page.window));
        }
        index = index.saturating_add(1);
    }
    found
}

/// 呼んだ関数が `result` を返した後の `stage` を、役割のモジュールで続ける。
///
/// # 契約
/// - 拒む: 測っていない形 (部品を変えたひな形、ページの生成) なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Opening(stage) => opening::resumed(ctx, stage, result),
        Stage::Placing(stage) => placing::resumed(ctx, stage, result),
        Stage::Activation(stage) => activation::resumed(ctx, stage, result),
        Stage::Closing(stage) => closing::resumed(ctx, stage, result),
        Stage::Apply(stage) => apply::resumed(ctx, stage, result),
        Stage::Switching(stage) => switching::resumed(ctx, stage, result),
    }
}
