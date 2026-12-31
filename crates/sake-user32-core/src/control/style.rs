//! システムのコントロールの様式のビット。

/// WS_BORDER。
pub const WS_BORDER: u32 = 0x0080_0000;
/// WS_VSCROLL。
pub const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_VISIBLE。
pub const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_CHILD。
pub const WS_CHILD: u32 = crate::restyle::WS_CHILD;
/// WS_EX_STATICEDGE。
pub const WS_EX_STATICEDGE: u32 = 0x0002_0000;
/// WS_EX_CLIENTEDGE。
pub const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

/// SS_TYPEMASK。
pub const SS_TYPEMASK: u32 = 0x1F;
/// SS_LEFT。
pub const SS_LEFT: u32 = 0x00;
/// SS_CENTER。
pub const SS_CENTER: u32 = 0x01;
/// SS_RIGHT。
pub const SS_RIGHT: u32 = 0x02;
/// SS_BITMAP。
pub const SS_BITMAP: u32 = 0x0E;
/// SS_GRAYFRAME。
pub const SS_GRAYFRAME: u32 = 0x08;
/// SS_BLACKRECT (塗りつぶした矩形と枠。guest/dlgrects.golden)。
pub const SS_BLACKRECT: u32 = 0x04;
/// SS_GRAYRECT。
pub const SS_GRAYRECT: u32 = 0x05;
/// SS_WHITERECT。
pub const SS_WHITERECT: u32 = 0x06;
/// SS_BLACKFRAME。
pub const SS_BLACKFRAME: u32 = 0x07;
/// SS_WHITEFRAME。
pub const SS_WHITEFRAME: u32 = 0x09;
/// SS_ETCHEDHORZ。
pub const SS_ETCHEDHORZ: u32 = 0x10;
/// SS_ETCHEDVERT。
pub const SS_ETCHEDVERT: u32 = 0x11;
/// SS_ETCHEDFRAME。
pub const SS_ETCHEDFRAME: u32 = 0x12;
/// SS_NOTIFY。
pub const SS_NOTIFY: u32 = 0x0100;
/// SS_SUNKEN。
pub const SS_SUNKEN: u32 = 0x1000;
/// SS_NOPREFIX。
pub const SS_NOPREFIX: u32 = 0x0080;
/// 測った Static の旗 (SS_NOPREFIX・SS_NOTIFY・SS_CENTERIMAGE・SS_SUNKEN)。
pub const STATIC_FLAGS: u32 = 0x0380 | SS_SUNKEN;
/// SS_REALSIZEIMAGE (測ったのは像の Static だけ、guest/dialog.golden の edge 0xd6)。
pub const SS_REALSIZEIMAGE: u32 = 0x0800;
/// 刻んだ線の太さ (WS_EX_STATICEDGE の二つ分)。
pub const ETCHED_THICKNESS: i32 = 2;
/// BS_PUSHBUTTON。
pub const BS_PUSHBUTTON: u32 = 0x00;
/// BS_DEFPUSHBUTTON。
pub const BS_DEFPUSHBUTTON: u32 = 0x01;
/// BS_GROUPBOX。
pub const BS_GROUPBOX: u32 = 0x07;
/// BS_OWNERDRAW。
pub const BS_OWNERDRAW: u32 = 0x0B;
/// ES_MULTILINE。
pub const ES_MULTILINE: u32 = 0x0004;
/// ES_AUTOVSCROLL・ES_AUTOHSCROLL・ES_NOHIDESEL・ES_READONLY・ES_MULTILINE・ES_LEFT。
pub const EDIT_STYLES: u32 = 0x0004 | 0x0040 | 0x0080 | 0x0100 | 0x0800;
/// 子のウィンドウの様式で測った上位の旗 (WS_CHILD・WS_VISIBLE・WS_DISABLED・WS_BORDER・WS_GROUP・WS_TABSTOP)。
pub const COMMON: u32 = 0x4000_0000 | 0x1000_0000 | 0x0800_0000 | WS_BORDER | 0x0002_0000 | 0x0001_0000;
/// LBS_NOTIFY。
pub const LBS_NOTIFY: u32 = 0x0001;
/// PBS_SMOOTH。
pub const PBS_SMOOTH: u32 = 0x0001;
/// CBS_DROPDOWN。
pub const CBS_DROPDOWN: u32 = 0x0002;
/// CBS_AUTOHSCROLL。
pub const CBS_AUTOHSCROLL: u32 = 0x0040;
/// CBS_SORT。
pub const CBS_SORT: u32 = 0x0100;
/// CBS_HASSTRINGS。
pub const CBS_HASSTRINGS: u32 = 0x0200;
/// コンボボックスの中の Edit の番号。
pub const COMBO_EDIT_ID: u32 = 1001;
/// コンボボックスの中の Edit の様式 (ES_COMBO の 0x200 と ES_NOHIDESEL)。
pub const COMBO_EDIT_STYLE: u32 = WS_CHILD | WS_VISIBLE | 0x0200 | 0x0100;
/// ES_AUTOHSCROLL。
pub const ES_AUTOHSCROLL: u32 = 0x0080;
/// コンボボックスの中の Edit の周りの余白 (Windows 実機 guest/dialog.golden の inner の rect)。
pub const COMBO_EDIT_MARGIN: i32 = 3;
/// コンボボックスの高さの、フォントの tmHeight に足す数。
pub const COMBO_EXTRA_HEIGHT: i32 = 8;
/// SS_LEFTNOWORDWRAP: 折り返さない固定文。
pub const SS_LEFTNOWORDWRAP: u32 = 0x0C;
/// SS_ICON。
pub const SS_ICON: u32 = 0x0003;
/// SS_CENTERIMAGE。
pub const SS_CENTERIMAGE: u32 = 0x0200;
/// SBS_VERT。
pub const SBS_VERT: u32 = 0x0001;
