//! 一覧が受けるメッセージと送る知らせの番号 ([`super`])。

/// LVM_*。
pub(super) const LVM_GETIMAGELIST: u32 = 0x1002;
pub(super) const LVM_SETIMAGELIST: u32 = 0x1003;
pub(super) const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = 0x1036;
pub(super) const LVM_GETEXTENDEDLISTVIEWSTYLE: u32 = 0x1037;
pub(super) const LVM_GETITEMCOUNT: u32 = 0x1004;
pub(super) const LVM_GETITEMA: u32 = 0x1005;
pub(super) const LVM_SETITEMA: u32 = 0x1006;
pub(super) const LVM_INSERTITEMA: u32 = 0x1007;
pub(super) const LVM_DELETEITEM: u32 = 0x1008;
pub(super) const LVM_DELETEALLITEMS: u32 = 0x1009;
pub(super) const LVM_GETNEXTITEM: u32 = 0x100C;
pub(super) const LVM_INSERTCOLUMNA: u32 = 0x101B;
pub(super) const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
pub(super) const LVM_SETCOLUMNWIDTH: u32 = 0x101E;
pub(super) const LVM_GETHEADER: u32 = 0x101F;
pub(super) const LVM_GETSTRINGWIDTHW: u32 = 0x1057;
pub(super) const LVM_SETITEMSTATE: u32 = 0x102B;
pub(super) const LVM_GETITEMSTATE: u32 = 0x102C;
pub(super) const LVM_GETITEMTEXTA: u32 = 0x102D;
pub(super) const LVM_SETITEMTEXTA: u32 = 0x102E;
pub(super) const LVM_GETSELECTEDCOUNT: u32 = 0x1032;
pub(super) const LVM_GETITEMRECT: u32 = 0x100E;
pub(super) const LVM_ENSUREVISIBLE: u32 = 0x1013;
pub(super) const LVM_GETTOPINDEX: u32 = 0x1027;
pub(super) const LVM_GETCOUNTPERPAGE: u32 = 0x1028;

pub(super) const LVM_HITTEST: u32 = 0x1012;
pub(super) const LVM_GETSTRINGWIDTHA: u32 = 0x1011;

pub(super) const LVM_GETSELECTIONMARK: u32 = 0x1042;

pub(super) const LVM_GETISEARCHSTRINGA: u32 = 0x1034;
pub(super) const LVM_SETSELECTIONMARK: u32 = 0x1043;

pub(super) const LVN_ITEMACTIVATE: u32 = 0xFFFF_FF8E;
pub(super) const NM_SETFOCUS: u32 = 0xFFFF_FFF9;
pub(super) const NM_KILLFOCUS: u32 = 0xFFFF_FFF8;
pub(super) const WM_SETFOCUS: u32 = 0x0007;
pub(super) const WM_KILLFOCUS: u32 = 0x0008;
pub(super) const WM_CONTEXTMENU: u32 = 0x007B;
pub(super) const WM_MOUSEMOVE: u32 = 0x0200;
pub(super) const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub(super) const WM_RBUTTONDOWN: u32 = 0x0204;
pub(super) const WM_RBUTTONUP: u32 = 0x0205;
pub(super) const WM_RBUTTONDBLCLK: u32 = 0x0206;
pub(super) const WM_CAPTURECHANGED: u32 = 0x0215;
pub(super) const WM_IME_SETCONTEXT: u32 = 0x0281;
pub(super) const WM_IME_NOTIFY: u32 = 0x0282;

/// DLGC_WANTARROWS と DLGC_WANTCHARS。
pub(super) const DLGC_WANTS: u32 = 0x0081;


/// LVIF_*。
pub(super) const LVIF_TEXT: u32 = 0x0001;
pub(super) const LVIF_PARAM: u32 = 0x0004;
pub(super) const LVIF_STATE: u32 = 0x0008;


/// LVS_SHAREIMAGELISTS (一覧はイメージリストを壊さない) と LVS_EDITLABELS (ラベルを押すと編集を始める)。
pub(super) const LVS_SHAREIMAGELISTS: u32 = 0x0040;
pub(super) const LVS_EDITLABELS: u32 = 0x0200;
/// 見出しを置かない様式と、見出しを押して並べ替えない様式 (Windows 実機 guest/dlglist.golden)。
pub(super) const LVS_NOCOLUMNHEADER: u32 = 0x4000;
pub(super) const LVS_NOSORTHEADER: u32 = 0x8000;

/// LVS_REPORT。
pub(super) const LVS_REPORT: u32 = 0x0001;


/// 全ての項目と、無い項目 (-1)。
pub(super) const NONE: u32 = u32::MAX;

/// CCM_SETUNICODEFORMAT と CCM_GETUNICODEFORMAT。
pub(super) const CCM_SETUNICODEFORMAT: u32 = 0x2005;
pub(super) const CCM_GETUNICODEFORMAT: u32 = 0x2006;
pub(super) const LVM_GETITEMW: u32 = 0x104B;
pub(super) const LVM_SETITEMW: u32 = 0x104C;
pub(super) const LVM_INSERTITEMW: u32 = 0x104D;
pub(super) const LVM_INSERTCOLUMNW: u32 = 0x1061;
pub(super) const LVM_GETITEMTEXTW: u32 = 0x1073;
pub(super) const LVM_SETITEMTEXTW: u32 = 0x1074;

/// WM_NOTIFYFORMAT (NF_QUERY) に UNICODE の親が返す答え。
pub(super) const NFR_UNICODE: u32 = 2;
