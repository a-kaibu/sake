//! ComboExProc のメッセージの振り分け。

use super::*;
use sake::win::api::TRUE;
use sake::win::args::{Hwnd as Window, Lparam, MessageNumber, Wparam};

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_GETTEXT: u32 = 0x000D;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_NOTIFYFORMAT: u32 = 0x0055;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_UAHDESTROYWINDOW: u32 = 0x0090;
const WM_COMMAND: u32 = 0x0111;
const WM_PARENTNOTIFY: u32 = 0x0210;
/// NF_QUERY。
const NF_QUERY: u32 = 3;
const CB_GETCOUNT: u32 = 0x0146;
const CB_GETCURSEL: u32 = 0x0147;
const CB_RESETCONTENT: u32 = 0x014B;
const CB_SETCURSEL: u32 = 0x014E;
const CB_GETITEMHEIGHT: u32 = 0x0154;
const CBEM_SETIMAGELIST: u32 = 0x0402;
const CBEM_GETCOMBOCONTROL: u32 = 0x0406;
const CBEM_GETEDITCONTROL: u32 = 0x0407;
const CBEM_INSERTITEMW: u32 = 0x040B;
const CBEM_GETITEMW: u32 = 0x040D;
const CBEM_SETEXTENDEDSTYLE: u32 = 0x040E;
/// CCM_SETUNICODEFORMAT。
const CCM_SETUNICODEFORMAT: u32 = 0x2005;
/// CBES_EX_PATHWORDBREAKPROC。
const PATH_BREAKS: u32 = 4;

/// WM_NCCREATE: WS_BORDER を外して DefWindowProcW に渡す。
///
/// # 契約
/// - 拒む: 記録していない様式なら `End`
/// - 後: 様式を直して DefWindowProcW @test(sake::guests comboex::the_default_host_matches_windows)
fn born(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, [value, structure]: [u32; 2]) -> Result<Reply, End> {
    let creating::Creating { style, .. } = match creating::creating(ctx, structure)? {
        Ok(creating) => creating,
        Err(reply) => return Ok(reply),
    };
    comboex::style(style).ok_or(unsupported(API, Comctl32Case::ComboExStyle))?;
    let window = ctx.under_mut().user.windows.get_mut(Hwnd(hwnd)).ok_or(unsupported(API, Comctl32Case::ComboExWindow))?;
    window.style = comboex::unframed(window.style);
    user32(ctx, "DefWindowProcW", vec![hwnd, WM_NCCREATE, value, structure], Stage::Defaulted)
}

/// WM_CREATE: 中のコンボボックスと Edit を作り、親に WM_NOTIFYFORMAT を送る。
///
/// # 契約
/// - 拒む: 子でないウィンドウと、中を作れないときは `End`
/// - 後: 状態を覚えて親へ問う @test(sake::guests comboex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 中のウィンドウを作った後で止まる
fn create(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    let (parent, _) = family(ctx, hwnd)?;
    let version6 = crate::needs::is_version6(ctx)?;
    let inner = sake_user32::controls::inner_combo(&mut ctx.on::<User>(), Hwnd(hwnd))?;
    let state = Held { items: Items::default(), version6, combo: inner.combo.0, edit: inner.edit.0, images: 0, extended: 0 };
    ctx.dll_mut().comboexes.insert(hwnd, state);
    user32(ctx, "SendMessageW", vec![parent.0, WM_NOTIFYFORMAT, hwnd, NF_QUERY], Stage::Notified(hwnd))
}

/// CBEM_SETIMAGELIST: 画像の並びを替えて Edit を置き直し、前の並びを返す。
///
/// # 契約
/// - 拒む: 16 画素でない並びなら `End`
/// - 後: 前の並び @test(sake::guests comboex::the_default_host_matches_windows)
fn images(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, list: u32) -> Result<Reply, End> {
    let side = i32::try_from(comboex::IMAGE).ok();
    let size = crate::imagelist::image_size(ctx.dll(), list);
    if !size.is_some_and(|size| Some(size.width) == side && Some(size.height) == side) {
        return Err(unsupported(API, Comctl32Case::ComboExMessage));
    }
    let old = core::mem::replace(&mut held(ctx.dll_mut(), hwnd)?.images, list);
    // 版 6 は画像の並びで項目が高くなる。高さを直した後の WM_WINDOWPOSCHANGED が中を置く。
    if let Some(reply) = sized(ctx, hwnd, Stage::Told(None, old))? {
        return Ok(reply);
    }
    layout(ctx, hwnd)?;
    Ok(Reply::Return(old))
}

