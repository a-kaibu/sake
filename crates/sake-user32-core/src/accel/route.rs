//! アクセラレータで見つけた番号を、メニューの行き先にして送る段。
//!
//! Windows 実機 (guest/translateaccel.golden・accelkeys.golden・accelinit.golden) で測った:
//! - 合えば、渡したウィンドウ (MSG のウィンドウではない) のメニューから番号を探し ([`Menus::find_command`] と同じ順)、無ければシステムメニュー
//!   から探す。番号 0 は探さない。どちらにも無ければ WM_COMMAND (MAKEWPARAM(番号, 1), 0) だけを、無効なウィンドウにもマウスを捕まえた
//!   ときにも送る。
//! - 見つかれば WM_INITMENU (メニュー) を送り、最上段の位置の項目がポップアップなら WM_INITMENUPOPUP (サブメニュー, 位置)、選べる
//!   とき ([`available`]) だけ WM_COMMAND (システムメニューなら WM_SYSCOMMAND (番号, 0x10000))、ポップアップを開いていれば
//!   WM_UNINITMENUPOPUP (サブメニュー, 0) を送る。どの段も、前の知らせの手続きが変えた後の状態を見る ([`stage`])。
//!   どれも 1 を返し、最後のエラーは変えない。

use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::menu::item::{MFS_DISABLED, MFS_GRAYED};
use crate::menu::system::SYSTEM_ITEMS;
use crate::menu::{CommandId, Menus, NotMenu};
use crate::styles::{WS_DISABLED, WS_SYSMENU};

/// WM_COMMAND。
pub const WM_COMMAND: u32 = 0x0111;
/// WM_SYSCOMMAND。
const WM_SYSCOMMAND: u32 = 0x0112;
/// WM_INITMENU。
pub const WM_INITMENU: u32 = 0x0116;
/// WM_INITMENUPOPUP。
pub const WM_INITMENUPOPUP: u32 = 0x0117;
/// WM_UNINITMENUPOPUP。
pub const WM_UNINITMENUPOPUP: u32 = 0x0125;
/// アクセラレータから来た WM_COMMAND の wParam と WM_SYSCOMMAND の lParam の上位の語。
pub const FROM_ACCELERATOR: u32 = 1 << 16;

/// 見つかった番号の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Route {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 番号。
    pub cmd: u16,
    /// 番号を見つけたメニュー (ウィンドウのメニューの行か、システムメニューを項目に持つメニュー)。知らせの手続きがウィンドウのメニューを
    /// 替えても、見つけたメニューのまま続ける (guest/accelinit.golden の replace・strip)。
    pub menu: u32,
    /// システムメニューか。
    pub system: bool,
    /// 項目か、項目を中 (入れ子も) に持つポップアップの、最上段の位置。知らせの手続きが項目を足しても消しても、同じ位置を見る
    /// (guest/accelinit.golden の insert・delete)。
    pub position: u32,
}

/// WM_INITMENU を送った後の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 位置の項目がポップアップなら WM_INITMENUPOPUP を送る。
    Open,
    /// 項目を選べれば番号を送る。値は開いたサブメニュー。
    Choose(Option<u32>),
    /// 開いたサブメニューの WM_UNINITMENUPOPUP を送る。
    Close(u32),
}

/// 段が順にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// ウィンドウの手続きへ送る。
    Send {
        /// メッセージ。
        message: u32,
        /// wParam。
        wparam: u32,
        /// lParam。
        lparam: u32,
    },
    /// 送った後の状態で次の段へ進む。
    Then(Stage),
}

/// 行き先を決められない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// 見つけたメニューが壊されている。
    Destroyed,
    /// 項目の位置が 32 ビットを超える。
    TooMany,
    /// 中に番号を持つポップアップが最上段に無い。
    Orphan,
}

impl From<NotMenu> for Lost {
    fn from(NotMenu: NotMenu) -> Self {
        Lost::Destroyed
    }
}

/// ウィンドウが知らせの手続きの前後で持つ、番号を送れるかを決めるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// ウィンドウの様式。
    pub style: u32,
    /// マウスを捕まえたウィンドウがあるか。
    pub captured: bool,
}

/// システムメニューから番号を探すか: GetSystemMenu で取り出していないシステムメニューは、初めの項目しか持たない。
#[must_use]
pub fn searches_system_menu(made: bool, style: u32, cmd: u16) -> bool {
    made || (style & WS_SYSMENU != 0 && SYSTEM_ITEMS.contains(&u32::from(cmd)))
}

