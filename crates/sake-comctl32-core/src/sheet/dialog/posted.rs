//! シートへの頼み (PSM_UNCHANGED・PSM_CANCELTOCLOSE・PSM_SETTITLE・PSM_APPLY・PSM_QUERYSIBLINGS などのメッセージ)。

use sake_winapi::encoding::Encoding;
use sake_save::Save;

use super::messages::{APPLY_ID, DWLP_MSGRESULT, IDCANCEL, IDOK, PSH_PROPTITLE, PSM_QUERYSIBLINGS};
use super::{Export, Procedure, Sheets, Target, Told, allocate, call, call_after, closing, created_from, done, give_back, open_of, opening, refused, switching, templates_of, value};
use crate::cases::Comctl32Case;
use crate::sheet::template;

/// PSM_CANCELTOCLOSE の後の OK のボタンの文字。
const CLOSE: &[u8] = b"Close\0";

/// 呼んだ関数の戻りを待つ段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// PSM_UNCHANGED で、変わったページが無くなり、適用のボタンの GetDlgItem が戻った。
    Unchanging,
    /// "Close" の文字のブロックを取った。
    Named { hwnd: u32 },
    /// OK のボタンの GetDlgItem が戻った。
    Captioning { hwnd: u32, block: u32 },
    /// OK のボタンの文字を置いた。
    Captioned { hwnd: u32, block: u32 },
    /// Cancel のボタンの GetDlgItem が戻った。
    Disabling,
    /// 題名の文字のブロックを取った。
    Titling { hwnd: u32, encoding: Encoding },
    /// 題名を置いた。
    Titled { block: u32 },
    /// ボタンやブロックの後片付けが済んだ。
    Finished,
    /// タブのコントロールの GetDlgItem が戻った。
    Tabbed { hwnd: u32 },
    /// `index` 番目のページの PSM_QUERYSIBLINGS が戻った。
    Queried { hwnd: u32, index: u32, wparam: u32, lparam: u32 },
    /// 答えを DWLP_MSGRESULT に置いた。
    Answered,
}

/// 呼んだ関数が戻った後の `stage` を続ける。
///
/// # 契約
/// - 拒む: 測っていない形
/// - 後: 次の呼び出し @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn resumed(state: &Sheets<'_>, stage: Stage, reply: Told) -> Procedure {
    if stage == Stage::Finished {
        return done(0);
    }
    if let Stage::Titled { block } = stage {
        return give_back(vec![(block, "シートの題名のブロック")], Stage::Finished);
    }
    let result = value(reply)?;
    match stage {
        Stage::Unchanging | Stage::Disabling => call(Export::Enable, vec![result, 0], Stage::Finished),
        Stage::Named { hwnd } => call(Export::Item, vec![hwnd, IDOK], Stage::Captioning { hwnd, block: result }),
        Stage::Captioning { hwnd, block } => call(Export::SetWindowText { encoding: Encoding::Ansi }, vec![result, block], Stage::Captioned { hwnd, block }),
        Stage::Captioned { hwnd, block } => call_after(vec![(block, "シートの閉じるの文字のブロック")], Target::Export(Export::Item), vec![hwnd, IDCANCEL], Stage::Disabling.into()),
        Stage::Titling { hwnd, encoding } => call(Export::SetWindowText { encoding }, vec![hwnd, result], Stage::Titled { block: result }),
        Stage::Tabbed { hwnd } => call(Export::SetLong, vec![hwnd, DWLP_MSGRESULT, result], Stage::Answered),
        Stage::Queried { hwnd, index, wparam, lparam } => {
            if result != 0 {
                return call(Export::SetLong, vec![hwnd, DWLP_MSGRESULT, result], Stage::Answered);
            }
            query(state, hwnd, index.saturating_add(1), (wparam, lparam))
        }
        Stage::Answered => done(1),
        Stage::Titled { .. } | Stage::Finished => done(0),
    }
}

/// PSM_UNCHANGED(`page`): そのページの変わった印を消し、どのページも変わっていなければ適用のボタンを使えなくする
/// (guest/sheetmsg.golden の unchanged と kept changed)。
///
/// # 契約
/// - 拒む: 開いていないシートと、ページでないウィンドウ
/// - 後: 適用のボタンの GetDlgItem か 0 @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn unchanged(state: &mut Sheets<'_>, hwnd: u32, page: u32) -> Procedure {
    let open = state.sheets.get_mut(&hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    let found = open.pages.iter_mut().find(|found| found.window == page).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    found.changed = false;
    if open.pages.iter().any(|found| found.changed) {
        return done(0);
    }
    call(Export::Item, vec![hwnd, APPLY_ID], Stage::Unchanging)
}

