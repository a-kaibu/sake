//! RichEdit のクラス (riched32 の RICHEDIT と、riched32 が一緒に読み込む riched20 の RichEdit20A) と、ダイアログの子に作る
//! RICHEDIT のコントロール。体験版 206195984562 (WinRAR の自己解凍書庫) は riched32.dll を読み込み、ダイアログの複数行の
//! Edit を同じ所の RICHEDIT に替える。
//!
//! Windows 実機 (808、guest/richedit.golden) で測ったこと:
//! - riched32.dll を読み込む前は RichEdit のクラスが無く (GetClassInfoExA は ERROR_CLASS_DOES_NOT_EXIST)、読み込むと RICHEDIT と
//!   RichEdit20A が在る。どちらも様式 CS_GLOBALCLASS | CS_PARENTDC | CS_DBLCLKS、クラスの追加のバイト 0、ウィンドウの追加の
//!   バイト 4、モジュール NULL、アイコン・カーソル・小さいアイコン NULL、背景 COLOR_WINDOW + 1、メニューの名前 NULL で、
//!   GetClassInfoExA は名前のポインタを問うたものにし、最後のエラーを変えない。msftedit の RICHEDIT50W は無い。
//! - ダイアログの子に CreateWindowExA("RichEdit", 0x50A10844) で作ると、様式から WS_VSCROLL が外れ、拡張の様式は
//!   WS_EX_CLIENTEDGE になり、クラスの名前は RICHEDIT。クライアントは各辺 3 (WS_BORDER の 1 と WS_EX_CLIENTEDGE の 2) 内側。
//!   ダイアログの手続きは WM_PARENTNOTIFY だけを受け、最後のエラーは ERROR_ACCESS_DENIED になる。
//! - WM_GETFONT は WM_SETFONT の後も 0、WM_GETTEXTLENGTH は 0、EM_GETLIMITTEXT は初め 0x7FFF。WM_SETFONT は 1 を返して
//!   最後のエラーを ERROR_INVALID_HANDLE にする。EM_EXLIMITTEXT (0, 0x400000) は 0 を返し、上限を 0x400000 にする。
//!   どれもダイアログの手続きにメッセージを送らない。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::callback::Then;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use super::child::WM_PARENTNOTIFY;
use super::control::{self, Control, Kind, SystemClass};
use super::family::Family;
use super::{Encoding, Hwnd, Role, class_key};

pub(super) use sake_user32_core::classes::query::ansi::{RICH_CLASS_BACKGROUND as CLASS_BACKGROUND, RICH_CLASS_STYLE as CLASS_STYLE};
/// 測った作成の様式 (WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WS_TABSTOP | ES_READONLY | ES_AUTOVSCROLL | ES_MULTILINE)。
const MEASURED_STYLE: u32 = 0x4000_0000 | 0x1000_0000 | 0x0080_0000 | 0x0020_0000 | 0x0001_0000 | 0x0800 | 0x0040 | 0x0004;
/// WS_VSCROLL (作ると外れる)。
const WS_VSCROLL: u32 = 0x0020_0000;
/// 作った RICHEDIT の文字の数の上限 (guest/richedit.golden の rich.font の limit)。
const DEFAULT_LIMIT: u32 = 0x7FFF;
/// WM_CREATE (WM_PARENTNOTIFY の wParam の下の語)。
use sake_user32_core::wm::WM_CREATE;
/// WM_GETTEXTLENGTH。
use sake_user32_core::wm::WM_GETTEXTLENGTH;
/// WM_DESTROY。
use sake_user32_core::wm::WM_DESTROY;
/// WM_NCDESTROY。
use sake_user32_core::wm::WM_NCDESTROY;
/// EM_GETLIMITTEXT。
const EM_GETLIMITTEXT: u32 = 0x00D5;
/// EM_GETLINECOUNT。
const EM_GETLINECOUNT: u32 = 0x00BA;
/// EM_LINEINDEX。
const EM_LINEINDEX: u32 = 0x00BB;
/// EM_REPLACESEL。
const EM_REPLACESEL: u32 = 0x00C2;
/// EM_GETFIRSTVISIBLELINE。
const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
/// EM_POSFROMCHAR。
const EM_POSFROMCHAR: u32 = 0x00D6;
/// WM_PRINTCLIENT。
use sake_user32_core::wm::WM_PRINTCLIENT;
/// EM_GETCHARFORMAT。
const EM_GETCHARFORMAT: u32 = 0x043A;
/// EM_GETEVENTMASK。
const EM_GETEVENTMASK: u32 = 0x043B;
/// EM_SETCHARFORMAT。
const EM_SETCHARFORMAT: u32 = 0x0444;
/// EM_EXLIMITTEXT。
pub(super) const EM_EXLIMITTEXT: u32 = 0x0435;

