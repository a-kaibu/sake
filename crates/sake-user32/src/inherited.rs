//! システムのクラスを引き継いだゲストのクラスのウィンドウ (Delphi の CreateSubClass)。
//!
//! ゲストは GetClassInfoA で得た手続きを CallWindowProcA で呼ぶ。ウィンドウはゲストのクラスのもの ([`super::Role::Guest`]) のままで、元の手続きの
//! 持つ状態 (見出し・一覧・フォント) は、WM_CREATE から WM_NCDESTROY までここに覚える。測ったのは、隠れた親の中の隠れたウィンドウ
//! (guest/qlieconf.golden・sysclass.golden) だけ。

pub(crate) mod combo;
pub(crate) mod listview;
pub(crate) mod tab;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::Reply;
use sake::win::callback::Arg;
use super::{Family, Hwnd, Role};
use sake_user32_core::stray::{ComboLists as _, ListOwner};

/// 引き継いだウィンドウの、元の手続きの状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Inherited {
    /// SysTabControl32。
    Tab(tab::Tab),
    /// ComboBox。
    Combo(combo::Combo),
    /// SysListView32。
    List(listview::ListView),
    /// CreateWindowExW で作り、WM_CREATE の前の comctl32 のコントロール。
    Wide,
}

impl Inherited {
    /// CreateWindowExW で作ったコントロールか。
    ///
    /// # 契約
    /// - 後: W で作った一覧なら真 @test(sake::guests listwide::the_default_host_matches_windows)
    pub(crate) const fn made_wide(&self) -> bool {
        match self {
            Self::Wide => true,
            Self::List(list) => list.wide_window,
            Self::Tab(_) | Self::Combo(_) => false,
        }
    }
}

/// 親へ送るコントロールの知らせの中身 (送るときの状態で作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notice {
    /// 一覧の知らせ ([`listview::note_bytes`])。
    List {
        /// 一覧。
        list: Hwnd,
        /// 知らせ。
        note: listview::Note,
    },
    /// タブの NMHDR だけの知らせ。
    Tab {
        /// タブ。
        tab: Hwnd,
        /// 知らせの番号。
        code: u32,
    },
    /// TCN_KEYDOWN。
    TabKey {
        /// タブ。
        tab: Hwnd,
        /// 仮想キー。
        vk: u32,
        /// キーの詳しい情報 (lParam)。
        flags: u32,
    },
}

/// 知らせ `notice` の中身。
///
/// # 契約
/// - 拒む: 各々の中身を作る関数の拒むもの
/// - 後: 親へ送る中身 @test(sake::guests listview::the_default_host_matches_windows) @test(sake::guests tabclick::the_default_host_matches_windows)
pub(crate) fn notice_bytes(user: &User, notice: Notice) -> Result<Vec<u8>, End> {
    match notice {
        Notice::List { list, note } => listview::note_bytes(user, list, note),
        Notice::Tab { tab: hwnd, code } => tab::input::note_bytes(user, hwnd, None, code),
        Notice::TabKey { tab: hwnd, vk, flags } => tab::input::key_bytes(user, hwnd, vk, flags),
    }
}

/// 知らせ `notice` の中身を、中の番地を持つ形も含めて渡す。
///
/// # 契約
/// - 拒む: [`notice_bytes`] の拒むもの
/// - 後: 見出しの知らせは pitem が後ろの HDITEMW を指す @test(sake::guests dlglist::the_default_host_matches_windows)
pub(crate) fn notice_arg(user: &User, notice: Notice) -> Result<Arg, End> {
    let bytes = notice_bytes(user, notice)?;
    Ok(match notice {
        Notice::List { note: listview::Note::Heading { .. }, .. } => Arg::Linked { bytes, pointer: listview::HEADING_POINTER, target: listview::HEADING_ITEM },
        Notice::List { .. } | Notice::Tab { .. } | Notice::TabKey { .. } => Arg::Block(bytes),
    })
}

/// 元の手続きを呼んだウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Holder {
    /// ウィンドウ。
    hwnd: Hwnd,
    /// 親。
    parent: Hwnd,
    /// 様式。
    style: u32,
    /// 見えるか。
    visible: bool,
}

