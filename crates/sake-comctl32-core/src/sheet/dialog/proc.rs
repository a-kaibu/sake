//! PropSheetDlgProc のメッセージの振り分けと、続きの振り分け。

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Hwnd, MessageNumber};
use sake_winapi::portable::{MessageLparam, MessageWparam};
use sake_winapi::guest::Va;
use sake_winapi::step::Operation;

use super::messages::{
    ID_PSREBOOTSYSTEM, ID_PSRESTARTWINDOWS, IDCANCEL, IDHELP, IDOK, PSBTN_APPLYNOW, PSBTN_BACK, PSBTN_CANCEL, PSBTN_FINISH, PSBTN_NEXT, PSBTN_OK, PSM_SETWIZBUTTONS, PSM_ADDPAGE, PSM_APPLY, PSM_INSERTPAGE, PSM_REMOVEPAGE, PSM_CANCELTOCLOSE, PSM_CHANGED, PSM_GETTABCONTROL, PSM_QUERYSIBLINGS, PSM_REBOOTSYSTEM, PSM_RESTARTWINDOWS, PSM_SETCURSELID, PSM_SETFINISHTEXTA, PSM_SETFINISHTEXTW, PSM_SETTITLEA, PSM_SETTITLEW, PSM_UNCHANGED, PSM_FIRST, PSM_GETCURRENTPAGEHWND, PSM_HWNDTOINDEX, PSM_ISDIALOGMESSAGE, PSM_LAST, PSM_PRESSBUTTON, PSM_SETCURSEL, WM_ACTIVATE, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_ERASEBKGND, WM_INITDIALOG, WM_NCDESTROY, WM_PAINT,
};
use super::{Export, Next, Procedure, Request, Sheet, Sheets, Told, activation, apply, call, closing, done, gathering, modeless, open_of, opening, icon, discard, pagelist, placing, posted, premature, refused, stepping, switching, tabicon, words};
use crate::cases::Comctl32Case;
use crate::sheet::wizard::{BACK_ID, FINISH_ID, NEXT_ID};

/// シートのダイアログの手続き。下の他は DefDlgProc に任せる (FALSE を返す)。
pub struct SheetProc;

impl Operation for SheetProc {
    type Args = (Hwnd, MessageNumber, MessageWparam, MessageLparam);
    type State<'a> = Sheets<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Sheets<'_>, (hwnd, number, wparam, lparam): Self::Args) -> Procedure {
        // 32 ビットの呼び出しの引数は下の語が値。
        let (hwnd, value, pointer) = (hwnd.0, sake_num::low_word(wparam.0), sake_num::low_word(lparam.0));
        match number.0 {
            WM_INITDIALOG => {
                let [instance, caption, callback, page, list, pages, encoding, start, larger, apply, owned, templates, resources, parent, options, help, icon] = words::<17>(&mut state.guest, pointer)?;
                // 閉じた後にシートを引けるように、欄の始め (読み終えた hInstance) にウィンドウを置く。
                state.guest.write(Va::new(pointer), &hwnd.to_le_bytes()).map_err(|_| refused(Comctl32Case::OutOfHeap))?;
                let sheet = Sheet { instance, caption, callback, page, list, pages, start, larger, encoding: if encoding == 0 { Encoding::Ansi } else { Encoding::Wide }, apply: apply != 0, owned, templates, resources: resources != 0, parent, options, help: help != 0, icon, images: 0, dropped: None };
                icon::set(&mut state, sheet, hwnd)
            }
            // 開いているシートの覚えは、閉じた後にページを解き終えてから捨てる。
            // ページのアイコンの画像の並びはシートのもので、ここで壊す。
            WM_DESTROY => match state.sheets.get(&hwnd).map(|open| open.images) {
                Some(0) | None => done(0),
                Some(images) => call(Export::ImageListDestroy, vec![images], closing::Stage::Ended),
            },
            // シートの非活性の知らせは今のページへ送り (活性の知らせは送らない)、続きは DefDlgProc に任せる (guest/sheetowned.golden の page1 0x00000006)。
            // モードレスのシートのページは、シートの全ての子が壊れた後に解く。
            WM_NCDESTROY => match state.sheets.get(&hwnd).and_then(|open| open.modeless) {
                Some(held) => closing::unwound(&mut state, hwnd, Vec::new(), held, 0),
                None => done(0),
            },
            WM_ACTIVATE if value == 0 => match state.sheets.get(&hwnd).map(|open| open.page).filter(|&page| page != 0) {
                Some(page) => call(Export::Send, vec![page, WM_ACTIVATE, value, pointer], activation::Stage::Forwarded),
                None => done(0),
            },
            // ページの見せ隠しの間の背景の消去は、WM_CTLCOLORDLG を送らずに 0 を答える (guest/sheettabs.golden の erased 0)。
            WM_ERASEBKGND if state.sheets.get(&hwnd).is_some_and(|open| open.switching) => done(1),
            // 切り替えで隠したページには、次の描画の消去の前に WM_NCPAINT が届く (guest/sheettabs.golden)。
            WM_PAINT if state.sheets.get(&hwnd).is_some_and(|open| open.hidden != 0) => switching::uncovered(&mut state, hwnd),
            // ウィザードの戻る・次へ・完了と、ボタンの状態。タブのシートには無い。
            PSM_PRESSBUTTON | WM_COMMAND if wizard_intent(&state, hwnd, number.0, value)?.is_some() => {
                let intent = wizard_intent(&state, hwnd, number.0, value)?.ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
                closing::begin(&state, hwnd, intent)
            }
            PSM_SETWIZBUTTONS if wizard(&state, hwnd)? => stepping::set_buttons(hwnd, stepping::Plan::Flags(pointer)),
            PSM_SETFINISHTEXTA if wizard(&state, hwnd)? => stepping::set_finish_text(hwnd, pointer, Encoding::Ansi),
            PSM_SETFINISHTEXTW if wizard(&state, hwnd)? => stepping::set_finish_text(hwnd, pointer, Encoding::Wide),
            PSM_PRESSBUTTON if value == PSBTN_OK => closing::begin(&state, hwnd, closing::Intent::Accept),
            PSM_PRESSBUTTON if value == PSBTN_CANCEL => closing::begin(&state, hwnd, closing::Intent::Cancel),
            PSM_SETCURSEL if pointer == 0 => switching::switch(&state, hwnd, value),
            PSM_PRESSBUTTON if value == PSBTN_APPLYNOW => closing::begin(&state, hwnd, closing::Intent::Apply),
            PSM_CHANGED => apply::changed(&mut state, hwnd, value),
            PSM_UNCHANGED => posted::unchanged(&mut state, hwnd, value),
            PSM_CANCELTOCLOSE => posted::cancel_to_close(&state, hwnd),
            PSM_SETTITLEA => posted::title(&mut state, hwnd, (value, pointer), Encoding::Ansi),
            PSM_SETTITLEW => posted::title(&mut state, hwnd, (value, pointer), Encoding::Wide),
            PSM_APPLY => posted::apply(&mut state, hwnd),
            PSM_GETTABCONTROL => posted::tab_control(hwnd),
            PSM_QUERYSIBLINGS => posted::siblings(&state, hwnd, (value, pointer)),
            PSM_RESTARTWINDOWS => posted::restart(&mut state, hwnd, ID_PSRESTARTWINDOWS),
            PSM_REBOOTSYSTEM => posted::restart(&mut state, hwnd, ID_PSREBOOTSYSTEM),
            PSM_ADDPAGE => pagelist::add(&mut state, hwnd, pointer),
            PSM_INSERTPAGE => pagelist::insert(&mut state, hwnd, value, pointer),
            PSM_REMOVEPAGE => pagelist::remove(&mut state, hwnd, value, pointer),
            PSM_SETCURSELID if value == 0 => posted::select_id(&mut state, hwnd, pointer),
            PSM_GETCURRENTPAGEHWND => apply::current(&state, hwnd),
            WM_CLOSE => modeless::close_asked(hwnd),
            PSM_ISDIALOGMESSAGE => modeless::judge(&mut state, hwnd, pointer),
            PSM_HWNDTOINDEX => apply::index_of(&state, hwnd, value),
            PSM_FIRST..=PSM_LAST => Err(refused(Comctl32Case::SheetMessage)),
            // ボタンの BN_CLICKED は、同じボタンの PSM_PRESSBUTTON と同じ順で閉じる。
            WM_COMMAND if value == IDOK => closing::begin(&state, hwnd, closing::Intent::Accept),
            WM_COMMAND if value == IDHELP => closing::begin(&state, hwnd, closing::Intent::Help),
            WM_COMMAND if value == IDCANCEL => closing::begin(&state, hwnd, closing::Intent::Cancel),
            _ => done(0),
        }
    }

    fn resume(state: Sheets<'_>, next: Next, reply: Told) -> Procedure {
        resumed(state, next, reply)
    }
}

