//! ShowWindow がウィンドウの形・見え方と指定から、どの道を通るかの判断。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::cases::User32Case;
use crate::setforeground::Visibility;

/// SW_HIDE。
pub const SW_HIDE: u32 = 0;
/// SW_SHOWNORMAL。
pub const SW_SHOWNORMAL: u32 = 1;
/// SW_SHOWMINIMIZED。
pub const SW_SHOWMINIMIZED: u32 = 2;
/// SW_MAXIMIZE。
pub const SW_MAXIMIZE: u32 = 3;
/// SW_SHOWNOACTIVATE。
pub const SW_SHOWNOACTIVATE: u32 = 4;
/// SW_SHOW。
pub const SW_SHOW: u32 = 5;
/// SW_MINIMIZE。
pub const SW_MINIMIZE: u32 = 6;
/// SW_SHOWMINNOACTIVE。
pub const SW_SHOWMINNOACTIVE: u32 = 7;
/// SW_SHOWNA。
pub const SW_SHOWNA: u32 = 8;
/// SW_RESTORE。
pub const SW_RESTORE: u32 = 9;
/// SW_SHOWDEFAULT。
pub const SW_SHOWDEFAULT: u32 = 10;
/// SW_FORCEMINIMIZE。
pub const SW_FORCEMINIMIZE: u32 = 11;
/// ShowWindow が前から見えていたウィンドウに返す値。
pub const WAS_VISIBLE: u32 = 0x18;

/// ゲストのクラスかダイアログの子のウィンドウへの ShowWindow。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildShow {
    /// もう見えている: 何も送らない。
    Already,
    /// 隠す。
    Hide,
    /// 見せる。
    Show,
}

/// 子のウィンドウの見え方と指定から、すること。
///
/// # Errors
///
/// 測っていない指定は [`User32Case::OtherShowForChild`]。
pub const fn child_show(visible: Visibility, command: u32) -> Result<ChildShow, User32Case> {
    match (visible, command) {
        (Visibility::Visible, SW_HIDE) => Ok(ChildShow::Hide),
        (visible, SW_SHOW | SW_SHOWNORMAL | SW_SHOWNOACTIVATE | SW_SHOWNA | SW_RESTORE | SW_SHOWDEFAULT) => match visible {
            Visibility::Visible => Ok(ChildShow::Already),
            Visibility::Hidden => Ok(ChildShow::Show),
        },
        (_, _) => Err(User32Case::OtherShowForChild),
    }
}

/// 枠の無い最上位のウィンドウへの ShowWindow がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlainShow {
    /// もう見えている: 何も送らない。
    Already,
    /// 見せて活性にする。
    Activate,
}

/// 枠の無いウィンドウの見え方と指定から、すること。
///
/// # Errors
///
/// 見えるウィンドウへの SW_SHOWNORMAL と、他の指定。
pub const fn plain_show(visible: Visibility, command: u32) -> Result<PlainShow, User32Case> {
    match (visible, command) {
        (Visibility::Visible, SW_SHOW) => Ok(PlainShow::Already),
        (Visibility::Hidden, SW_SHOW | SW_SHOWNORMAL) => Ok(PlainShow::Activate),
        (Visibility::Visible, SW_SHOWNORMAL) => Err(User32Case::ShowNormalVisible),
        (_, _) => Err(User32Case::OtherShowCommand),
    }
}

/// 隠れた枠つきのウィンドウを見せるときの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramedShow {
    /// メニューの行があり、WM_SIZE と WM_MOVE をまだ送っていない (guest/showframed.golden の列)。
    MenuBar,
    /// メニューの行が無く、WM_SIZE と WM_MOVE を作ったときに送った大きさ 0 のポップアップ (guest/showpopcap.golden の列)。
    EmptyPopup,
    /// メニューの行があり、WM_SIZE と WM_MOVE を送った後 (測っていない)。
    AfterSizeMove,
    /// メニューの行が無く、WM_SIZE と WM_MOVE をまだ送っていない (guest/showplain.golden の列: MenuBar から WM_UAHINITMENU を除いたもの)。
    WithoutMenuBar,
    /// メニューの行が無く、WM_SIZE と WM_MOVE を作ったときに送った大きさのあるポップアップ (guest/showpoparea.golden の列)。
    PopupWithArea,
}

/// 枠つきのウィンドウを見せる呼び出しがすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramedCall {
    /// SW_SHOWDEFAULT と、大きさ 0 のポップアップへの SW_SHOW で、前面のアプリの後ろに見せる。
    Behind,
    /// SW_SHOW で、前面に見せる。
    Front,
    /// もう見えている: 何も送らない。
    Already,
}

