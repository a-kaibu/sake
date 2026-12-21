//! WS_VISIBLE で作るウィンドウを、前面にして見せるか、前面にせずに見せるか。
//!
//! Windows 実機 (808):
//! - guest/createvis.golden: 他のアプリ (sake では起こしたホストの外) が前面で活性のウィンドウが無いとき、
//!   作る列の後に前面にしない活性化 (WM_NCACTIVATE (0)) を送り、前面にならない。
//! - guest/fgchain.golden: UAC の確認を経て管理者に上げたプロセス (と、それが CreateProcessA で起こした子) が作ると、
//!   他のプロセスに前面でない活性のウィンドウがあっても、前面にする活性化 (WM_NCACTIVATE (1)) を送って前面になる。
//!   他のプロセスのウィンドウはメッセージを何も受けず、そのスレッドのフォーカスも変わらない。

#[cfg(kani)]
mod proofs;

/// 作る前の活性のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Active {
    /// 無い。
    None,
    /// 他のプロセスのウィンドウで、前面でない。
    OtherBehind,
    /// 作るプロセスのウィンドウか、前面の他のプロセスのウィンドウ。
    Other,
}

/// WS_VISIBLE で作るウィンドウの見せ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Shown {
    /// 前面にせずに活性にする (WM_NCACTIVATE (0))。
    Behind,
    /// 前面にして活性にする (WM_NCACTIVATE (1))。
    Foreground,
}

impl Shown {
    /// 活性化で送る WM_NCACTIVATE の wParam。
    ///
    /// # 契約
    /// - 後: 前面にせずには 0、前面にするには 1 @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Shown) -> u32{v: v <= 1})]
    pub(in crate::win::user32) const fn nc_active(self) -> u32 {
        match self {
            Shown::Behind => 0,
            Shown::Foreground => 1,
        }
    }
}

/// ホストのウィンドウがフォーカスを持つか `focused`、作る前の活性のウィンドウ `active`、作るプロセスが前面を取れるか
/// `foreground` から見せ方を決める。測っていない組は `None`。
///
/// # 契約
/// - 拒む: なし
/// - 後: フォーカスがあり、活性のウィンドウが無く、前面を取れないなら前面にせずに。フォーカスがあり、他のプロセスの前面でない
///   ウィンドウが活性で、前面を取れるなら前面にして。他は `None` @kani(user32_shown) @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
#[flux_rs::spec(fn(bool, Active, bool) -> Option<Shown>)]
pub(super) const fn shown(focused: bool, active: Active, foreground: bool) -> Option<Shown> {
    match (focused, active, foreground) {
        (true, Active::None, false) => Some(Shown::Behind),
        (true, Active::OtherBehind, true) => Some(Shown::Foreground),
        (true, Active::None | Active::Other, true) | (true, Active::OtherBehind | Active::Other, false) | (false, _, _) => None,
    }
}
