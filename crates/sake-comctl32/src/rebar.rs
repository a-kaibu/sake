//! ReBarWindow32 のウィンドウの手続き (sakecomctl32 の RebarProc)。
//!
//! Windows 実機 (guest/rebar.golden・rebar6.golden) で測った決まり: 作成は親に WM_NOTIFYFORMAT (NF_QUERY) を送る。版 6 は
//! WS_BORDER を外し、版 5.82 は WS_BORDER の枠を 2 画素にする。帯を足すときと幅が変わるときは、帯ごとの RBN_CHILDSIZE を親に送って
//! 子を置き、高さが変われば自分の高さを変えて RBN_HEIGHTCHANGE を送り、もう一度子を置く。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Dll, unsupported};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake_comctl32_core::rebar::{self, Rebar, Step};
use sake_geom::Rect;
use sake_save::Save;

use crate::cases::Comctl32Case;
use crate::{Comctl32, Next, creating};

mod bands;
mod draw;
mod proc;
mod walk;

pub(crate) use proc::rebar_proc;
pub(crate) use walk::{Walk, resumed};

const API: &str = "RebarProc";

/// 手続きが呼んだ user32 の関数の後ですること。
#[derive(Debug, Save)]
pub enum Stage {
    /// DefWindowProcW の答えを返す。
    Defaulted,
    /// 親の WM_NOTIFYFORMAT が戻った。
    Notified,
    /// 親への知らせが戻った。`header` は知らせの構造体で、`band` は子を置く帯の番号。
    Sent {
        walk: Walk,
        header: u32,
        band: Option<u32>,
    },
    /// SetWindowPos が戻ったので次の一歩へ。
    Stepped(Walk),
}

/// user32 の関数 `name` を `args` で呼び、戻ったら `stage`。
///
/// # 契約
/// - 拒む: 入口の無い関数なら `End`
/// - 後: 呼び出し @test(sake::guests rebar::the_default_host_matches_windows)
fn user32(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<u32>, stage: Stage) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    let args = args.into_iter().map(Arg::Value).collect();
    Ok(Reply::Call(Callback { target, args, then: leaf::then::<Comctl32>(&Next::Rebar(stage)) }))
}

/// ウィンドウ `hwnd` の帯の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その状態 @test(sake::guests rebar::the_default_host_matches_windows)
fn held(comctl32: &mut Comctl32, hwnd: u32) -> Result<&mut Rebar, End> {
    comctl32.rebars.get_mut(&hwnd).ok_or(unsupported(API, Comctl32Case::RebarWindow))
}

/// 帯 `hwnd` の様式、ウィンドウの長方形、親と番号。
#[derive(Clone, Copy)]
struct Seen {
    style: u32,
    window: Rect<i32>,
    parent: u32,
    id: u32,
}

/// 帯 `hwnd` のウィンドウ。
///
/// # 契約
/// - 拒む: 無いウィンドウか子でないウィンドウなら `End`
/// - 後: 様式と長方形と親と番号 @test(sake::guests rebar::the_default_host_matches_windows)
fn seen(ctx: &Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Seen, End> {
    let window = ctx.under().user.window(hwnd).ok_or(unsupported(API, Comctl32Case::RebarWindow))?;
    let sake_user32::Family::Child { parent, id } = window.family else {
        return Err(unsupported(API, Comctl32Case::RebarWindow));
    };
    Ok(Seen { style: window.style, window: window.window, parent: parent.0, id })
}

/// `words` を書く。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 語を順に書く @test(sake::guests rebar::the_default_host_matches_windows)
fn write<const N: usize>(ctx: &mut Ctx<'_, '_, Comctl32>, at: u32, words: [u32; N]) -> Result<(), End> {
    let bytes = words.map(u32::to_le_bytes).concat();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &bytes).or_unsupported(API, Comctl32Case::RebarMessage)
}