/// PSM_CANCELTOCLOSE: OK を "Close" にして Cancel を使えなくする。
///
/// # 契約
/// - 拒む: 開いていないシートとウィザード
/// - 後: 文字のブロックを取る @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn cancel_to_close(state: &Sheets<'_>, hwnd: u32) -> Procedure {
    tabbed(state, hwnd)?;
    allocate(Vec::new(), CLOSE.to_vec(), Stage::Named { hwnd })
}

/// タブのシート `hwnd` の置き場。ウィザードの題名とボタンは別の形なので拒む。
fn tabbed(state: &Sheets<'_>, hwnd: u32) -> Result<super::Sheet, sake_winapi::step::Halt> {
    let sheet = open_of(state.sheets, hwnd)?.shown.ok_or_else(|| refused(Comctl32Case::SheetMessage))?.sheet;
    if sheet.wizard() {
        return Err(refused(Comctl32Case::SheetMessage));
    }
    Ok(sheet)
}

/// PSM_SETTITLE(`style`, `text`)。文字列の番号の題名は拒む。
///
/// # 契約
/// - 拒む: ウィザード、番号の題名と、他の様式
/// - 後: SetWindowText @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn title(state: &mut Sheets<'_>, hwnd: u32, (style, text): (u32, u32), encoding: Encoding) -> Procedure {
    tabbed(state, hwnd)?;
    if text >> 16 == 0 || style & !PSH_PROPTITLE != 0 {
        return Err(refused(Comctl32Case::SheetMessage));
    }
    if style & PSH_PROPTITLE == 0 {
        return call(Export::SetWindowText { encoding }, vec![hwnd, text], Stage::Finished);
    }
    let bytes = opening::composed(state, text, encoding)?;
    allocate(Vec::new(), bytes, Stage::Titling { hwnd, encoding })
}

/// PSM_APPLY: 適用のボタンと同じく適用し、適用の後の知らせを送らず TRUE を答える (guest/sheetmsg.golden の apply)。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: PSN_KILLACTIVE の PSHNOTIFY を置き始める @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn apply(state: &mut Sheets<'_>, hwnd: u32) -> Procedure {
    let open = state.sheets.get_mut(&hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    open.asked = true;
    closing::begin(state, hwnd, closing::Intent::Apply)
}

/// PSM_GETTABCONTROL: タブのコントロールをメッセージの答えに置く。
///
/// # 契約
/// - 後: タブの GetDlgItem @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn tab_control(hwnd: u32) -> Procedure {
    call(Export::Item, vec![hwnd, template::TAB_ID], Stage::Tabbed { hwnd })
}

/// PSM_QUERYSIBLINGS(`wparam`, `lparam`): 作ったページへ順に同じメッセージを送り、0 でない答えがあればそれを答える。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: SendMessageA か 0 @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn siblings(state: &Sheets<'_>, hwnd: u32, params: (u32, u32)) -> Procedure {
    query(state, hwnd, 0, params)
}

/// `from` 番目から、作ったページに PSM_QUERYSIBLINGS を送る。
fn query(state: &Sheets<'_>, hwnd: u32, from: u32, (wparam, lparam): (u32, u32)) -> Procedure {
    match created_from(open_of(state.sheets, hwnd)?, from) {
        Some((index, page)) => call(Export::Send, vec![page, PSM_QUERYSIBLINGS, wparam, lparam], Stage::Queried { hwnd, index, wparam, lparam }),
        None => done(0),
    }
}

/// PSM_RESTARTWINDOWS と PSM_REBOOTSYSTEM: 閉じる時の答え `code` を覚える。両方が求められれば大きい方の ID_PSREBOOTSYSTEM が勝つ
/// (guest/sheetmsg.golden の reboot then restart)。
///
/// # 契約
/// - 拒む: 開いていないシート
/// - 後: 0 @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn restart(state: &mut Sheets<'_>, hwnd: u32, code: u32) -> Procedure {
    let open = state.sheets.get_mut(&hwnd).ok_or_else(|| refused(Comctl32Case::SheetMessage))?;
    open.restart = open.restart.max(code);
    done(0)
}

/// PSM_SETCURSELID(`id`): ひな形が番号 `id` のページへ切り替える。無ければ 0。
///
/// # 契約
/// - 拒む: 開いていないシートと今のページ
/// - 後: ページの切り替えか 0 @test(sake::guests sheetmsg::the_default_host_matches_windows)
pub(super) fn select_id(state: &mut Sheets<'_>, hwnd: u32, id: u32) -> Procedure {
    let pages = open_of(state.sheets, hwnd)?.pages.clone();
    let templates = templates_of(&mut state.guest, &pages)?;
    let Some(found) = templates.iter().position(|&template| template == id) else { return done(0) };
    let index = u32::try_from(found).map_err(|_| refused(Comctl32Case::SheetPages))?;
    switching::switch(state, hwnd, index)
}
