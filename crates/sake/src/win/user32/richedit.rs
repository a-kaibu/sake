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

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::callback::Then;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::child::WM_PARENTNOTIFY;
use super::control::{self, Control, Kind, SystemClass};
use super::family::Family;
use super::{Hwnd, Rect, Role, class_key};

/// RichEdit のクラスの様式 (CS_GLOBALCLASS | CS_PARENTDC | CS_DBLCLKS、guest/richedit.golden の style)。
pub(super) const CLASS_STYLE: u32 = 0x4000 | 0x0080 | 0x0008;
/// RichEdit のクラスの背景 (COLOR_WINDOW + 1、guest/richedit.golden の background)。
pub(super) const CLASS_BACKGROUND: u32 = 5 + 1;
/// 測った作成の様式 (WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WS_TABSTOP | ES_READONLY | ES_AUTOVSCROLL | ES_MULTILINE)。
const MEASURED_STYLE: u32 = 0x4000_0000 | 0x1000_0000 | 0x0080_0000 | 0x0020_0000 | 0x0001_0000 | 0x0800 | 0x0040 | 0x0004;
/// WS_VSCROLL (作ると外れる)。
const WS_VSCROLL: u32 = 0x0020_0000;
/// 作った RICHEDIT の文字の数の上限 (guest/richedit.golden の rich.font の limit)。
const DEFAULT_LIMIT: u32 = 0x7FFF;
/// WNDCLASSEXA の大きさ (cbSize)。
const WNDCLASSEXA_LEN: u32 = 48;
/// msftedit の RichEdit 4.1 のクラスの名前 (大文字)。
const RICHEDIT50W: &[u8] = b"RICHEDIT50W";
/// WM_CREATE (WM_PARENTNOTIFY の wParam の下の語)。
const WM_CREATE: u32 = 0x0001;
/// WM_GETTEXTLENGTH。
const WM_GETTEXTLENGTH: u32 = 0x000E;
/// WM_DESTROY。
const WM_DESTROY: u32 = 0x0002;
/// WM_NCDESTROY。
const WM_NCDESTROY: u32 = 0x0082;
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
const WM_PRINTCLIENT: u32 = 0x0318;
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
/// - 拒む: RICHEDIT と RICHEDIT20A でない名前は `None`
/// - 後: RICHEDIT と RICHEDIT20A はそのクラス @test(rich_classes_are_named_like_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[must_use]
#[flux_rs::spec(fn(&[u8]) -> Option<SystemClass>)]
pub(super) fn class_named(key: &[u8]) -> Option<SystemClass> {
    [SystemClass::RichEdit, SystemClass::RichEdit20A].into_iter().find(|class| class_key(class.name()) == key)
}

/// 名前 `key` の RichEdit のクラスが今在るか (riched32 を読み込んだか)。
///
/// # 契約
/// - 拒む: RichEdit のクラスの名前でないか、riched32 を読み込んでいなければ `None`
/// - 後: RichEdit のクラスの名前で、riched32 を読み込んでいればそのクラス @test(sake::guests richedit::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&Ctx<User>, &[u8]) -> Option<SystemClass>)]
pub(super) fn present(ctx: &Ctx<'_, '_, User>, key: &[u8]) -> Option<SystemClass> {
    class_named(key).filter(|_| super::needs::table_loaded(ctx, "riched32"))
}

