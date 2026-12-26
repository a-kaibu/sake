//! プロパティシートの本体 (comctl32 の `PropertySheetA`)。
//!
//! シートは user32 の `DialogBoxIndirectParamA` で開くモーダルのダイアログで、手続きは comctl32 の `PropSheetDlgProc`。枠のひな形
//! ([`sake_comctl32_core::sheet::template`]) は PSCB_PRECREATE の呼び返しへ書き換えられる形で渡し、タブのコントロールは
//! WM_INITDIALOG で作る。順は Windows 実機 (guest/sheetinit.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::{Length, read_bytes};
use sake::win::leaf;
use sake_comctl32_core::sheet::{layout, template};
use sake_save::Save;

use crate::cases::Comctl32Case;
use crate::sheet::block_of;
use crate::{Comctl32, Next};

const API: &str = "PropertySheetA";
/// PSH_USECALLBACK。
const PSH_USECALLBACK: u32 = 0x0100;
/// PSCB_INITIALIZED。
const PSCB_INITIALIZED: u32 = 1;
/// PSCB_PRECREATE。
const PSCB_PRECREATE: u32 = 2;
/// WM_INITDIALOG。
const WM_INITDIALOG: u32 = 0x0110;
/// WM_SETFONT。
const WM_SETFONT: u32 = 0x0030;
/// WM_GETFONT。
const WM_GETFONT: u32 = 0x0031;
/// WS_EX_NOPARENTNOTIFY。
const WS_EX_NOPARENTNOTIFY: u32 = 0x0004;
/// タブのコントロールのクラス。
const TAB_CLASS: &[u8] = b"SysTabControl32\0";

pub static APIS: [Api; 2] = [
    api!(Comctl32, "PropertySheetA", property_sheet_a),
    api!(Comctl32, "PropSheetDlgProc", sheet_dialog_proc),
];

/// PROPSHEETHEADERA の、後で使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sheet {
    /// hInstance。
    #[save(1)]
    instance: u32,
    /// pszCaption。
    #[save(2)]
    caption: u32,
    /// pfnCallback。
    #[save(3)]
    callback: u32,
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSCB_PRECREATE が戻った。`block` は枠のひな形。
    #[save(1)]
    Precreated {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        block: u32,
    },
    /// DialogBoxIndirectParamA が戻った。`block` は枠のひな形、`cookie` は WM_INITDIALOG へ渡した欄。
    #[save(2)]
    Closed {
        #[save(1)]
        block: u32,
        #[save(2)]
        cookie: u32,
    },
    /// SetWindowTextA が戻った。
    #[save(3)]
    Titled {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// MapDialogRect が戻った。`rect` はタブの長方形。
    #[save(4)]
    Mapped {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        rect: u32,
    },
    /// CreateWindowExA がタブを作った。`class` はクラスの名前。
    #[save(5)]
    Tabbed {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        class: u32,
    },
    /// ダイアログの WM_GETFONT が戻った。
    #[save(6)]
    Fonted {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
        #[save(3)]
        tab: u32,
    },
    /// タブの WM_SETFONT が戻った。
    #[save(7)]
    Ready {
        #[save(1)]
        sheet: Sheet,
        #[save(2)]
        hwnd: u32,
    },
    /// PSCB_INITIALIZED が戻った。
    #[save(8)]
    Initialized,
}

/// user32 の関数 `name` を引数 `args` で呼び、戻ったら `stage` を続ける。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はゲストの値 (写すだけ)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    Ok(call(target, args, stage))
}

fn call(target: u32, args: Vec<u32>, stage: Stage) -> Reply {
    let args = args.into_iter().map(Arg::Value).collect();
    Reply::Call(Callback { target, args, then: after(stage) })
}

fn after(stage: Stage) -> Then {
    leaf::then::<Comctl32>(&Next::Sheet(stage))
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
/// - 拒む: 測った形 (持ち主の無い、PSH_USECALLBACK だけの、ハンドルのページ) の他なら `End`
/// - 後: 枠のひな形を作り、PSCB_PRECREATE を呼ぶ @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ひな形のブロックを取った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn property_sheet_a(ctx: &mut Ctx<'_, '_, Comctl32>, (header,): (Va,)) -> Result<Reply, End> {
    let [_size, flags, parent, instance, _icon, caption, pages, _start, _list, callback] = words::<10>(ctx, header.get())?;
    if flags != PSH_USECALLBACK || parent != 0 || pages == 0 || callback == 0 {
        return Err(unsupported(API, Comctl32Case::SheetShape));
    }
    let block = block_of(ctx, API, &template::frame())?;
    let sheet = Sheet { instance, caption, callback };
    Ok(call(callback, vec![0, PSCB_PRECREATE, block], Stage::Precreated { sheet, block }))
}