/// 枠つきのウィンドウの見え方 `visible`・形 `shape` と、表示の指定 `command` から、すること。
///
/// # Errors
///
/// 測っていない組。
///
/// # 契約
/// - 拒む: 測っていない組は [`User32Case`] — 見えるウィンドウへの SW_SHOW の他の指定 (大きさ 0 のポップアップへの SW_RESTORE と、大きさのあるメニューの行の無いウィンドウへの SW_SHOWNORMAL と、WM_SIZE と WM_MOVE をまだ送っていないメニューの行の無いウィンドウへの SW_SHOWDEFAULT は可)、隠れたウィンドウへの SW_RESTORE、WM_SIZE と WM_MOVE を送った後のメニューの行のあるウィンドウ、SW_SHOWDEFAULT で見せる大きさのあるポップアップ、SW_SHOW で見せるそれ以外の形、他の指定
/// - 後: 見えるウィンドウへの SW_SHOW と見える大きさ 0 のポップアップへの SW_RESTORE と、見える大きさのあるメニューの行の無いウィンドウへの SW_RESTORE と SW_SHOWDEFAULT (guest/showcmds.golden) と、WM_SIZE と WM_MOVE を送ったメニューの行の無い見えるウィンドウへの SW_SHOWNORMAL と、まだ送っていないメニューの行の無い見えるウィンドウ (SetWindowPos で見せたもの) への SW_SHOWDEFAULT は `Already` (guest/showrestore.golden・showagain.golden・shownormal.golden・unitywin.golden)、見えるメニューの行の無い大きさのあるウィンドウへの SW_SHOWNOACTIVATE は `Already` (guest/showna.golden)、隠れた大きさのあるポップアップと、WM_SIZE と WM_MOVE をまだ送っていないメニューの行の無いウィンドウへの SW_SHOW と、後のウィンドウへの SW_SHOWNORMAL (guest/shownormal.golden) と、まだ送っていないメニューの行のあるウィンドウへの SW_SHOWNORMAL (guest/showmenunormal.golden) は `Front`、隠れた大きさ 0 のポップアップへの SW_SHOW (guest/createvis.golden) と他の測った形への SW_SHOWDEFAULT は `Behind` @test(sake::guests showrestore::the_default_host_matches_windows) @test(sake::guests showagain::the_default_host_matches_windows) @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests showpoparea::the_default_host_matches_windows) @test(sake::guests showmoved::the_default_host_matches_windows) @test(sake::guests shownormal::the_default_host_matches_windows) @test(sake::guests showna::the_default_host_matches_windows) @test(sake::guests showmenunormal::the_default_host_matches_windows) @kani(user_framed_call)
pub const fn framed_call(visible: Visibility, shape: FramedShow, command: u32) -> Result<FramedCall, User32Case> {
    match (visible, shape, command) {
        (Visibility::Visible, _, SW_SHOW) | (Visibility::Visible, FramedShow::EmptyPopup, SW_RESTORE) | (Visibility::Visible, FramedShow::PopupWithArea, SW_SHOWNORMAL | SW_RESTORE | SW_SHOWDEFAULT) | (Visibility::Visible, FramedShow::WithoutMenuBar, SW_SHOWDEFAULT) | (Visibility::Visible, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar, SW_SHOWNOACTIVATE) => Ok(FramedCall::Already),
        (Visibility::Visible, _, SW_RESTORE) => Err(User32Case::RestoreOtherFramed),
        (Visibility::Hidden, _, SW_RESTORE) => Err(User32Case::RestoreHiddenFramed),
        (Visibility::Visible, _, SW_SHOWDEFAULT) => Err(User32Case::ShowVisibleFramed),
        (Visibility::Hidden, FramedShow::PopupWithArea | FramedShow::WithoutMenuBar, SW_SHOW) | (Visibility::Hidden, FramedShow::WithoutMenuBar | FramedShow::MenuBar, SW_SHOWNORMAL) => Ok(FramedCall::Front),
        (Visibility::Hidden, FramedShow::PopupWithArea, SW_SHOWDEFAULT) => Err(User32Case::ShowFramedPopupWithArea),
        (Visibility::Hidden, FramedShow::AfterSizeMove, SW_SHOWDEFAULT) => Err(User32Case::ShowFramedAfterSizeMove),
        (Visibility::Hidden, FramedShow::EmptyPopup, SW_SHOW | SW_SHOWDEFAULT) | (Visibility::Hidden, FramedShow::MenuBar | FramedShow::WithoutMenuBar, SW_SHOWDEFAULT) => Ok(FramedCall::Behind),
        (_, _, _) => Err(User32Case::OtherShowForFramed),
    }
}

/// 見せるウィンドウの形を決めるもの。
#[derive(Clone, Copy, Debug)]
pub struct Framed {
    /// メニューの行がある。
    pub menu: bool,
    /// WM_SIZE と WM_MOVE をまだ送っていない。
    pub size_pending: bool,
    /// 大きさが 0。
    pub empty: bool,
}

/// メニューの行の有無・WM_SIZE と WM_MOVE をまだ送っていないか・大きさが 0 かから、見せるときの形。
///
/// # 契約
/// - 後: メニューの行があれば送っていないかで MenuBar か AfterSizeMove、無ければ送っていなければ WithoutMenuBar、送っていれば大きさ 0 なら EmptyPopup で他は PopupWithArea @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows) @kani(user_framed_show)
#[must_use]
pub const fn framed_show(Framed { menu, size_pending, empty }: Framed) -> FramedShow {
    match (menu, size_pending, empty) {
        (true, true, _) => FramedShow::MenuBar,
        (true, false, _) => FramedShow::AfterSizeMove,
        (false, true, _) => FramedShow::WithoutMenuBar,
        (false, false, true) => FramedShow::EmptyPopup,
        (false, false, false) => FramedShow::PopupWithArea,
    }
}