/// 大文字にしたクラスの名前 `key` の RichEdit のクラス。
///
/// # 契約
/// - 拒む: RICHEDIT・RICHEDIT20A・RICHEDIT20W でない名前は `None`
/// - 後: その三つはそのクラス @test(rich_classes_are_named_like_windows)
#[must_use]
pub(super) fn class_named(key: &[u8]) -> Option<SystemClass> {
    [SystemClass::RichEdit, SystemClass::RichEdit20A, SystemClass::RichEdit20W].into_iter().find(|class| class_key(class.name().to_vec()) == key)
}

/// 名前 `key` の RichEdit のクラスが今在るか (RICHEDIT は riched32 を、RichEdit20A と RichEdit20W は riched20 を読み込んだか)。
///
/// # 契約
/// - 拒む: RichEdit のクラスの名前でないか、そのクラスを作る DLL を読み込んでいなければ `None`
/// - 後: 他はそのクラス @test(sake::guests richedit::the_default_host_matches_windows)
pub(super) fn present(ctx: &Ctx<'_, '_, User>, key: &[u8]) -> Option<SystemClass> {
    let class = class_named(key)?;
    let maker = if class == SystemClass::RichEdit { "riched32" } else { "riched20" };
    super::needs::table_loaded(ctx, maker).then_some(class)
}

/// 作成の引数 (CreateWindowExA の順) が測った RICHEDIT の作り方か。
///
/// # 契約
/// - 後: 拡張の様式 0、様式 [`MEASURED_STYLE`]、作成の引数 NULL、幅と高さが負でないなら真 @test(only_the_measured_creation_is_taken)
#[must_use]
const fn measured_creation(args: &[u32; 12]) -> bool {
    let [ex_style, _, _, style, _, _, cx, cy, _, _, _, param] = *args;
    ex_style == 0 && style == MEASURED_STYLE && param == 0 && cx.cast_signed() >= 0 && cy.cast_signed() >= 0
}

