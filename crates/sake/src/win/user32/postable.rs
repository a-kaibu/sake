//! PostMessageA・PostMessageW・PostThreadMessageW が投函できるメッセージと、列に積む wParam。
//!
//! CI の Windows 実機 (guest/postsys.golden) で、番号ごとに 6 通りの wParam と 3 通りの lParam (読めない番地・NULL・読める
//! 番地)、ウィンドウとスレッドの宛先を測った規則:
//! - 0x20000 以上の番号は宛先を見る前に ERROR_INVALID_PARAMETER。0x400 から 0x1FFFF はそのまま積む (最後のエラーは変えない)。
//! - WM_USER より下は番号で決まる。多くはそのまま積む。ポインタを渡すメッセージは ERROR_MESSAGE_SYNC_ONLY で、lParam の先を
//!   先に読むものもある (読めなければ ERROR_NOACCESS、構造体の中身しだいで他の値)。
//! - 文字を渡すメッセージの wParam は ANSI と Unicode の間を往復し、WM_CHAR の類は下位の 1 バイト、WM_CHARTOITEM の類は下位の
//!   語だけが残る。CB_DIR と LB_DIR には DDL_POSTMSGS が付く。
//! - スレッドへの CB_GETLBTEXT と LB_GETTEXT は ERROR_INVALID_WINDOW_HANDLE のまま TRUE で、何も積まない。

use crate::run::CodePage;
use crate::win::cases::User32Case;
use crate::win::error::WinError;
use crate::win::user32::Encoding;

#[cfg(kani)]
mod proofs;

/// 投函できる最大の番号。これを超えると ERROR_INVALID_PARAMETER。
pub(super) const LAST_MESSAGE: u32 = 0x0001_FFFF;
/// WM_DDE_FIRST (WM_DDE_INITIATE)。
const WM_DDE_FIRST: u32 = 992;
/// CB_DIR と LB_DIR の投函に付く DDL_POSTMSGS。
const DDL_POSTMSGS: u32 = 0x2000;
/// 番号 0x60 のウィンドウへの投函に付く印。
const SENT_TO_WINDOW: u32 = 0x8000_0000;

/// 投函の宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PostTo {
    /// ウィンドウ。
    Window,
    /// 呼んだスレッド (hwnd が NULL)。
    Thread,
}

/// 投函の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Posting {
    /// この wParam で列に積む。
    Queued {
        /// 列に積む wParam。
        wparam: u32,
    },
    /// 積まずに、ERROR_INVALID_WINDOW_HANDLE で TRUE。
    Dropped,
    /// 積まずに、この最後のエラーで FALSE。
    Failed(WinError),
}

