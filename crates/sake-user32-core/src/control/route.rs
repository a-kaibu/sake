//! コントロールの手続きがメッセージごとに何をするかの判断。番号は種類の番号 ([`Kind::numbered`]) にしたもの。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use super::Mouse;
use super::kind::{Kind, plain_edit};
use super::messages::{
    BM_CLICK, BM_GETCHECK, BM_GETSTATE, BM_SETCHECK, BM_SETDONTCLICK, BM_SETSTATE, BM_SETSTYLE, CB_ADDSTRING, CB_GETCOUNT, CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN, CB_KILLCOMBOFOCUS,
    CB_SETCURSEL, EM_EXLIMITTEXT, EM_GETLIMITTEXT, EM_GETMARGINS, EM_GETPASSWORDCHAR, EM_GETSEL, EM_POSFROMCHAR, EM_SETBKGNDCOLOR, EM_SETMARGINS, EM_SETSEL, PBM_GETPOS, PBM_GETRANGE,
    PBM_GETSTATE, PBM_SETPOS, PBM_SETRANGE, PBM_SETRANGE32, PBM_SETSTATE, STM_GETICON, STM_GETIMAGE, STM_SETICON, STM_SETIMAGE,
    CB_GETDROPPEDCONTROLRECT, CB_GETITEMHEIGHT,
};
use crate::cases::User32Case;
use crate::defwindow::Capture;
use crate::setforeground::Visibility;
use crate::template::Styles;
use crate::wm::{
    WM_CANCELMODE, WM_CAPTURECHANGED, WM_CHAR, WM_COMMAND, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DWMNCRENDERINGCHANGED, WM_ENABLE, WM_ERASEBKGND, WM_GETDLGCODE, WM_GETFONT,
    WM_GETTEXT, WM_GETTEXTLENGTH, WM_IME_SETCONTEXT, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOVE, WM_NCCALCSIZE,
    WM_NCDESTROY, WM_NCHITTEST, WM_NCPAINT, WM_PAINT, WM_SETCURSOR, WM_SETFOCUS, WM_SETFONT, WM_SETTEXT, WM_SIZE, WM_TIMER, WM_UAHDESTROYWINDOW, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
};

/// コンボボックスの一覧のメッセージか。
#[must_use]
pub const fn list_message(message: u32) -> bool {
    matches!(message, CB_ADDSTRING | CB_GETCOUNT | CB_GETCURSEL | CB_GETLBTEXT | CB_GETLBTEXTLEN | CB_SETCURSEL)
}

/// ダイアログの版 6 の棒が、コントロールの手続きでなく棒の手続きで答えるメッセージか (位置と範囲と状態の問いと指定、タイマー)。
#[must_use]
pub const fn themed_progress(message: u32) -> bool {
    matches!(message, PBM_SETRANGE | PBM_SETPOS | PBM_SETRANGE32 | PBM_GETRANGE | PBM_GETPOS | PBM_SETSTATE | PBM_GETSTATE | WM_TIMER)
}

/// 判断が問う、コントロールの今の様子。
#[derive(Clone, Copy, Debug)]
pub struct Control<'a> {
    /// 種類。
    pub kind: &'a Kind,
    /// 様式。
    pub styles: Styles,
    /// 見えるか (親を含めて)。
    pub shown: Visibility,
    /// このコントロールがマウスを捕まえているか。
    pub capture: Capture,
    /// ComboBoxEx32 の中のコンボボックスか。
    pub extended: Extended,
}

/// ComboBoxEx32 の中のコンボボックスか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extended {
    /// ComboBoxEx32 の中。
    Inside,
    /// 他。
    Outside,
}

/// 受けたメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Received {
    /// 番号 (種類の番号)。
    pub message: u32,
    /// lParam。
    pub lparam: u32,
}