/// シートのダイアログの手続き。WM_INITDIALOG の他は DefDlgProc に任せる (FALSE を返す)。
///
/// # 契約
/// - 拒む: WM_INITDIALOG の欄が読めなければ `End`
/// - 後: WM_INITDIALOG は題名を置き、タブを作り、PSCB_INITIALIZED を呼ぶ @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn sheet_dialog_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, _wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    if message.0 != WM_INITDIALOG {
        return Ok(Reply::Return(0));
    }
    let [instance, caption, callback] = words::<3>(ctx, lparam.0)?;
    let hwnd = hwnd.0;
    let sheet = Sheet { instance, caption, callback };
    user32(ctx, "SetWindowTextA", vec![hwnd, caption], Stage::Titled { sheet, hwnd })
}

/// 呼んだ関数が `result` を返した後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形 (部品を変えたひな形、ページの生成) なら `End`
/// - 後: 次の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しの途中で止まる
///
/// 篩型で絞らない: 戻り値はどの値でも (写すだけ)
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Precreated { sheet, block } => {
            let length = u32::try_from(template::frame().len()).map_err(|_| unsupported(API, Comctl32Case::OutOfHeap))?;
            let found = read_bytes(ctx.process(), ctx.env(), block, Length::Counted(length))?
                .ok_or(unsupported(API, Comctl32Case::SheetShape))?;
            let dialog = template::without_tab(&found).ok_or(unsupported(API, Comctl32Case::SheetChangedItems))?;
            sake::win::abi::Guest::or_unsupported(abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &dialog), API, Comctl32Case::OutOfHeap)?;
            let cookie = block_of(ctx, API, &[sheet.instance, sheet.caption, sheet.callback].map(u32::to_le_bytes).concat())?;
            let proc = ctx.whole().0.api_gate(Dll::Comctl32, "PropSheetDlgProc")?;
            user32(ctx, "DialogBoxIndirectParamA", vec![sheet.instance, block, 0, proc, cookie], Stage::Closed { block, cookie })
        }
        Stage::Closed { block, cookie } => {
            for taken in [block, cookie] {
                ctx.heap_return(taken, "プロパティシートの枠のブロック")?;
            }
            Ok(Reply::Return(result))
        }
        Stage::Titled { sheet, hwnd } => {
            let rect = block_of(ctx, API, &template::TAB_UNITS.map(u32::to_le_bytes).concat())?;
            user32(ctx, "MapDialogRect", vec![hwnd, rect], Stage::Mapped { sheet, hwnd, rect })
        }
        Stage::Mapped { sheet, hwnd, rect } => {
            let [left, top, right, bottom] = words::<4>(ctx, rect)?.map(u32::cast_signed);
            ctx.heap_return(rect, "タブの長方形")?;
            let area = layout::area_of(layout::Edges { left, top, right, bottom });
            let class = block_of(ctx, API, TAB_CLASS)?;
            // クラスの名前の終わりの 0 を、空の題名にする。
            let empty = class.wrapping_add(15);
            let args = vec![
                WS_EX_NOPARENTNOTIFY, class, empty, template::TAB_STYLE, area.x.cast_unsigned(), area.y.cast_unsigned(),
                area.size.width.cast_unsigned(), area.size.height.cast_unsigned(), hwnd, template::TAB_ID, sheet.instance, 0,
            ];
            user32(ctx, "CreateWindowExA", args, Stage::Tabbed { sheet, hwnd, class })
        }
        Stage::Tabbed { sheet, hwnd, class } => {
            ctx.heap_return(class, "タブのクラスの名前")?;
            user32(ctx, "SendMessageA", vec![hwnd, WM_GETFONT, 0, 0], Stage::Fonted { sheet, hwnd, tab: result })
        }
        Stage::Fonted { sheet, hwnd, tab } => user32(ctx, "SendMessageA", vec![tab, WM_SETFONT, result, 0], Stage::Ready { sheet, hwnd }),
        Stage::Ready { sheet, hwnd } => Ok(call(sheet.callback, vec![hwnd, PSCB_INITIALIZED, 0], Stage::Initialized)),
        Stage::Initialized => Err(unsupported(API, Comctl32Case::SheetPages)),
    }
}
