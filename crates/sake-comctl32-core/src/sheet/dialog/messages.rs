//! プロパティシートが使うメッセージと様式の番号。

use sake_winapi::error::WinError;

/// PSP_DLGINDIRECT。
pub(super) const PSP_DLGINDIRECT: u32 = 0x0001;
/// PSP_USETITLE。
pub(super) const PSP_USETITLE: u32 = 0x0008;
/// PSP_USEREFPARENT。
pub(super) const PSP_USEREFPARENT: u32 = 0x0040;
/// PSP_PREMATURE。
pub(super) const PSP_PREMATURE: u32 = 0x0400;
/// PSP_USECALLBACK。
pub(super) const PSP_USECALLBACK: u32 = 0x0080;
/// RT_DIALOG。
pub(super) const RT_DIALOG: u32 = 5;
/// 資源のひな形のページのあるシートで、PSCB_INITIALIZED の前に残る最後のエラー (ERROR_MUI_FILE_NOT_FOUND)。
pub(super) const RESOURCE_ERROR: WinError = WinError::code::<15106>();
/// PSH_USEHICON。
pub(super) const PSH_USEHICON: u32 = 0x0002;
/// PSH_USEICONID。
pub(super) const PSH_USEICONID: u32 = 0x0004;
/// WM_SETICON。
pub(super) const WM_SETICON: u32 = 0x0080;
/// WM_SETICON の ICON_SMALL。
pub(super) const ICON_SMALL: u32 = 0;
/// LoadImage の IMAGE_ICON。
pub(super) const IMAGE_ICON: u32 = 1;
/// LoadImage の LR_SHARED。
pub(super) const LR_SHARED: u32 = 0x8000;
/// 小さいアイコンの幅と高さ (guest/sheeticon.golden の像の並び)。
pub(super) const SMALL_ICON: u32 = 16;
/// PSH_PROPTITLE。
pub(super) const PSH_PROPTITLE: u32 = 0x0001;
/// PSH_HASHELP。
pub(super) const PSH_HASHELP: u32 = 0x0200;
/// PSH_NOCONTEXTHELP。
pub(super) const PSH_NOCONTEXTHELP: u32 = 0x0200_0000;
/// PSP_HASHELP。
pub(super) const PSP_HASHELP: u32 = 0x0020;
/// PSN_HELP。
pub(super) const PSN_HELP: u32 = 0xFFFF_FF33;
/// IDHELP。
pub(super) const IDHELP: u32 = 9;
/// PSH_MODELESS。
pub(super) const PSH_MODELESS: u32 = 0x0400;
/// PSM_ISDIALOGMESSAGE。
pub(super) const PSM_ISDIALOGMESSAGE: u32 = 0x0475;
/// VK_TAB。
pub(super) const VK_TAB: u32 = 0x09;
/// VK_CONTROL。
pub(super) const VK_CONTROL: u32 = 0x11;
/// VK_PRIOR。
pub(super) const VK_PRIOR: u32 = 0x21;
/// VK_NEXT。
pub(super) const VK_NEXT: u32 = 0x22;
/// WM_KEYDOWN。
pub(super) const WM_KEYDOWN: u32 = 0x0100;
/// WM_CLOSE。
pub(super) const WM_CLOSE: u32 = 0x0010;
/// WM_NCDESTROY。
pub(super) const WM_NCDESTROY: u32 = 0x0082;
/// PSH_USEPSTARTPAGE。
pub(super) const PSH_USEPSTARTPAGE: u32 = 0x0040;
/// PSH_PROPSHEETPAGE。
pub(super) const PSH_PROPSHEETPAGE: u32 = 0x0008;
/// PSH_NOAPPLYNOW。
pub(super) const PSH_NOAPPLYNOW: u32 = 0x0080;
/// PSH_USECALLBACK。
pub(super) const PSH_USECALLBACK: u32 = 0x0100;
/// PSCB_INITIALIZED。
pub(super) const PSCB_INITIALIZED: u32 = 1;
/// PSCB_PRECREATE。
pub(super) const PSCB_PRECREATE: u32 = 2;
/// WM_INITDIALOG。
pub(super) const WM_INITDIALOG: u32 = 0x0110;
/// WM_SETFONT。
pub(super) const WM_SETFONT: u32 = 0x0030;
/// WM_GETFONT。
pub(super) const WM_GETFONT: u32 = 0x0031;
/// WS_EX_NOPARENTNOTIFY。
pub(super) const WS_EX_NOPARENTNOTIFY: u32 = 0x0004;
/// PSPCB_CREATE。
pub(super) const PSPCB_CREATE: u32 = 2;
/// TCM_SETIMAGELIST。
pub(super) const TCM_SETIMAGELIST: u32 = 0x1303;
/// ILC_COLOR32 | ILC_MASK。
pub(super) const PAGE_ICONS: u32 = 0x0021;
/// PSP_USEHICON。
pub(super) const PSP_USEHICON: u32 = 0x0002;
/// TCM_INSERTITEMA。
pub(super) const TCM_INSERTITEMA: u32 = 0x1307;
pub(super) const TCM_INSERTITEMW: u32 = 0x133E;
/// TCIF_TEXT。
pub(super) const TCIF_TEXT: u32 = 0x0001;
/// TCIF_IMAGE。
pub(super) const TCIF_IMAGE: u32 = 0x0002;
/// WM_NOTIFY。
pub(super) const WM_NOTIFY: u32 = 0x004E;
/// PSN_SETACTIVE。
pub(super) const PSN_SETACTIVE: u32 = 0xFFFF_FF38;
/// PSN_QUERYINITIALFOCUS。
pub(super) const PSN_QUERYINITIALFOCUS: u32 = 0xFFFF_FF2B;
/// SW_SHOW。
pub(super) const SW_SHOW: u32 = 5;
/// WM_GETDLGCODE。
pub(super) const WM_GETDLGCODE: u32 = 0x0087;
/// DM_SETDEFID。
pub(super) const DM_SETDEFID: u32 = 0x0401;
/// DLGC_DEFPUSHBUTTON。
pub(super) const DLGC_DEFPUSHBUTTON: u32 = 0x0010;
/// DLGC_UNDEFPUSHBUTTON。
pub(super) const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
/// PSM_PRESSBUTTON。
pub(super) const PSM_PRESSBUTTON: u32 = 0x0471;
/// PSM のメッセージの番号の始めと終わり。
pub(super) const PSM_FIRST: u32 = 0x0465;
pub(super) const PSM_LAST: u32 = 0x04A5;
/// PSBTN_OK。
pub(super) const PSBTN_OK: u32 = 3;
/// PSM_SETCURSEL。
pub(super) const PSM_SETCURSEL: u32 = 0x0465;
/// TCM_SETCURSEL。
pub(super) const TCM_SETCURSEL: u32 = 0x130C;
/// PSBTN_APPLYNOW。
pub(super) const PSBTN_APPLYNOW: u32 = 4;
/// PSM_CHANGED。
pub(super) const PSM_CHANGED: u32 = 0x0468;
/// PSM_GETCURRENTPAGEHWND。
pub(super) const PSM_GETCURRENTPAGEHWND: u32 = 0x0476;
/// PSM_RESTARTWINDOWS。
pub(super) const PSM_RESTARTWINDOWS: u32 = 0x0469;
/// PSM_REBOOTSYSTEM。
pub(super) const PSM_REBOOTSYSTEM: u32 = 0x046A;
/// PSM_CANCELTOCLOSE。
pub(super) const PSM_CANCELTOCLOSE: u32 = 0x046B;
/// PSM_QUERYSIBLINGS。
pub(super) const PSM_QUERYSIBLINGS: u32 = 0x046C;
/// PSM_UNCHANGED。
pub(super) const PSM_UNCHANGED: u32 = 0x046D;
/// PSM_APPLY。
pub(super) const PSM_APPLY: u32 = 0x046E;
/// PSM_SETTITLEA。
pub(super) const PSM_SETTITLEA: u32 = 0x046F;
/// PSM_SETCURSELID。
pub(super) const PSM_SETCURSELID: u32 = 0x0472;
/// PSM_SETFINISHTEXTA。
pub(super) const PSM_SETFINISHTEXTA: u32 = 0x0473;
/// PSM_GETTABCONTROL。
pub(super) const PSM_GETTABCONTROL: u32 = 0x0474;
/// PSM_SETTITLEW。
pub(super) const PSM_SETTITLEW: u32 = 0x0478;
/// PSM_SETFINISHTEXTW。
pub(super) const PSM_SETFINISHTEXTW: u32 = 0x0479;
/// ID_PSRESTARTWINDOWS。
pub(super) const ID_PSRESTARTWINDOWS: u32 = 2;
/// ID_PSREBOOTSYSTEM。
pub(super) const ID_PSREBOOTSYSTEM: u32 = 3;
/// PSM_REMOVEPAGE。
pub(super) const PSM_REMOVEPAGE: u32 = 0x0466;
/// PSM_ADDPAGE。
pub(super) const PSM_ADDPAGE: u32 = 0x0467;
/// PSM_INSERTPAGE。
pub(super) const PSM_INSERTPAGE: u32 = 0x0477;
/// TCM_DELETEITEM。
pub(super) const TCM_DELETEITEM: u32 = 0x1308;
/// PSM_HWNDTOINDEX。
pub(super) const PSM_HWNDTOINDEX: u32 = 0x0481;
/// 適用のボタンの番号。
pub(super) const APPLY_ID: u32 = 0x3021;
/// SWP_NOSIZE。
pub(super) const SWP_NOSIZE: u32 = 0x0001;
/// SWP_NOMOVE。
pub(super) const SWP_NOMOVE: u32 = 0x0002;
/// WM_ACTIVATE。
pub(super) const WM_ACTIVATE: u32 = 0x0006;
/// WM_DESTROY。
pub(super) const WM_DESTROY: u32 = 0x0002;
/// BM_SETSTYLE。
pub(super) const BM_SETSTYLE: u32 = 0x00F4;
/// WM_ERASEBKGND。
pub(super) const WM_ERASEBKGND: u32 = 0x0014;
/// WM_PAINT。
pub(super) const WM_PAINT: u32 = 0x000F;
/// WM_NCPAINT。
pub(super) const WM_NCPAINT: u32 = 0x0085;
/// DWLP_MSGRESULT。
pub(super) const DWLP_MSGRESULT: u32 = 0;
/// PSBTN_CANCEL。
pub(super) const PSBTN_CANCEL: u32 = 5;
/// PSN_QUERYCANCEL。
pub(super) const PSN_QUERYCANCEL: u32 = 0xFFFF_FF2F;
/// PSN_RESET。
pub(super) const PSN_RESET: u32 = 0xFFFF_FF35;
/// PSN_KILLACTIVE。
pub(super) const PSN_KILLACTIVE: u32 = 0xFFFF_FF37;
/// PSN_APPLY。
pub(super) const PSN_APPLY: u32 = 0xFFFF_FF36;
/// 適用の後にページが受ける知らせ (-211)。
pub(super) const PSN_APPLIED: u32 = 0xFFFF_FF2D;
/// WM_COMMAND。
pub(super) const WM_COMMAND: u32 = 0x0111;
/// IDOK。
pub(super) const IDOK: u32 = 1;
/// IDCANCEL。
pub(super) const IDCANCEL: u32 = 2;
/// タブのコントロールのクラス。
pub(super) const TAB_CLASS: &[u8] = b"SysTabControl32\0";
/// PSH_WIZARD。
pub(super) const PSH_WIZARD: u32 = 0x0020;
/// PSM_SETWIZBUTTONS。
pub(super) const PSM_SETWIZBUTTONS: u32 = 0x0470;
/// PSBTN_BACK。
pub(super) const PSBTN_BACK: u32 = 0;
/// PSBTN_NEXT。
pub(super) const PSBTN_NEXT: u32 = 1;
/// PSBTN_FINISH。
pub(super) const PSBTN_FINISH: u32 = 2;
/// PSN_WIZBACK。
pub(super) const PSN_WIZBACK: u32 = 0xFFFF_FF32;
/// PSN_WIZNEXT。
pub(super) const PSN_WIZNEXT: u32 = 0xFFFF_FF31;
/// PSN_WIZFINISH。
pub(super) const PSN_WIZFINISH: u32 = 0xFFFF_FF30;
/// WM_ENABLE。
pub(super) const WM_ENABLE: u32 = 0x000A;
