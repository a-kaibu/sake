//! 最上位のウィンドウへの SetParent(NULL) の形。Windows 実機 (guest/unparent.golden): 見えるなら隠して動かし、活性で
//! なければ活性にして、見せていたら見せ直す。

/// WINDOWPOS の旗の、変える前と後の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags {
    /// WM_WINDOWPOSCHANGING の旗。
    pub changing: u32,
    /// WM_WINDOWPOSCHANGED の旗。
    pub changed: u32,
}

/// 呼ぶ前のウィンドウの状態。
#[derive(Clone, Copy, Debug)]
pub struct Before {
    /// 見えている。
    pub visible: bool,
    /// 活性である。
    pub active: bool,
}

/// 呼び出しがすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 隠す。見えていたウィンドウだけ。
    pub hide: Option<Flags>,
    /// 別のウィンドウから活性を取る。
    pub activate: bool,
    /// 見せ直す。見えていたウィンドウだけ。
    pub show: Option<Flags>,
}

/// 動かすときの WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOZORDER)。
pub const MOVE_FLAGS: u32 = 0x0005;

/// `before` の状態のウィンドウにすること。
///
/// # 契約
/// - 後: 隠すのと見せ直すのは見えていたときだけで両方そろい、活性にするのは活性でないときだけ @test(plan_follows_the_state)
#[must_use]
pub const fn plan(Before { visible, active }: Before) -> Plan {
    let (hide, show) = match (visible, active) {
        (false, _) => (None, None),
        (true, true) => (Some(Flags { changing: 0x0083, changed: 0x2000_1883 }), Some(Flags { changing: 0x0043, changed: 0x5000_1847 })),
        (true, false) => (Some(Flags { changing: 0x0097, changed: 0x2000_1897 }), Some(Flags { changing: 0x0043, changed: 0x1000_1843 })),
    };
    Plan { hide, activate: !active, show }
}

#[cfg(test)]
mod tests {
    use super::{Before, plan};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn plan_follows_the_state(visible: bool, active: bool) {
            let done = plan(Before { visible, active });
            prop_assert_eq!(done.hide.is_some(), visible);
            prop_assert_eq!(done.show.is_some(), visible);
            prop_assert_eq!(done.activate, !active);
        }
    }
}