/// CreateWindowExA でダイアログ `parent` の子に、クラス `class` (RichEdit のクラス) のウィンドウを作る。
///
/// # 契約
/// - 拒む: RichEdit20A、DefDlgProcA の手続きのままのダイアログでない親、見えるダイアログ、[`measured_creation`] でない引数、空でない
///   (NULL を含む) 文字は `End`。ウィンドウの番号が尽きれば `Limit`。文字を読めなければ access violation
/// - 後: 様式から WS_VSCROLL を外し拡張の様式を WS_EX_CLIENTEDGE にした RICHEDIT を、親のクライアントの (x, y) から (cx, cy) の
///   大きさで子の並びの終わりに作り、クライアントを枠の分 (3) 内側にし、最後のエラーを ERROR_ACCESS_DENIED にしてから
///   ダイアログに WM_PARENTNOTIFY (WM_CREATE と番号、子) を送り、子のハンドルを返す (guest/richedit.golden の create) @test(sake::guests richedit::the_default_host_matches_windows)
/// - 順序: 確かめる → 作る → 最後のエラー → WM_PARENTNOTIFY
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12], SystemClass) -> Result<Reply, End>)]
pub(super) fn create_child(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12], class: SystemClass) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let at = ctx.at();
    let [_, _, title, style, x, y, cx, cy, parent, menu, instance, _] = args;
    if class != SystemClass::RichEdit {
        return Err(unsupported(API, User32Case::UnmeasuredRichEditClass));
    }
    let Some(dialog) = control::own_dialog(ctx, Hwnd(parent))? else {
        return Err(unsupported(API, User32Case::RichEditOutsideDialog));
    };
    if ctx.dll().windows.shown(dialog.hwnd()) {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    if !measured_creation(&args) || title == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredRichEditCreation));
    }
    match abi::read_name(ctx.core().process, ctx.env(), Va::new(title), 1, unsupported(API, User32Case::UnmeasuredRichEditCreation)).or_raise(at)? {
        Ok(text) if text.is_empty() => {}
        Ok(_) => return Err(unsupported(API, User32Case::UnmeasuredRichEditCreation)),
        Err(reply) => return Ok(reply),
    }
    let origin = ctx.dll().window(parent).map(|window| sake_geom::Point { x: window.client().left, y: window.client().top }).ok_or(state("ダイアログが無い"))?;
    let window = sake_user32_core::control::calc::child_rect(origin, sake_geom::Point { x, y }, sake_geom::Size { width: cx, height: cy });
    let ex_style = control::WS_EX_CLIENTEDGE;
    let client = super::dialog::inset(window, super::dialog::child_edge(style, ex_style));
    let kind = Kind::RichEdit { limit: DEFAULT_LIMIT, whole: false };
    let created_error = kind.created_error();
    let prepares = kind.prepares(style);
    let style = sake_user32_core::control::calc::Bit { mask: WS_VSCROLL, on: false }.applied(style);
    let shape = super::dialog::Shape {
        class, style, ex_style, window, client, text: sake::text::Wide::default(),
        family: Family::Child { parent: dialog.hwnd(), id: menu }, role: Role::Control(Control::new(kind, 0)),
    };
    let child = super::dialog::insert(ctx, instance, shape)?;
    ctx.dll_mut().local.metrics.control_created(prepares);
    if let Some(error) = created_error {
        ctx.set_last_error(error)?;
    }
    let notify = sake_user32_core::bits::Pair { high: menu, low: WM_CREATE }.value();
    control::send_dialog(ctx, dialog, WM_PARENTNOTIFY, notify, child.0, Then::Value(child.0))
}

