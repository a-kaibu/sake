//! ComboBoxEx32 の手続き (sakecomctl32 の ComboExProc)。
//!
//! Windows 実機 (guest/comboex.golden・comboex6.golden) で測った決まり: ウィンドウは WS_BORDER を外し、中に持ち主の描く
//! ドロップダウンリストのコンボボックスと、その子の Edit を作る。作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送る。高さはいつも
//! 項目の高さと枠の分で、項目を足すと CBEN_INSERTITEM、CB_RESETCONTENT は項目ごとに CBEN_DELETEITEM を親に知らせ、Edit の
//! 文字が変わると CBN_EDITCHANGE の WM_COMMAND を親に送る。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Dll, unsupported};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake_comctl32_core::comboex::{self, Item, Items, Look};
use sake_geom::Rect;
use sake_save::Save;
use sake::win::args::Hwnd;
use sake_user32::User;

use crate::cases::Comctl32Case;
use crate::{Comctl32, Next, creating};

mod items;
mod proc;

pub(crate) use proc::comboex_proc;

const API: &str = "ComboExProc";
/// SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE。
const SIZING: u32 = 0x0016;
/// WM_NOTIFY。
const WM_NOTIFY: u32 = 0x004E;

/// ウィンドウ一つの ComboBoxEx32。
#[derive(Debug, Save)]
pub struct Held {
    /// 項目と選び。
    items: Items,
    /// Common-Controls 6 の manifest のあるプロセスのものか。
    version6: bool,
    /// 中のコンボボックス。
    combo: u32,
    /// 中の Edit。
    edit: u32,
    /// CBEM_SETIMAGELIST の画像の並び (0 は無い)。
    images: u32,
    /// CBEM_SETEXTENDEDSTYLE の旗。
    extended: u32,
}

impl Held {
    /// 置き方を決めるもの。
    const fn look(&self) -> Look {
        Look { version6: self.version6, images: self.images != 0 }
    }
}

/// 手続きが呼んだ user32 の関数の後ですること。
#[derive(Debug, Save)]
pub enum Stage {
    /// 呼んだ関数の答えを返す。
    Defaulted,
    /// 親の WM_NOTIFYFORMAT が戻ったので高さを決める。
    Notified(u32),
    /// 高さを決めたので中を置いて 0 を返す。
    Settled(u32),
    /// 高さを直したので 0 を返す。
    Resized,
    /// 呼び出しが戻ったので、渡した番地 (あれば) を返して `answer`。
    Told(Option<u32>, u32),
    /// CBEN_DELETEITEM の一つが戻ったので次を知らせる。
    Deleting { hwnd: u32, block: u32, left: Vec<Item> },
}

/// user32 の関数 `name` を `args` で呼び、戻ったら `stage`。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests comboex::the_default_host_matches_windows)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    let args = args.into_iter().map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::ComboEx(stage)) }))
}

/// ウィンドウ `hwnd` の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その状態 @test(sake::guests comboex::the_default_host_matches_windows)
fn held(comctl32: &mut Comctl32, hwnd: u32) -> Result<&mut Held, End> {
    comctl32.comboexes.get_mut(&hwnd).ok_or(unsupported(API, Comctl32Case::ComboExWindow))
}

/// ウィンドウ `hwnd` の親と番号。
///
/// # 契約
/// - 拒む: 無いウィンドウか子でないウィンドウなら `End`
/// - 後: 親と番号 @test(sake::guests comboex::the_default_host_matches_windows)
fn family(ctx: &Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<(Hwnd, u32), End> {
    match ctx.under().user.window(hwnd).map(|window| window.family) {
        Some(sake_user32::Family::Child { parent, id }) => Ok((parent, id)),
        _ => Err(unsupported(API, Comctl32Case::ComboExWindow)),
    }
}

/// 中のコンボボックスと Edit を、今の幅に合わせて置く。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウなら `End`
/// - 後: コンボボックスは全体、Edit は [`comboex::edit_rect`] @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
fn layout(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<(), End> {
    let lost = unsupported(API, Comctl32Case::ComboExWindow);
    let width = sake_user32::screen::client_size(&ctx.under().user, Hwnd(hwnd)).ok_or(lost)?.0;
    let width = width.cast_signed();
    let held = held(ctx.dll_mut(), hwnd)?;
    let (combo, edit, look) = (held.combo, held.edit, held.look());
    let whole = Rect { left: 0, top: 0, right: width, bottom: comboex::height(look) };
    let user = &mut ctx.on::<User>();
    sake_user32::controls::seat(user, Hwnd(combo), whole)?;
    sake_user32::controls::seat(user, Hwnd(edit), comboex::edit_rect(width, look))
}

/// ウィンドウの高さが決まりの高さでなければ SetWindowPos を呼んで `stage`、合っていれば `None`。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウなら `End`
/// - 後: 高さだけを変える呼び出し @test(sake::guests comboex::the_default_host_matches_windows)
fn sized(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, stage: Stage) -> Result<Option<Reply>, End> {
    let look = held(ctx.dll_mut(), hwnd)?.look();
    let window = ctx.under().user.window(hwnd).ok_or(unsupported(API, Comctl32Case::ComboExWindow))?.window;
    let height = comboex::height(look);
    if sake_comctl32_core::rebar::tall(window) == height {
        return Ok(None);
    }
    let [width, height] = sake_comctl32_core::rebar::outer_size(window, height, 0);
    user32(ctx, "SetWindowPos", vec![hwnd, 0, 0, 0, width, height, SIZING], stage).map(Some)
}

/// [`user32`] で呼んだ関数が戻った。
///
/// # 契約
/// - 拒む: 中を置けないか、次の知らせを置けなければ `End`
/// - 後: [`Stage`] の通り @test(sake::guests comboex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼んだ user32 の関数の失敗
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Comctl32>, stage: Stage, result: u32) -> Result<Reply, End> {
    match stage {
        Stage::Defaulted => Ok(Reply::Return(result)),
        Stage::Notified(hwnd) => match sized(ctx, hwnd, Stage::Settled(hwnd))? {
            Some(reply) => Ok(reply),
            None => resumed(ctx, Stage::Settled(hwnd), 0),
        },
        Stage::Settled(hwnd) => {
            layout(ctx, hwnd)?;
            Ok(Reply::Return(0))
        }
        Stage::Resized => Ok(Reply::Return(0)),
        Stage::Told(block, answer) => {
            if let Some(block) = block {
                ctx.heap_return(block, "ComboBoxEx32 の知らせか文字")?;
            }
            Ok(Reply::Return(answer))
        }
        Stage::Deleting { hwnd, block, left } => {
            ctx.heap_return(block, "CBEN_DELETEITEM の NMCOMBOBOXEXW")?;
            items::deleting(ctx, hwnd, left)
        }
    }
}
