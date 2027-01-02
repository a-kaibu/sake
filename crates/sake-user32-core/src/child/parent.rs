//! 子のウィンドウと親: 作成と破棄の知らせを受ける親と、作るときに位置の基になる親の左上。

#[cfg(test)]
mod tests;

use sake_winapi::args::Hwnd;

use crate::ancestry::listed;
use crate::window::{Family, Life};

/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// WS_EX_NOPARENTNOTIFY。
const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;

/// 家族の位置が `family`、拡張の様式が `ex_style` のウィンドウの作成と破棄の WM_PARENTNOTIFY を受ける親。
///
/// # 契約
/// - 拒む: 子でないか、WS_EX_NOPARENTNOTIFY なら `None`
/// - 後: 子の親 @kani(user_child_tells)
#[must_use]
pub const fn told(family: Family, ex_style: u32) -> Option<Hwnd> {
    match family {
        Family::Child { parent, .. } => {
            if ex_style & WS_EX_NOPARENTNOTIFY == 0 {
                Some(parent)
            } else {
                None
            }
        }
        Family::Owned { .. } | Family::Top => None,
    }
}

/// 子を作ろうとする親。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parent {
    /// 家族の中の位置。
    pub family: Family,
    /// 寿命の段階。
    pub life: Life,
    /// 拡張の様式。
    pub ex_style: u32,
}

/// 子の位置の基になる点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    /// 親のクライアントの左上。
    Client,
    /// 画面の左上。
    Screen,
}

/// 親 `parent` の下に子を作るときの位置の基。
///
/// # 契約
/// - 拒む: 作成の途中の子で WM_NCCREATE の前か枠のあるもの (Windows で測っていない) なら `None`
/// - 後: 作り終えたウィンドウ (子でも、壊しかけでもよい。guest/destroynest.golden の `t/td/create t`) と、作成の途中の枠の無い子 (guest/webhost.golden) はクライアントの左上。作成の途中の重なるウィンドウは、WM_NCCREATE の間は画面の左上で、戻った後はクライアントの左上 (guest/childwinw.golden) @test(corners_follow_the_measured_table) @test(sake::guests childwinw::the_default_host_matches_windows) @test(sake::guests nestchild::the_default_host_matches_windows)
#[must_use]
pub const fn corner(parent: Parent) -> Option<Corner> {
    let Parent { family, life, ex_style } = parent;
    let top = listed(family);
    match life {
        Life::Alive | Life::Destroying | Life::Freeing => Some(Corner::Client),
        Life::Unborn if top => Some(Corner::Screen),
        Life::Creating if top => Some(Corner::Client),
        Life::Unborn | Life::Creating => {
            if !top && ex_style & WS_EX_CLIENTEDGE == 0 { Some(Corner::Client) } else { None }
        }
    }
}