/// 元の手続き `api` を呼んだ、引き継いだクラスの隠れた子のウィンドウ `hwnd`。
///
/// # 契約
/// - 拒む: ゲストのクラスの子でないウィンドウなら `End`
/// - 後: そのウィンドウと親と様式と、見えるか @test(sake::guests qlieconf::the_default_host_matches_windows)
fn holder(user: &User, api: &'static str, hwnd: u32) -> Result<Holder, End> {
    let window = user.window(hwnd).filter(|_| *user.roles.of(Hwnd(hwnd)) == Role::Guest).ok_or(unsupported(api, User32Case::ControlProcOnOtherWindow))?;
    let Family::Child { parent, .. } = window.family else {
        return Err(unsupported(api, User32Case::ControlProcOnOtherWindow));
    };
    Ok(Holder { hwnd: Hwnd(hwnd), parent, style: window.style, visible: user.windows.shown(Hwnd(hwnd)) })
}

/// 元の手続きが読まない、アプリケーションの間の番号 (WM_APP から 0xBFFF) のメッセージか。Delphi の VCL は、親へ来た知らせを
/// 0xBC00 を足した番号 (CN_BASE) で子へ返し、子は処理しない番号を元の手続きへ渡す。
///
/// # 契約
/// - 後: 番号が 0x8000 から 0xBFFF なら真 @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_application_message)
#[must_use]
const fn application(message: u32) -> bool {
    message >= 0x8000 && message <= 0xBFFF
}

/// 引き継いだウィンドウの作成で測った様式か: WS_CHILD と、WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_TABSTOP のどれかと、クラスの様式 `own`。
///
/// # 契約
/// - 後: 他の様式のビットがなく、下の 16 ビットが `own` なら真 @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_derived_style)
#[must_use]
const fn measured_style(style: u32, own: u32) -> bool {
    const OPTIONAL: u32 = 0x0600_0000 | 0x0001_0000;
    style & !OPTIONAL == super::family::WS_CHILD | own
}

/// ゲストの文字列を終わりの 0 の前まで読む。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn text_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    const LIMIT: usize = 0x7FFF;
    if addr == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNull));
    }
    let at = ctx.at();
    abi::read_name(ctx.core().process, ctx.env(), Va::new(addr), LIMIT, unsupported(api, User32Case::ControlTextTooLong)).or_raise(at)
}

/// `hwnd` が、引き継いだコンボボックスの開く一覧 (ComboLBox) の番号か。
///
/// # 契約
/// - 後: 一覧の番号なら真 @test(sake::guests qlieconf::the_default_host_matches_windows)
#[must_use]
pub(super) fn is_list(user: &User, hwnd: Hwnd) -> bool {
    lists(&user.inherited, hwnd)
}

/// 引き継いだ部品 `inherited` のコンボボックスの開く一覧の番号か。
pub(super) fn lists(inherited: &sake_ordered::BTreeMap<Hwnd, Inherited>, hwnd: Hwnd) -> bool {
    inherited.combo_list(hwnd)
}

impl ListOwner for Inherited {
    fn list(&self) -> Option<Hwnd> {
        match self {
            Inherited::Combo(combo) => Some(combo.list),
            Inherited::Tab(_) | Inherited::List(_) | Inherited::Wide => None,
        }
    }
}

/// ウィンドウの番号 `hwnd` が、コンボボックスの開く一覧なら止める。一覧は Windows では本当のウィンドウだが、中身を測っていない。
///
/// # 契約
/// - 拒む: 引き継いだコンボボックスの一覧の番号なら `End`
/// - 後: 他の番号なら何もしない @test(sake::guests qlieconf::the_default_host_matches_windows)
pub(super) fn refuse_list(user: &User, hwnd: Hwnd) -> Result<(), End> {
    if is_list(user, hwnd) {
        return Err(unsupported("ComboLBox", User32Case::ComboListWindow));
    }
    Ok(())
}

/// 引き継いだコンボボックスの開く一覧のウィンドウがあるか。
///
/// # 契約
/// - 後: 引き継いだコンボボックスが一つでもあれば真 @test(sake::guests qlieconf::the_default_host_matches_windows)
#[must_use]
pub(super) fn has_list(user: &User) -> bool {
    user.inherited.values().any(|state| matches!(state, Inherited::Combo(_)))
}

#[cfg(kani)]
mod proofs;