/// シート `hwnd` がウィザード形式か。
fn wizard(state: &Sheets<'_>, hwnd: u32) -> Result<bool, sake_winapi::step::Halt> {
    Ok(open_of(state.sheets, hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?.sheet.wizard())
}

/// ウィザードの PSM_PRESSBUTTON と WM_COMMAND が始める閉じ方。タブのシートや他の番号は無い。
fn wizard_intent(state: &Sheets<'_>, hwnd: u32, number: u32, value: u32) -> Result<Option<closing::Intent>, sake_winapi::step::Halt> {
    let intent = match (number, value) {
        (PSM_PRESSBUTTON, PSBTN_BACK) | (WM_COMMAND, BACK_ID) => closing::Intent::Back,
        (PSM_PRESSBUTTON, PSBTN_NEXT) | (WM_COMMAND, NEXT_ID) => closing::Intent::Next,
        (PSM_PRESSBUTTON, PSBTN_FINISH) | (WM_COMMAND, FINISH_ID) => closing::Intent::Finish,
        _ => return Ok(None),
    };
    Ok(wizard(state, hwnd)?.then_some(intent))
}

/// 呼んだ関数が戻った後の `next` を、役割の段で続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetinit::the_default_host_matches_windows)
pub(super) fn resumed(mut state: Sheets<'_>, next: Next, reply: Told) -> Procedure {
    match next {
        Next::Gathering(stage) => gathering::resumed(&mut state, stage, reply),
        Next::Opening(stage) => opening::resumed(&mut state, stage, reply),
        Next::Placing(stage) => placing::resumed(&mut state, stage, reply),
        Next::Activation(stage) => activation::resumed(&mut state, stage, reply),
        Next::Closing(stage) => closing::resumed(&mut state, stage, reply),
        Next::Apply(stage) => apply::resumed(&mut state, stage, reply),
        Next::Switching(stage) => switching::resumed(&mut state, stage, reply),
        Next::Stepping(stage) => stepping::resumed(&mut state, stage, reply),
        Next::Premature(stage) => premature::resumed(&mut state, stage, reply),
        Next::Posted(stage) => posted::resumed(&state, stage, reply),
        Next::Pages(stage) => pagelist::resumed(&mut state, stage, reply),
        Next::Discard(stage) => discard::resumed(&mut state, stage, reply),
        Next::Icon(stage) => icon::resumed(&mut state, stage, reply),
        Next::PageIcon(stage) => tabicon::resumed(stage, reply),
        Next::Modeless(stage) => modeless::resumed(stage, reply),
    }
}
