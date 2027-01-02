//! 画面に出した一覧がメッセージをどう受けるか。一つのメッセージは一つの受け方だけを持つ: 二つの腕に同じ番号を書くと、
//! 届かない腕として組み立てが落ちる。

#[cfg(test)]
mod tests;

/// 画面に出した一覧の、メッセージの受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taking {
    /// 絵を変えないので受ける。
    Keeps,
    /// 絵を変え、自分で描き直すので受ける。
    Repaints,
    /// 描き直しを止めて全体の描き直しを待つ間だけ、後でまとめて描くので受ける。
    Deferred,
    /// 描き直し方を測っていないので受けない。
    Unmeasured,
}

/// 番号 `message` の受け方。
///
/// # 契約
/// - 後: 枠と位置と入力の問い、描画、項目と列を読むだけのメッセージは [`Taking::Keeps`]、列と並びを替えるものは
///   [`Taking::Deferred`] @test(only_reading_keeps_the_picture) @test(columns_and_order_are_deferred)
#[must_use]
pub const fn taking(message: u32) -> Taking {
    match message {
        // WM_CREATE, WM_DESTROY, WM_MOVE, WM_SIZE (見出しは WM_WINDOWPOSCHANGED で置き直し済み), WM_SETFOCUS, WM_KILLFOCUS, WM_PAINT,
        // WM_ERASEBKGND
        0x0001..=0x0003 | 0x0005 | 0x0007 | 0x0008 | 0x000F | 0x0014
        // WM_SHOWWINDOW, WM_SETCURSOR, WM_GETFONT, WM_WINDOWPOSCHANGING, WM_WINDOWPOSCHANGED, WM_CONTEXTMENU,
        // WM_STYLECHANGING, WM_STYLECHANGED, WM_NOTIFY (見出しの描く前の知らせ)
        | 0x0018 | 0x0020 | 0x0031 | 0x0046 | 0x0047 | 0x004E | 0x007B..=0x007D
        // WM_NCCREATE..WM_NCPAINT, WM_GETDLGCODE, WM_UAHDESTROYWINDOW, WM_MOUSEMOVE, WM_PARENTNOTIFY
        | 0x0081..=0x0085 | 0x0087 | 0x0090 | 0x0200 | 0x0210
        // WM_CAPTURECHANGED, WM_IME_SETCONTEXT, WM_IME_NOTIFY
        | 0x0215 | 0x0281 | 0x0282
        // LVM_GETIMAGELIST, LVM_GETITEMCOUNT, LVM_GETITEMA, LVM_GETNEXTITEM, LVM_GETITEMRECT, LVM_GETSTRINGWIDTHA, LVM_GETHEADER
        | 0x1002 | 0x1004 | 0x1005 | 0x100C | 0x100E | 0x1011 | 0x101F
        // LVM_GETCOLUMNA, LVM_GETITEMSTATE, LVM_GETITEMTEXTA, LVM_GETSELECTEDCOUNT, LVM_GETEXTENDEDLISTVIEWSTYLE,
        // LVM_GETCOLUMNORDERARRAY, LVM_GETSELECTIONMARK, LVM_GETITEMW, LVM_GETSTRINGWIDTHW, LVM_GETITEMTEXTW,
        // LVM_GETTOPINDEX, LVM_GETCOUNTPERPAGE
        | 0x1019 | 0x1027 | 0x1028 | 0x102C | 0x102D | 0x1032 | 0x105F | 0x1037 | 0x103B | 0x1042 | 0x104B | 0x1057 | 0x1073 => Taking::Keeps,
        // WM_SETREDRAW, WM_KEYDOWN, WM_KEYUP, WM_CHAR, LVM_SETITEMA, LVM_INSERTITEMA, LVM_DELETEALLITEMS,
        // LVM_ENSUREVISIBLE, LVM_SETITEMSTATE, LVM_SETITEMTEXTA, LVM_SETITEMW, LVM_INSERTITEMW, LVM_SETITEMTEXTW
        0x000B | 0x0100..=0x0102 | 0x1006 | 0x1007 | 0x1009 | 0x1013 | 0x102B | 0x102E | 0x104C | 0x104D | 0x1074 => Taking::Repaints,
        // LVM_INSERTCOLUMNA, LVM_DELETECOLUMN, LVM_SETITEMCOUNT, LVM_SORTITEMS, LVM_SETCOLUMNORDERARRAY, LVM_INSERTCOLUMNW
        0x101B | 0x101C | 0x102F | 0x1030 | 0x103A | 0x1061 => Taking::Deferred,
        _ => Taking::Unmeasured,
    }
}
