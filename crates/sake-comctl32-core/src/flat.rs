//! 平らなスクロールバーの答えと、元の手続きへの渡し方。

/// Win32 の TRUE。
const TRUE: u32 = 1;

/// WM_NCCALCSIZE。
pub const WM_NCCALCSIZE: u32 = 0x0083;

/// WM_NCDESTROY。
pub const WM_NCDESTROY: u32 = 0x0082;

/// WSB_PROP_VBKGCOLOR・WSB_PROP_HBKGCOLOR・WSB_PROP_VSTYLE・WSB_PROP_HSTYLE。
pub const MEASURED_PROPS: u32 = 0x0040 | 0x0080 | 0x0100 | 0x0200;

/// FlatSB_SetScrollProp の答え (`version6` は版 6 か)。
///
/// # 契約
/// - 拒む: 版 5.82 で、番号 `index` が測った四つの他なら `None`
/// - 後: 版 6 は 0 @test(sake::guests flatsb::the_default_host_matches_windows)。版 5.82 は手続きを差し替えたウィンドウ (`initialized`) なら TRUE、他は 0 @test(sake::guests flatform::the_default_host_matches_windows) @kani(comctl_flat_idle)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
pub const fn prop_answer(version6: bool, index: u32, initialized: bool) -> Option<u32> {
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

/// 番号 `message`、`wparam` のメッセージの渡し方。`adjusted` は、平らなスクロールバーの性質か範囲を一度でも置いたか。
///
/// # 契約
/// - 拒む: wParam が 1 でない WM_NCCALCSIZE は `None` @kani(comctl_flat_forwards)
/// - 後: 性質か範囲を置いた後の WM_NCCALCSIZE だけ二度渡し、WM_NCDESTROY で終わる @kani(comctl_flat_forwards) @test(sake::guests flatform::the_default_host_matches_windows)
///
/// 篩型で絞らない: メッセージはどの値でも (分けるだけ)
#[must_use]
pub const fn forward(message: u32, wparam: u32, adjusted: bool) -> Option<Forward> {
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
