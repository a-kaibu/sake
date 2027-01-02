//! 平らなスクロールバーの答えと、元の手続きへの渡し方。

pub mod calls;
pub mod proc;

use sake_save::Save;

/// Win32 の TRUE。
const TRUE: u32 = 1;

/// WM_NCCALCSIZE。
pub const WM_NCCALCSIZE: u32 = 0x0083;

/// WM_NCDESTROY。
pub const WM_NCDESTROY: u32 = 0x0082;

/// WSB_PROP_VBKGCOLOR・WSB_PROP_HBKGCOLOR・WSB_PROP_VSTYLE・WSB_PROP_HSTYLE。
pub const MEASURED_PROPS: u32 = 0x0040 | 0x0080 | 0x0100 | 0x0200;

/// 版 5.82 の差し替えたウィンドウの、FlatSB_SetScrollProp で置ける性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Props {
    /// WSB_PROP_VBKGCOLOR。
    pub vertical_background: u32,
    /// WSB_PROP_HBKGCOLOR。
    pub horizontal_background: u32,
    /// WSB_PROP_VSTYLE。
    pub vertical_style: u32,
    /// WSB_PROP_HSTYLE。
    pub horizontal_style: u32,
}

impl Props {
    /// InitializeFlatSB の直後の性質: 背景は白、様式は FSB_FLAT_MODE。
    pub const INITIAL: Props = Props { vertical_background: 0x00FF_FFFF, horizontal_background: 0x00FF_FFFF, vertical_style: 2, horizontal_style: 2 };

    /// `setting` の性質を置いたもの。置けない番号は変えない。
    ///
    /// # 契約
    /// - 後: 置ける四つの番号は、その性質だけが `value` @test(sake::guests flatinfo::the_default_host_matches_windows)
    #[must_use]
    pub const fn with(self, Setting { index, value }: Setting) -> Props {
        match index {
            0x40 => Props { vertical_background: value, ..self },
            0x80 => Props { horizontal_background: value, ..self },
            0x100 => Props { vertical_style: value, ..self },
            0x200 => Props { horizontal_style: value, ..self },
            _ => self,
        }
    }
}

/// FlatSB_SetScrollProp の置く性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// 性質の番号。
    pub index: u32,
    /// 値。
    pub value: u32,
}

/// FlatSB_GetScrollProp が尋ねる性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropAsk {
    /// 性質の番号。
    pub index: u32,
    /// 差し替えたウィンドウなら置いた性質。
    pub set: Option<Props>,
}

/// FlatSB_GetScrollProp の書く値と答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropRead {
    /// 書く値。
    pub value: u32,
    /// 答え。
    pub answer: u32,
}

/// 版 5.82 の FlatSB_GetScrollProp の書く値と答え (Windows 実機 guest/flatinfo.golden)。
///
/// # 契約
/// - 拒む: 測っていない番号は `None` @test(sake::guests flatinfo::the_default_host_matches_windows)
/// - 後: 差し替えていないウィンドウは 0 を書いて 0、差し替えたウィンドウは矢印とつまみの大きさは 17、置いた背景と様式、WSB_PROP_PALETTE は 0、0x1000 は 8 を書いて TRUE、0x2000 は 0 を書いて 0 @test(sake::guests flatinfo::the_default_host_matches_windows)
#[must_use]
pub fn prop_read(PropAsk { index, set }: PropAsk) -> Option<PropRead> {
    const SIZED: u32 = 0x3F;
    let found = |value| Some(PropRead { value, answer: TRUE });
    let nothing = Some(PropRead { value: 0, answer: 0 });
    if index.count_ones() != 1 || index > 0x2000 {
        return None;
    }
    let Some(props) = set else { return nothing };
    match index {
        0x40 => found(props.vertical_background),
        0x80 => found(props.horizontal_background),
        0x100 => found(props.vertical_style),
        0x200 => found(props.horizontal_style),
        0x800 => found(0),
        0x1000 => found(8),
        0x2000 => nothing,
        _ if index & SIZED != 0 => found(17),
        _ => None,
    }
}

/// 版 5.82 の手続きを差し替えたウィンドウの今の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Installed {
    /// UninitializeFlatSB で解いていないか。
    pub active: bool,
    /// 平らなスクロールバーの性質か範囲を置いたか。
    pub adjusted: bool,
}