/// 手続きがすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// 何もせず 0。
    Nothing,
    /// TRUE を答える。
    Agree,
    /// RichEdit と ScrollBar の手続き。
    Foreign,
    /// ListBox の手続き。
    ListBox,
    /// ComboBoxEx32 の中のコンボボックスの通知と一覧。
    ComboEdited,
    /// 文字を替える。
    SetText,
    /// 文字を渡す。
    GetText,
    /// 文字の長さを答える。
    TextLength,
    /// フォントを覚える。
    SetFont,
    /// 覚えたフォントを答える (覚えない種類は 0)。
    GetFont,
    /// ダイアログの符号を答える。
    DialogCode(u32),
    /// 使える使えないの切り替え。
    Enable,
    /// IME の文脈の切り替え。
    ImeContext,
    /// Edit の選択と上限の問いと指定。
    EditMessage,
    /// EM_SETMARGINS。
    SetMargins,
    /// EM_GETMARGINS。
    GetMargins,
    /// EM_POSFROMCHAR。
    PosFromChar,
    /// 描く。
    Paint,
    /// DefWindowProc に任せる。
    DefaultProc,
    /// HTCLIENT。
    HitClient,
    /// HTTRANSPARENT。
    HitTransparent,
    /// 持ち主の描くボタンの背景を消す。
    OwnerErase,
    /// ボタンの手続き。
    Button,
    /// コンボボックスの一覧。
    ComboList,
    /// コンボボックスの項目の高さと一覧の長方形の問い。
    ComboShape,
    /// コンボボックスが壊れる。
    ComboGone,
    /// 中の Edit の色の問いを親へ渡す。
    ColorFromParent,
    /// 一行の Edit のフォーカス。
    EditFocus,
    /// コンボボックスのフォーカス。
    ComboFocus,
    /// Edit の文字の入力。
    Char,
    /// Edit の押したキー。
    KeyDown,
    /// Edit のマウス。
    Mouse,
    /// 棒の位置。
    Progress,
    /// 版 6 の棒の手続き。
    ThemedProgress,
    /// アイコンの Static の絵。
    IconStatic,
    /// 像の Static の絵。
    ImageStatic,
}