/// RICHEDIT の手続き ([`control::control_proc`] から)。
///
/// # 契約
/// - 拒む: 見える RICHEDIT への WM_SETFONT、0 でない wParam か 0 の上限の EM_EXLIMITTEXT、測っていないメッセージ (WM_SETTEXT・
///   WM_GETTEXT・WM_GETDLGCODE などを含む) は `End`
/// - 後: WM_GETFONT は 0、WM_GETTEXTLENGTH は文字の長さ、EM_GETLIMITTEXT は上限、WM_SETFONT は最後のエラーを
///   ERROR_INVALID_HANDLE にして 1、EM_EXLIMITTEXT は上限を lParam にして 0、WM_DESTROY・WM_NCDESTROY は 0 (guest/richedit.golden) @test(sake::guests richedit::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let Role::Control(Control { kind: Kind::RichEdit { limit, .. }, .. }) = ctx.dll().roles.of(hwnd) else {
        return Err(state("RICHEDIT でない"));
    };
    let limit = *limit;
    match message {
        WM_GETTEXTLENGTH => super::wintext::default_text_length(ctx, super::Encoding::Ansi, hwnd).map(Reply::Return),
        EM_GETLIMITTEXT => Ok(Reply::Return(limit)),
        control::WM_SETFONT => {
            if ctx.dll().windows.shown(hwnd) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            // WM_GETFONT は 0 のまま、書体だけを替える (guest/sfxrich.ja-golden の fonted)。
            control::set_font(ctx, hwnd, wparam)?;
            ctx.fail(WinError::INVALID_HANDLE, 1)
        }
        EM_EXLIMITTEXT => {
            if wparam != 0 || lparam == 0 {
                return Err(unsupported(API, User32Case::UnmeasuredRichEditMessage));
            }
            if let Some(Role::Control(Control { kind: Kind::RichEdit { limit, .. }, .. })) = ctx.dll_mut().roles.of_mut(hwnd) {
                *limit = lparam;
            }
            Ok(Reply::Return(0))
        }
        control::edit::EM_GETSEL => text::selected(ctx, hwnd, (wparam, lparam)),
        control::focus::EM_SETSEL => text::select(ctx, hwnd, wparam, lparam),
        EM_REPLACESEL => text::append(ctx, hwnd, wparam, lparam),
        EM_GETCHARFORMAT => text::format(ctx, hwnd, lparam),
        EM_SETCHARFORMAT => text::set_format(ctx, hwnd, wparam, lparam),
        EM_GETLINECOUNT => text::line_count(ctx, hwnd),
        EM_LINEINDEX => text::line_index(ctx, hwnd, wparam),
        EM_GETFIRSTVISIBLELINE => text::first_line(ctx, hwnd),
        EM_POSFROMCHAR => text::position(ctx, hwnd, wparam, lparam),
        super::wintext::WM_GETTEXT => super::wintext::default_get_text(ctx, Encoding::Ansi, hwnd, wparam, lparam),
        // 知らせの印は初めから 0、WM_PRINTCLIENT は何も描かない (guest/sfxrich.ja-golden の events・one)。
        control::WM_GETFONT | WM_DESTROY | WM_NCDESTROY | EM_GETEVENTMASK | WM_PRINTCLIENT | super::seq::WM_IME_SETCONTEXT => Ok(Reply::Return(0)),
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS => control::focus::edit(ctx, hwnd, message),
        super::retrieve::WM_PAINT => control::paint::paint_message(ctx, hwnd),
        _ => Err(unsupported(API, User32Case::UnmeasuredRichEditMessage)),
    }
}

pub(super) mod text;

#[cfg(test)]
mod tests {
    use super::{MEASURED_STYLE, SystemClass, class_named, measured_creation};

    /// RichEdit のクラスは大文字にした名前 (大小を区別しない) で引け、RICHEDIT50W や他の名前は引けない。
    #[test]
    fn rich_classes_are_named_like_windows() {
        assert_eq!(class_named(b"RICHEDIT"), Some(SystemClass::RichEdit));
        assert_eq!(class_named(b"RICHEDIT20A"), Some(SystemClass::RichEdit20A));
        assert_eq!(class_named(b"RICHEDIT20W"), Some(SystemClass::RichEdit20W));
        assert_eq!(class_named(b"RICHEDIT50W"), None);
        assert_eq!(class_named(b"RichEdit"), None);
        assert_eq!(class_named(b"EDIT"), None);
    }

    /// 測った様式と、拡張の様式 0・作成の引数 NULL・負でない大きさだけを作る。
    #[test]
    fn only_the_measured_creation_is_taken() {
        let args = [0, 0, 0, MEASURED_STYLE, 0x71, 0x0E, 0x18D, 0xC6, 0x1_0000, 0x67, 0x40_0000, 0];
        assert!(measured_creation(&args));
        let mut other = args;
        other[3] = MEASURED_STYLE & !0x0020_0000;
        assert!(!measured_creation(&other));
        let mut other = args;
        other[0] = 0x200;
        assert!(!measured_creation(&other));
        let mut other = args;
        other[11] = 4;
        assert!(!measured_creation(&other));
        let mut other = args;
        other[6] = u32::MAX;
        assert!(!measured_creation(&other));
    }
}