/// メニュー `menu` の番号 `cmd` の最初の項目か、それを中 (入れ子も) に持つポップアップの、最上段の位置。
///
/// # 契約
/// - 拒む: 壊したメニュー、多すぎる項目、最上段に持ち主の無い項目は `Err`
/// - 後: 番号が無ければ `None` @test(the_place_is_the_top_level_row_that_holds_the_command)
pub fn place(menus: &Menus, menu: u32, cmd: u16) -> Result<Option<u32>, Lost> {
    let Some(found) = menus.find_command(menu, CommandId(u32::from(cmd)))? else {
        return Ok(None);
    };
    let top = menus.get(menu).ok_or(Lost::Destroyed)?;
    let position = if found.0 == menu {
        found.1
    } else {
        let holds = |sub: u32| matches!(menus.find_command(sub, CommandId(u32::from(cmd))), Ok(Some(inner)) if inner == found);
        top.items.iter().position(|item| item.sub.is_some_and(holds)).ok_or(Lost::Orphan)?
    };
    u32::try_from(position).map(Some).map_err(|_| Lost::TooMany)
}

/// 項目 (`menu` の `index` 番) が灰色か無効か。
fn closed(menus: &Menus, menu: u32, index: usize) -> bool {
    menus.get(menu).and_then(|menu| menu.items.get(index)).is_some_and(|item| item.state.has(MFS_GRAYED | MFS_DISABLED))
}

/// 番号を送れるか: 項目も、最上段の位置の項目も、灰色でも無効でもなく、ウィンドウが無効でなく、マウスを捕まえたウィンドウが無い。
///
/// # 契約
/// - 後: 間のポップアップの灰色は見ない。知らせの手続きが項目を消していれば、最上段の位置の項目だけを見る (その位置も無ければ送れる) @test(sake::guests accelkeys::the_default_host_matches_windows) @test(sake::guests accelinit::the_default_host_matches_windows)
#[must_use]
pub fn available(menus: &Menus, route: Route, target: Target) -> bool {
    let item = match menus.find_command(route.menu, CommandId(u32::from(route.cmd))) {
        Ok(found) => found,
        Err(NotMenu) => None,
    };
    let top = match usize::try_from(route.position) {
        Ok(position) => closed(menus, route.menu, position),
        Err(_) => false,
    };
    let shut = top || item.is_some_and(|(owner, index)| closed(menus, owner, index));
    !shut && !target.captured && target.style & WS_DISABLED == 0
}

/// WM_INITMENU を送った後の段 `at` を、そのときのメニューとウィンドウの状態でする事にする。
///
/// # 契約
/// - 拒む: 知らせの手続きが見つけたメニューを壊していれば `Err` (測っていない)
/// - 後: `Open` は最上段の位置の項目がポップアップなら WM_INITMENUPOPUP (サブメニュー, 位置)、`Choose` は [`available`] なら WM_COMMAND か WM_SYSCOMMAND と、このとき番号の項目がまだメニューにあれば `Close`、`Close` は WM_UNINITMENUPOPUP (サブメニュー, 0) @test(sake::guests accelinit::the_default_host_matches_windows) @test(the_stages_open_choose_and_close_the_popup)
pub fn stage(menus: &Menus, route: Route, at: Stage, target: Target) -> Result<Vec<Act>, Lost> {
    let menu = menus.get(route.menu).ok_or(Lost::Destroyed)?;
    let send = |message: u32, wparam: u32, lparam: u32| Act::Send { message, wparam, lparam };
    let mut acts = Vec::new();
    match at {
        Stage::Open => {
            let sub = match usize::try_from(route.position) {
                Ok(position) => menu.items.get(position).and_then(|item| item.sub),
                Err(_) => None,
            };
            acts.extend(sub.map(|sub| send(WM_INITMENUPOPUP, sub, route.position)));
            acts.push(Act::Then(Stage::Choose(sub)));
        }
        Stage::Choose(sub) => {
            let cmd = u32::from(route.cmd);
            if available(menus, route, target) {
                acts.push(if route.system { send(WM_SYSCOMMAND, cmd, FROM_ACCELERATOR) } else { send(WM_COMMAND, FROM_ACCELERATOR | cmd, 0) });
            }
            let kept = matches!(menus.find_command(route.menu, CommandId(cmd)), Ok(Some(_)));
            if let (true, Some(sub)) = (kept, sub) {
                acts.push(Act::Then(Stage::Close(sub)));
            }
        }
        Stage::Close(sub) => acts.push(send(WM_UNINITMENUPOPUP, sub, 0)),
    }
    Ok(acts)
}