/// メッセージ `received` を受けたコントロール `control` がすること。
///
/// # Errors
///
/// 測っていないメッセージ、ボタンと文字の Static の他への NULL でない lParam の WM_GETDLGCODE、捕まえている間の WM_CANCELMODE。
pub fn act(control: Control<'_>, received: Received) -> Result<Act, User32Case> {
    let Control { kind, styles, shown, capture, extended } = control;
    let Received { message, lparam } = received;
    if matches!(kind, Kind::RichEdit { .. } | Kind::ScrollBar { .. }) {
        return Ok(Act::Foreign);
    }
    if matches!(kind, Kind::ListBox { .. }) {
        return Ok(Act::ListBox);
    }
    let combo = matches!(kind, Kind::ComboBox { .. });
    if extended == Extended::Inside && combo && (message == WM_COMMAND || list_message(message)) {
        return Ok(Act::ComboEdited);
    }
    let button = kind.presses();
    let edit = matches!(kind, Kind::Edit { .. });
    let text = matches!(kind, Kind::TextStatic | Kind::MessageText);
    let push = matches!(kind, Kind::PushButton { .. } | Kind::OwnerButton);
    let act = match message {
        WM_SETTEXT => Act::SetText,
        WM_GETTEXT => Act::GetText,
        WM_GETTEXTLENGTH => Act::TextLength,
        WM_SETFONT => Act::SetFont,
        WM_GETFONT => Act::GetFont,
        // ボタンと文字の Static は MSG を見ずに答える (guest/dlgspy.golden の down.last と down.wrap)。外の一行の Edit も、どの
        // メッセージでも同じ符号を答える (guest/editline.golden の dlgcode)。
        WM_GETDLGCODE if lparam != 0 && !button && !plain_edit(kind, styles) && !text => return Err(User32Case::DialogCodeWithMessage),
        WM_GETDLGCODE => Act::DialogCode(kind.dialog_code().ok_or(User32Case::UnmeasuredControlMessage)?),
        WM_CANCELMODE if capture == Capture::Held => return Err(User32Case::CancelModeWithCapture),
        WM_ENABLE => Act::Enable,
        WM_IME_SETCONTEXT if edit => Act::ImeContext,
        EM_SETSEL | EM_GETSEL | EM_GETLIMITTEXT | EM_GETPASSWORDCHAR if edit => Act::EditMessage,
        EM_SETMARGINS if edit => Act::SetMargins,
        EM_GETMARGINS if edit => Act::GetMargins,
        EM_POSFROMCHAR if edit => Act::PosFromChar,
        // コンボボックスは壊れるとき最後のエラーを 0 にする (guest/combomake.golden の destroy)。
        WM_NCDESTROY if combo && extended == Extended::Outside => Act::ComboGone,
        WM_CANCELMODE | WM_DESTROY | WM_NCDESTROY | WM_IME_SETCONTEXT => Act::Nothing,
        WM_PAINT => Act::Paint,
        // 見えないコントロールの置き直し (プロパティシートの下のボタン) と、押しボタンの移動は、既定の処理が受ける
        // (guest/sheetpage.golden・guest/movebutton.golden)。
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_NCCALCSIZE | WM_MOVE | WM_SIZE if push || shown == Visibility::Hidden => Act::DefaultProc,
        // ボタンはマウスを受け、文字と組の枠は下のウィンドウへ通す (Windows 実機 guest/dxclick.golden)。
        WM_NCHITTEST if kind.mouse(styles.style) == Mouse::Takes => Act::HitClient,
        WM_NCHITTEST if kind.mouse(styles.style) == Mouse::Through => Act::HitTransparent,
        // カーソルと活性の問いは既定の処理が親へ渡す (guest/ctlinput.golden・guest/dxclick.golden)。WM_PAINT の始めに受ける
        // WM_NCPAINT も既定の処理へ (guest/sheetshow.golden)。
        WM_SETCURSOR | WM_MOUSEACTIVATE | WM_NCPAINT => Act::DefaultProc,
        // ボタンの背景は描くときに全て塗るので、消したと答えるだけ (guest/dlgspy.golden の 0x14 の答え 1)。
        WM_ERASEBKGND if matches!(kind, Kind::OwnerButton) => Act::OwnerErase,
        // コンボボックスは全体を描き直すので、消したと答えるだけ (guest/comboshow.golden の combo got=0x14)。
        WM_ERASEBKGND if button || combo => Act::Agree,
        WM_CAPTURECHANGED | BM_SETDONTCLICK if button => Act::Nothing,
        WM_SETFOCUS | WM_KILLFOCUS | BM_GETCHECK | BM_SETCHECK | BM_CLICK | BM_GETSTATE | BM_SETSTATE | BM_SETSTYLE | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_KEYDOWN | WM_KEYUP
            if button =>
        {
            Act::Button
        }
        // 親の無い Static だけが受ける (Windows 実機 guest/ovlstatic.golden: どちらも 0 を返し、最後のエラーを変えない)。文字の Static は
        // チェックの問いと指定にも 0 を返す (Windows 実機 guest/dlgitem.golden の is.label・check)。
        WM_UAHDESTROYWINDOW | WM_DWMNCRENDERINGCHANGED | BM_GETCHECK | BM_SETCHECK if text => Act::Nothing,
        // RICHEDIT だけのメッセージは Edit では何もせず 0 (Windows 実機 guest/dlgowner.golden の edit.exlimit・edit.background)。キーを離した
        // ときと捕まえを失ったときも 0 (guest/editline.golden)。
        EM_EXLIMITTEXT | EM_SETBKGNDCOLOR | WM_KEYUP | WM_CAPTURECHANGED if edit => Act::Nothing,
        // 壊す子 (Windows 実機 guest/editchild.golden の destroy.edit・guest/bootdlg.golden の click: 最後のエラーを変えない)。
        WM_UAHDESTROYWINDOW if edit || push || combo || matches!(kind, Kind::CheckBox { .. }) => Act::Nothing,
        number if combo && list_message(number) => Act::ComboList,
        CB_GETITEMHEIGHT | CB_GETDROPPEDCONTROLRECT if combo && extended == Extended::Outside => Act::ComboShape,
        // 中の Edit の色の問いは、コンボボックスが親へ渡す (Windows 実機 guest/dxmenu.golden: ダイアログに中の Edit のハンドルで届く)。
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC if combo => Act::ColorFromParent,
        // 文字の静的な欄はフォーカスを受けても何もしない (guest/toolframe.golden の dialog static first)。
        WM_SETFOCUS | WM_KILLFOCUS if matches!(kind, Kind::TextStatic) => Act::Nothing,
        WM_SETFOCUS | WM_KILLFOCUS if matches!(kind, Kind::Edit { multiline: false, .. }) => Act::EditFocus,
        WM_SETFOCUS | WM_KILLFOCUS | WM_COMMAND | WM_LBUTTONUP | CB_KILLCOMBOFOCUS if combo => Act::ComboFocus,
        WM_CHAR if edit => Act::Char,
        WM_KEYDOWN if edit => Act::KeyDown,
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP if edit => Act::Mouse,
        PBM_SETPOS | PBM_GETPOS if matches!(kind, Kind::Progress { .. }) => Act::Progress,
        number if matches!(kind, Kind::ThemedProgress { .. }) && themed_progress(number) => Act::ThemedProgress,
        STM_SETICON | STM_GETICON if matches!(kind, Kind::IconStatic { .. }) => Act::IconStatic,
        STM_SETIMAGE | STM_GETIMAGE if matches!(kind, Kind::ImageStatic { .. }) => Act::ImageStatic,
        _ => return Err(User32Case::UnmeasuredControlMessage),
    };
    Ok(act)
}