/// # 契約
/// - 拒む: NULL でないモジュール、アトム、RichEdit のクラスと RICHEDIT50W でない名前、ゲストが同じ名前のクラスを登録したとき、
///   読み込んだ msftedit、読めないか 48 でない cbSize、書けない WNDCLASSEXA は `End`。名前を読めなければ access violation
/// - 後: riched32 を読み込んでいれば RICHEDIT・RichEdit20A の WNDCLASSEXA (cbSize はそのまま、様式・手続き・追加のバイト・
///   背景・照会した名前のポインタ、他は 0) を書いてアトムを返し、最後のエラーは変えない。読み込む前の RichEdit のクラスと
///   RICHEDIT50W は WNDCLASSEXA を書かずに ERROR_CLASS_DOES_NOT_EXIST で 0 (guest/richedit.golden の class) @test(sake::guests richedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスを登録した後、書くか最後のエラーを書く途中で止まる
/// - 順序: 名前・クラスの有無・cbSize を確かめてからクラスを登録し、まとめて書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_class_info_ex_a(ctx: &mut Ctx<'_, '_, User>, (instance, class_name, wc): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClassInfoExA";
    if instance != 0 {
        return Err(unsupported(API, User32Case::ModuleClassInfoEx));
    }
    let key = match super::api::name(ctx, API, class_name)? {
        Ok(Ok(text)) => class_key(&text),
        Ok(Err(_)) => return Err(unsupported(API, User32Case::UnmeasuredGlobalClassQuery)),
        Err(reply) => return Ok(reply),
    };
    if ctx.dll().local.classes.values().any(|class| class.key == key && class.instance != 0) {
        return Err(unsupported(API, User32Case::GlobalClassShadowed));
    }
    let Some(class) = class_named(&key) else {
        // msftedit は互換層が作らない DLL で、読み込めない (Windows 実機では読み込むまで RICHEDIT50W が無い)。
        if key.as_slice() == RICHEDIT50W && !super::needs::table_loaded(ctx, "msftedit") {
            return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0);
        }
        return Err(unsupported(API, User32Case::UnmeasuredGlobalClassQuery));
    };
    if present(ctx, &key).is_none() {
        return ctx.fail(WinError::CLASS_DOES_NOT_EXIST, 0);
    }
    if !matches!(abi::read_value::<[u32; 1]>(ctx.core().process, ctx.env(), Va::new(wc)).or_fault()?, Ok([WNDCLASSEXA_LEN])) {
        return Err(unsupported(API, User32Case::UnreadableOrWrongCbSize));
    }
    let (atom, proc_addr) = control::ensure_class(ctx, class)?;
    let fields = class_info_words(proc_addr, class.window_extra(), class_name);
    let bytes: Vec<u8> = crate::guest::le_bytes(&fields);
    let body = wc.checked_add(4).ok_or(unsupported(API, User32Case::UnwritableWndClassExA))?;
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(body), &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableWndClassExA));
    }
    Ok(Reply::Return(u32::from(atom)))
}

/// RichEdit のクラスの WNDCLASSEXA の cbSize の後の 11 語 (style・lpfnWndProc・cbClsExtra・cbWndExtra・hInstance・hIcon・
/// hCursor・hbrBackground・lpszMenuName・lpszClassName・hIconSm)。
///
/// # 契約
/// - 後: 様式 [`CLASS_STYLE`]・手続き `proc_addr`・追加のバイト `window_extra`・背景 [`CLASS_BACKGROUND`]・照会した名前 `name`、他は 0 @kani(rich_class_info_words) @test(sake::guests richedit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32, u32) -> [u32; 11])]
pub(super) const fn class_info_words(proc_addr: u32, window_extra: u32, name: u32) -> [u32; 11] {
    [CLASS_STYLE, proc_addr, 0, window_extra, 0, 0, 0, CLASS_BACKGROUND, 0, name, 0]
}

#[cfg(kani)]
mod proofs;