/// ComboBoxEx32 の手続き。
///
/// # 契約
/// - 拒む: 画面に出す描画のメッセージ、測っていないメッセージと引数、状態の無いウィンドウへの CB_*・CBEM_* なら `End`
/// - 後: 作成・破棄・位置のメッセージは DefWindowProcW と同じ (高さは決まりの高さに直す)、項目のメッセージは項目を読み書きする @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んだ user32 の関数の失敗
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn comboex_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Window, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let (window, value, pointer) = (hwnd.0, wparam.0, lparam.0);
    match message.0 {
        WM_NCCREATE => born(ctx, window, [value, pointer]),
        WM_CREATE => create(ctx, window),
        WM_NCDESTROY => {
            ctx.dll_mut().comboexes.remove(&window);
            Ok(Reply::Return(0))
        }
        WM_WINDOWPOSCHANGED => {
            if let Some(reply) = sized(ctx, window, Stage::Resized)? {
                return Ok(reply);
            }
            layout(ctx, window)?;
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        WM_DESTROY | WM_MOVE | WM_SIZE | WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_NOTIFYFORMAT | WM_STYLECHANGING | WM_STYLECHANGED | WM_NCCALCSIZE | WM_UAHDESTROYWINDOW | WM_PARENTNOTIFY => {
            user32(ctx, "DefWindowProcW", vec![window, message.0, value, pointer], Stage::Defaulted)
        }
        WM_GETTEXT | WM_GETTEXTLENGTH => {
            let edit = held(ctx.dll_mut(), window)?.edit;
            user32(ctx, "SendMessageW", vec![edit, message.0, value, pointer], Stage::Defaulted)
        }
        WM_COMMAND if pointer == held(ctx.dll_mut(), window)?.combo => {
            let (parent, id) = family(ctx, window)?;
            let told = comboex::edit_change(comboex::Command { wparam: value, id }).ok_or(unsupported(API, Comctl32Case::ComboExMessage))?;
            user32(ctx, "SendMessageW", vec![parent.0, WM_COMMAND, told, window], Stage::Defaulted)
        }
        CCM_SETUNICODEFORMAT if value == 1 => {
            held(ctx.dll_mut(), window)?;
            Ok(Reply::Return(TRUE))
        }
        CBEM_SETIMAGELIST if value == 0 => images(ctx, window, pointer),
        CBEM_SETEXTENDEDSTYLE if value == PATH_BREAKS && pointer == PATH_BREAKS => Ok(Reply::Return(core::mem::replace(&mut held(ctx.dll_mut(), window)?.extended, pointer))),
        CBEM_GETCOMBOCONTROL => Ok(Reply::Return(held(ctx.dll_mut(), window)?.combo)),
        CBEM_GETEDITCONTROL => Ok(Reply::Return(held(ctx.dll_mut(), window)?.edit)),
        CBEM_INSERTITEMW if value == 0 => items::insert(ctx, window, pointer),
        CBEM_GETITEMW if value == 0 => items::get(ctx, window, pointer),
        CB_GETCOUNT => {
            let count = held(ctx.dll_mut(), window)?.items.items.len();
            Ok(Reply::Return(u32::try_from(count).map_err(|_| unsupported(API, Comctl32Case::ComboExMessage))?))
        }
        CB_GETCURSEL => Ok(Reply::Return(held(ctx.dll_mut(), window)?.items.current())),
        CB_SETCURSEL => items::choose(ctx, window, value),
        CB_GETITEMHEIGHT if value == u32::MAX => {
            let look = held(ctx.dll_mut(), window)?.look();
            Ok(Reply::Return(comboex::item_height(look).cast_unsigned()))
        }
        CB_RESETCONTENT => {
            let left = held(ctx.dll_mut(), window)?.items.clear();
            items::deleting(ctx, window, left)
        }
        _ => Err(unsupported(API, Comctl32Case::ComboExMessage)),
    }
}