/// WM_SETTEXT がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetText {
    /// コンボボックスは中の Edit へそのまま送る (Windows 実機 guest/dlgfocus.golden)。
    Forward,
    /// Edit の文字を替える。
    Edit {
        /// コンボボックスの中の Edit か。
        in_combo: bool,
    },
    /// 文字を覚えて描き直す。見える押しボタンはすぐに二度、文字の Static は一度描く (Windows 実機 guest/dlgstart.golden・
    /// staticset.golden)。
    Store {
        /// 描く回数。
        repaints: Repaints,
    },
}

/// 描き直す回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repaints {
    /// 一度。
    Once,
    /// 二度。
    Twice,
}

/// コントロール `control` への WM_SETTEXT がすること。
///
/// # Errors
///
/// アイコンの Static、複数行の Edit、見えるコントロールの描き直しを測っていないもの。
pub fn set_text(control: Control<'_>) -> Result<SetText, User32Case> {
    let Control { kind, styles, shown, .. } = control;
    // アイコンの Static の文字を替えたときの絵は測っていない。
    if matches!(kind, Kind::IconStatic { .. }) {
        return Err(User32Case::UnmeasuredStaticImage);
    }
    if matches!(kind, Kind::Edit { multiline: true, .. }) {
        return Err(User32Case::EditSetText);
    }
    let repaints_measured = matches!(kind, Kind::ComboBox { .. } | Kind::Edit { in_combo: true, .. } | Kind::PushButton { .. } | Kind::OwnerButton | Kind::TextStatic);
    if shown == Visibility::Visible && !plain_edit(kind, styles) && !repaints_measured {
        return Err(User32Case::VisibleControlRepaint);
    }
    if matches!(kind, Kind::ComboBox { .. }) {
        return Ok(SetText::Forward);
    }
    if let &Kind::Edit { in_combo, .. } = kind {
        return Ok(SetText::Edit { in_combo });
    }
    Ok(SetText::Store { repaints: if kind.presses() { Repaints::Twice } else { Repaints::Once } })
}