/// 番号 `message` のメッセージを `to` へ投函した答え。
///
/// # 契約
/// - 拒む: ハンドルや内部の構造体を渡す範囲は `PostedHandleMessage`、ポインタを先に読むメッセージの NULL でない lParam は `PostedPointer`、日本語の設定で下位の語が ASCII の一文字でない文字のメッセージは `PostedWideText`、W 版の ASCII の一文字でない文字のメッセージは `PostedWideWord` @kani(user_posting)
/// - 後: [`LAST_MESSAGE`] を超えれば `Failed(INVALID_PARAMETER)`。積むのは wParam のまま、文字のメッセージは下位の 1 バイトか下位の語、CB_DIR と LB_DIR は DDL_POSTMSGS を付けた値。積めないメッセージはモジュールの説明の値 @test(sake::guests postsys::the_default_host_matches_windows) @kani(user_posting)
///
/// 篩型で絞らない: ゲストの引数はどの値でも (番号で分けるだけ)
#[flux_rs::spec(fn((Encoding, CodePage), PostTo, u32, u32, u32) -> Result<Posting, User32Case>)]
pub(super) const fn posting(text: (Encoding, CodePage), to: PostTo, message: u32, wparam: u32, lparam: u32) -> Result<Posting, User32Case> {
    Ok(match message {
        0x0000 | 0x0002..=0x000B | 0x000F..=0x0013 | 0x0015..=0x0019 | 0x001C..=0x0023 | 0x0025..=0x0026 | 0x0028..=0x002A | 0x002E
        | 0x0030 | 0x0033..=0x0037 | 0x003A..=0x003B | 0x003D..=0x0045 | 0x0048 | 0x004B..=0x0052 | 0x0054..=0x0058 | 0x005B..=0x005F
        | 0x0061..=0x006F | 0x0071..=0x007B | 0x007E..=0x0080 | 0x0082 | 0x0084 | 0x0086 | 0x0088..=0x008A | 0x008D..=0x008F
        | 0x0096..=0x00AF | 0x00B1 | 0x00B5..=0x00C1 | 0x00C3 | 0x00C5..=0x00CA | 0x00CD..=0x00E2 | 0x00E4..=0x00E8 | 0x00EC..=0x0101
        | 0x0104..=0x0105 | 0x0109 | 0x010B..=0x010E | 0x0111..=0x0118 | 0x011D..=0x011F | 0x0121..=0x0123 | 0x0125..=0x0131
        | 0x0139..=0x013F | 0x0141..=0x0142 | 0x0144 | 0x0146..=0x0147 | 0x014B | 0x014E..=0x0151 | 0x0153..=0x0157 | 0x015A..=0x0163
        | 0x0165..=0x017F | 0x0182..=0x0188 | 0x018B | 0x018E | 0x0190 | 0x0193..=0x0195 | 0x0197 | 0x0199..=0x01A1 | 0x01A3..=0x01A9
        | 0x01AE..=0x01B1 | 0x01B3..=0x01EA | 0x01EC..=0x020F | 0x0211..=0x0212 | 0x0215 | 0x0217..=0x021F | 0x0221..=0x0228 | 0x022C
        | 0x0258..=0x0280 | 0x0282 | 0x0284..=0x0285 | 0x0287 | 0x0289..=0x02DF | 0x034A..WM_DDE_FIRST | 0x0400..=LAST_MESSAGE => Posting::Queued { wparam },
        // WM_CHARTOITEM・WM_SETHOTKEY・EM_SETPASSWORDCHAR・WM_IME_COMPOSITION・WM_MENUCHAR と 0x159。
        0x002F | 0x0032 | 0x00CC | 0x010F | 0x0120 | 0x0159 => match posted_text(text, wparam, 0xFFFF) {
            Ok(wparam) => Posting::Queued { wparam },
            Err(case) => return Err(case),
        },
        // WM_CHAR・WM_DEADCHAR・WM_SYSCHAR・WM_SYSDEADCHAR・WM_IME_CHAR。
        0x0102..=0x0103 | 0x0106..=0x0107 | 0x0286 => match posted_text(text, wparam, 0xFF) {
            Ok(wparam) => Posting::Queued { wparam },
            Err(case) => return Err(case),
        },
        // CB_DIR と LB_DIR。
        0x0145 | 0x018D => Posting::Queued { wparam: wparam | DDL_POSTMSGS },
        0x0060 => match to {
            PostTo::Window => Posting::Queued { wparam: wparam | SENT_TO_WINDOW },
            PostTo::Thread => Posting::Queued { wparam },
        },
        // CB_GETLBTEXT と LB_GETTEXT。
        0x0148 | 0x0189 => match to {
            PostTo::Window => Posting::Failed(WinError::MESSAGE_SYNC_ONLY),
            PostTo::Thread => Posting::Dropped,
        },
        0x000C..=0x000E | 0x0014 | 0x001A..=0x001B | 0x0024 | 0x0027 | 0x0031 | 0x0049 | 0x0059..=0x005A | 0x0070 | 0x007C..=0x007D
        | 0x0085 | 0x008B..=0x008C | 0x0090..=0x0095 | 0x00B0 | 0x00B2..=0x00B4 | 0x00C2 | 0x00C4 | 0x00CB | 0x00E3 | 0x00E9..=0x00EB
        | 0x0108 | 0x010A | 0x0110 | 0x0132..=0x0138 | 0x0140 | 0x0143 | 0x0149..=0x014A | 0x014C..=0x014D | 0x0152 | 0x0158
        | 0x0180..=0x0181 | 0x018A | 0x018C | 0x018F | 0x0191..=0x0192 | 0x0196 | 0x0198 | 0x01A2 | 0x01AA..=0x01AD | 0x01B2 | 0x01EB
        | 0x0210 | 0x0214 | 0x0216 | 0x0229 | 0x0281 | 0x0283 | 0x0288 => Posting::Failed(WinError::MESSAGE_SYNC_ONLY),
        // lParam の先を読むメッセージ。
        0x0001 | 0x002B..=0x002D | 0x0038..=0x0039 | 0x0046..=0x0047 | 0x004A | 0x0053 | 0x0081 | 0x0083 | 0x0087 | 0x011A | 0x011C
        | 0x0124 | 0x0164 | 0x0213 | 0x0220 | 0x022A..=0x022B | 0x022D..=0x022F => match lparam {
            0 => Posting::Failed(WinError::MESSAGE_SYNC_ONLY),
            1.. => return Err(User32Case::PostedPointer),
        },
        // WM_GESTURE (lParam はジェスチャのハンドル)。
        0x0119 => match lparam {
            0 => Posting::Failed(WinError::INVALID_PARAMETER),
            1.. => return Err(User32Case::PostedPointer),
        },
        0x003C => Posting::Failed(WinError::ACCESS_DENIED),
        0x011B => Posting::Failed(WinError::INVALID_MESSAGE),
        0x0230..=0x0257 | 0x02E0..=0x0349 | WM_DDE_FIRST..=0x03FF => return Err(User32Case::PostedHandleMessage),
        0x0002_0000.. => Posting::Failed(WinError::INVALID_PARAMETER),
    })
}

/// 文字のメッセージの wParam が ANSI と Unicode の間を往復して残る値。`kept` は残る下位のビット。
///
/// # 契約
/// - 拒む: A 版の日本語の設定で下位の語が ASCII の一文字でなければ `PostedWideText` (実機の 1252 だけで測った)、W 版で ASCII の一文字でなければ `PostedWideWord` (guest/msgwide.golden は ASCII の一文字だけを測った) @kani(user_posting)
/// - 後: `wparam` の `kept` のビットだけ @test(sake::guests postsys::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows) @kani(user_posting)
///
/// 篩型で絞らない: ゲストの引数はどの値でも (ビットを落とすだけ)
#[flux_rs::spec(fn((Encoding, CodePage), u32, u32) -> Result<u32, User32Case>)]
const fn posted_text(text: (Encoding, CodePage), wparam: u32, kept: u32) -> Result<u32, User32Case> {
    match text {
        (Encoding::Wide, _) if wparam >= 0x80 => Err(User32Case::PostedWideWord),
        (Encoding::Ansi, CodePage::Japanese) if wparam & 0xFFFF >= 0x80 => Err(User32Case::PostedWideText),
        (Encoding::Ansi | Encoding::Wide, CodePage::Japanese | CodePage::Western) => Ok(wparam & kept),
    }
}
