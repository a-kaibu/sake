//! モードレスのシート (PSH_MODELESS) と PSM_ISDIALOGMESSAGE (Windows 実機 guest/sheetmodeless.golden)。
//!
//! モードレスのシートは CreateDialogIndirectParam で作って見せ、そのハンドルを返す。OK と Cancel の後もウィンドウは残り、
//! PSM_GETCURRENTPAGEHWND が 0 になる。ページはシートの WM_NCDESTROY で後ろから解く。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::messages::{DWLP_MSGRESULT, IDCANCEL, WM_COMMAND, PSH_MODELESS, SW_SHOW, VK_CONTROL, VK_NEXT, VK_PRIOR, VK_TAB, WM_KEYDOWN};
use super::{Export, Next, Procedure, Returns, Sheet, Sheets, Target, Told, apply, call, call_after, closing, done, open_of, refused, value};
use crate::cases::Comctl32Case;
use crate::sheet::template;

/// モードレスのシートが、閉じた後も持つブロック。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// ページのひな形の番地と大きさを並べたブロック。
    pub templates: u32,
    /// PSH_PROPSHEETPAGE のページから作ったハンドルの配列のブロック。無ければ 0。
    pub owned: u32,
}

impl Held {
    /// シート `sheet` がモードレスなら、そのブロック。
    pub(super) const fn of(sheet: &Sheet) -> Option<Self> {
        if sheet.options & PSH_MODELESS == 0 { None } else { Some(Self { templates: sheet.templates, owned: sheet.owned }) }
    }
}

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// CreateDialogIndirectParam がシートを作った。`block` は枠のひな形、`cookie` は WM_INITDIALOG へ渡した欄。
    Created { block: u32, cookie: u32 },
    /// シートを見せた。
    Shown { sheet: u32 },
    /// PSM_ISDIALOGMESSAGE のキーで、Ctrl の状態を尋ねた。
    Keyed { sheet: u32, message: u32 },
    /// IsDialogMessageA が戻った。
    Judged { sheet: u32 },
    /// WM_CLOSE で Cancel のボタンの WM_COMMAND を積んだ。
    Posted,
}

/// 枠のひな形 `block` の WS_VISIBLE を外す。
///
/// # 契約
/// - 拒む: 読めないひな形
/// - 後: 見えない様式のひな形 @test(sake::guests sheetmodeless::the_default_host_matches_windows)
pub(super) fn hide(state: &mut Sheets<'_>, block: u32) -> Result<(), Halt> {
    let at = block.wrapping_add(super::paging::head(state, block)?.style_at);
    let [style] = super::words::<1>(&mut state.guest, at)?;
    state.guest.write(Va::new(at), &template::hidden_style(style).to_le_bytes()).map_err(|_| refused(Comctl32Case::OutOfHeap))
}

/// PSM_ISDIALOGMESSAGE(`message` の MSG): IsDialogMessageA の答えをメッセージの答えに置く。
///
/// # 契約
/// - 拒む: 開いていないシート、読めない MSG、Ctrl を押した Tab・PageUp・PageDown (ページの切り替え)
/// - 後: IsDialogMessageA か GetKeyState @test(sake::guests sheetmodeless::the_default_host_matches_windows)
pub(super) fn judge(state: &mut Sheets<'_>, sheet: u32, message: u32) -> Procedure {
    open_of(state.sheets, sheet)?;
    let [_, number, key] = state.guest.words::<3>(Va::new(message))?;
    if number == WM_KEYDOWN && matches!(key, VK_TAB | VK_PRIOR | VK_NEXT) {
        return call(Export::KeyState, vec![VK_CONTROL], Stage::Keyed { sheet, message });
    }
    dialogued(sheet, message)
}

fn dialogued(sheet: u32, message: u32) -> Procedure {
    call(Export::IsDialogMessage, vec![sheet, message], Stage::Judged { sheet })
}

/// シートの WM_CLOSE: Cancel のボタンの WM_COMMAND を積んで、DefDlgProc には任せない (guest/sheetmodeless.golden の close)。
///
/// # 契約
/// - 後: PostMessageA @test(sake::guests sheetmodeless::the_default_host_matches_windows)
pub(super) fn close_asked(sheet: u32) -> Procedure {
    call(Export::Post, vec![sheet, WM_COMMAND, IDCANCEL, 0], Stage::Posted)
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: Ctrl を押したページの切り替えのキー、作れないシート
/// - 後: 次の呼び出し @test(sake::guests sheetmodeless::the_default_host_matches_windows)
pub(super) fn resumed(stage: Stage, reply: Told) -> Procedure {
    let result = value(reply)?;
    match stage {
        Stage::Created { block, cookie } => {
            if result == 0 {
                return Err(refused(Comctl32Case::SheetShape));
            }
            let free: Returns = vec![(block, "プロパティシートの枠のブロック"), (cookie, "プロパティシートの枠のブロック")];
            call_after(free, Target::Export(Export::Show), vec![result, SW_SHOW], Next::from(Stage::Shown { sheet: result }))
        }
        Stage::Shown { sheet } => done(sheet),
        Stage::Keyed { sheet, message } => {
            // GetKeyState の答えは下の 16 ビットの符号で、押していれば負。
            if result & 0x8000 != 0 {
                return Err(refused(Comctl32Case::SheetMessage));
            }
            dialogued(sheet, message)
        }
        Stage::Posted => done(1),
        Stage::Judged { sheet } => call(Export::SetLong, vec![sheet, DWLP_MSGRESULT, result], apply::Stage::Answered),
    }
}

/// モードレスのシート `hwnd` の OK と Cancel の後: 今のページを無くして、PSHNOTIFY `header` を返す。ウィンドウは残る。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: ブロックを返す @test(sake::guests sheetmodeless::the_default_host_matches_windows)
pub(super) fn closed(state: &mut Sheets<'_>, hwnd: u32, header: u32) -> Procedure {
    open_of(state.sheets, hwnd)?;
    if let Some(open) = state.sheets.get_mut(&hwnd) {
        open.page = 0;
    }
    super::give_back(vec![(header, "閉じるシートの PSHNOTIFY")], closing::Stage::Ended)
}

/// モードレスのシートの閉じた後の PSM_PRESSBUTTON と WM_COMMAND は扱わない。
///
/// # 契約
/// - 拒む: 閉じたモードレスのシートと、開いていないシート
/// - 後: 今のページのウィンドウ @test(sake::guests sheetmodeless::the_default_host_matches_windows)
pub(super) fn current_page(state: &Sheets<'_>, hwnd: u32) -> Result<u32, Halt> {
    let open = open_of(state.sheets, hwnd)?;
    if open.modeless.is_some() && open.page == 0 {
        return Err(refused(Comctl32Case::SheetMessage));
    }
    Ok(open.page)
}