/// 版 5.82 の InitializeFlatSB のすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Init {
    /// 解いていない手続きがあるので何もしない。
    Nothing,
    /// 手続きを差し替える。
    Replace,
    /// アプリの手続きの下に残った手続きをまた使う。
    Reactivate,
}

/// 版 5.82 の InitializeFlatSB のすること。`installed` はウィンドウの今の差し替え。
///
/// # 契約
/// - 後: 差し替えが無ければ [`Init::Replace`]、解いた差し替えが残っていれば [`Init::Reactivate`]、他は [`Init::Nothing`] @kani(comctl_flat_installs) @test(sake::guests flatuninit::the_default_host_matches_windows)
#[must_use]
pub const fn initialize(installed: Option<Installed>) -> Init {
    match installed {
        None => Init::Replace,
        Some(Installed { active: false, .. }) => Init::Reactivate,
        Some(_) => Init::Nothing,
    }
}

/// 版 5.82 の UninitializeFlatSB のすること。返す HRESULT はどちらも S_FALSE。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uninit {
    /// 使っていないので何もしない。
    Idle,
    /// 差し替えを解く。
    Release,
}

/// 版 5.82 の UninitializeFlatSB のすること。
///
/// # 契約
/// - 拒む: 性質か範囲を置いた後の解いていないウィンドウは `None` (実機は内部の様式を足して計算し直し、その形が定まらない) @kani(comctl_flat_uninstalls)
/// - 後: 解いていない差し替えは [`Uninit::Release`]、他は [`Uninit::Idle`] @kani(comctl_flat_uninstalls) @test(sake::guests flatuninit::the_default_host_matches_windows)
#[must_use]
pub const fn uninitialize(installed: Option<Installed>) -> Option<Uninit> {
    match installed {
        Some(Installed { active: true, adjusted: true }) => None,
        Some(Installed { active: true, adjusted: false }) => Some(Uninit::Release),
        None | Some(Installed { active: false, .. }) => Some(Uninit::Idle),
    }
}

/// FlatSB_SetScrollProp に答えるウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// 版 6 か。
    pub version6: bool,
    /// 手続きを差し替えたか。
    pub initialized: bool,
}

/// FlatSB_SetScrollProp の答え。
///
/// # 契約
/// - 拒む: 版 5.82 で、番号 `index` が測った四つの他なら `None`
/// - 後: 版 6 は 0 @test(sake::guests flatsb::the_default_host_matches_windows)。版 5.82 は手続きを差し替えたウィンドウ (`initialized`) なら TRUE、他は 0 @test(sake::guests flatform::the_default_host_matches_windows) @kani(comctl_flat_idle)
#[must_use]
pub const fn prop_answer(Window { version6, initialized }: Window, index: u32) -> Option<u32> {
    if version6 {
        return Some(0);
    }
    if index.count_ones() != 1 || index & MEASURED_PROPS == 0 {
        return None;
    }
    Some(if initialized { TRUE } else { 0 })
}

/// 平らなスクロールバーの手続きに来たメッセージの、元の手続きへの渡し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forward {
    /// そのまま渡して答えを返す。
    Plain,
    /// WM_NCCALCSIZE を渡した後、同じ長方形を wParam 0 でもう一度渡す。
    Twice,
    /// 渡して、差し替えの記録を捨てる。
    Last,
}

/// 来たメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    /// 番号。
    pub message: u32,
    /// wParam。
    pub wparam: u32,
}

/// 来たメッセージの渡し方。`adjusted` は、平らなスクロールバーの性質か範囲を一度でも置いたか。
///
/// # 契約
/// - 拒む: wParam が 1 でない WM_NCCALCSIZE は `None` @kani(comctl_flat_forwards)
/// - 後: 性質か範囲を置いた後の WM_NCCALCSIZE だけ二度渡し、WM_NCDESTROY で終わる @kani(comctl_flat_forwards) @test(sake::guests flatform::the_default_host_matches_windows)
#[must_use]
pub const fn forward(Sent { message, wparam }: Sent, adjusted: bool) -> Option<Forward> {
    match message {
        WM_NCCALCSIZE if wparam != 1 => None,
        WM_NCCALCSIZE if adjusted => Some(Forward::Twice),
        WM_NCDESTROY => Some(Forward::Last),
        _ => Some(Forward::Plain),
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