/// 作成の引数 (CreateWindowExA の順) が測った RICHEDIT の作り方か。
///
/// # 契約
/// - 後: 拡張の様式 0、様式 [`MEASURED_STYLE`]、作成の引数 NULL、幅と高さが負でないなら真 @test(only_the_measured_creation_is_taken)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(&[u32; 12]) -> bool)]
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を読むか、クラスを登録するかウィンドウを作った後、最後のエラーを書く途中で止まる
/// - 順序: 確かめる → 作る → 最後のエラー → WM_PARENTNOTIFY
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    if super::family::shown(ctx.dll(), dialog.hwnd()) {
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
    let origin = ctx.dll().window(parent).map(|window| (window.client.left, window.client.top)).ok_or(state("ダイアログが無い"))?;
    let left = origin.0.saturating_add(x.cast_signed());
    let top = origin.1.saturating_add(y.cast_signed());
    let window = Rect { left, top, right: left.saturating_add(cx.cast_signed()), bottom: top.saturating_add(cy.cast_signed()) };
    let ex_style = control::WS_EX_CLIENTEDGE;
    let client = super::dialog::inset(window, super::dialog::child_edge(style, ex_style));
    let kind = Kind::RichEdit { limit: DEFAULT_LIMIT, whole: false };
    let created_error = kind.created_error();
    let prepares = kind.prepares(style);
    let style = style & !WS_VSCROLL;
    let shape = super::dialog::Shape {
        class, style, ex_style, window, client, text: Vec::new(),
        family: Family::Child { parent: dialog.hwnd(), id: menu }, role: Role::Control(Control { kind, font: 0 }),
    };
    let child = super::dialog::insert(ctx, instance, shape)?;
    ctx.dll_mut().local.metrics.control_created(prepares);
    if let Some(error) = created_error {
        ctx.set_last_error(error)?;
    }
    let notify = (menu & 0xFFFF) << 16 | WM_CREATE;
    control::send_dialog(ctx, dialog, WM_PARENTNOTIFY, notify, child.0, Then::Value(child.0))
}

/// RICHEDIT の手続き ([`control::control_proc`] から)。
///
/// # 契約
/// - 拒む: 見える RICHEDIT への WM_SETFONT、0 でない wParam か 0 の上限の EM_EXLIMITTEXT、測っていないメッセージ (WM_SETTEXT・
///   WM_GETTEXT・WM_GETDLGCODE などを含む) は `End`
/// - 後: WM_GETFONT は 0、WM_GETTEXTLENGTH は文字の長さ、EM_GETLIMITTEXT は上限、WM_SETFONT は最後のエラーを
///   ERROR_INVALID_HANDLE にして 1、EM_EXLIMITTEXT は上限を lParam にして 0、WM_DESTROY・WM_NCDESTROY は 0 (guest/richedit.golden) @test(sake::guests richedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let Some(Role::Control(Control { kind: Kind::RichEdit { limit, .. }, .. })) = ctx.dll().window(hwnd.0).map(|window| &window.role) else {
        return Err(state("RICHEDIT でない"));
    };
    let limit = *limit;
    match message {
        control::WM_GETFONT | WM_DESTROY | WM_NCDESTROY => Ok(Reply::Return(0)),
        WM_GETTEXTLENGTH => Ok(Reply::Return(super::wintext::default_text_length(ctx, hwnd))),
        EM_GETLIMITTEXT => Ok(Reply::Return(limit)),
        control::WM_SETFONT => {
            if super::family::shown(ctx.dll(), hwnd) {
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
            if let Some(Role::Control(Control { kind: Kind::RichEdit { limit, .. }, .. })) = ctx.dll_mut().windows.get_mut(&hwnd).map(|window| &mut window.role) {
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
        super::wintext::WM_GETTEXT => super::wintext::default_get_text(ctx, hwnd, wparam, lparam),
        // 知らせの印は初めから 0、WM_PRINTCLIENT は何も描かない (guest/sfxrich.ja-golden の events・one)。
        EM_GETEVENTMASK | WM_PRINTCLIENT | super::seq::WM_IME_SETCONTEXT => Ok(Reply::Return(0)),
        super::seq::WM_SETFOCUS | super::seq::WM_KILLFOCUS => control::focus::edit(ctx, hwnd, message),
        super::retrieve::WM_PAINT => control::repaint::paint_message(ctx, hwnd),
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
