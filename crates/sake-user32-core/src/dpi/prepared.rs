//! DPI を指定して寸法を聞く関数の一度だけの準備。
//!
//! 画面と同じ DPI を指定した GetSystemMetricsForDpi と SPI_GETNONCLIENTMETRICS は、DPI を指定しない関数と同じ準備を使う
//! (guest/dpiafter18.golden・dpiafter19.golden・dpiafter26.golden)。画面と違う DPI の SPI_GETNONCLIENTMETRICS は自分だけの
//! 準備を持ち、同じ DPI の SM_CXSIZE を聞くとそれも済む (guest/dpiafter9.golden・dpiafter10.golden・dpiafter23.golden)。

use sake_save::Save;

use super::metrics::SCREEN_DPI;

/// 呼び出しの DPI `dpi` が画面の DPI と同じで、DPI を指定しない関数の準備を使うか。
#[must_use]
pub const fn shares_plain(dpi: u32) -> bool {
    dpi == SCREEN_DPI
}

/// 画面と違う DPI の SPI_GETNONCLIENTMETRICS の準備。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct OtherDpi {
    /// 済んだか。
    #[save(1)]
    done: bool,
}

impl OtherDpi {
    /// 準備を済ませる。初めて済ませたのなら真。
    pub const fn prepare(&mut self) -> bool {
        let first = !self.done;
        self.done = true;
        first
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{OtherDpi, SCREEN_DPI, shares_plain};

    proptest! {
        #[test]
        fn only_the_screen_dpi_shares_the_plain_preparation(dpi in any::<u32>()) {
            let shares = shares_plain(dpi);
            prop_assert_eq!(shares, dpi == SCREEN_DPI);
        }

        #[test]
        fn only_the_first_prepare_is_first(calls in 1_usize..8) {
            let mut other = OtherDpi::default();
            let firsts = (0..calls).filter(|_| other.prepare()).count();
            prop_assert_eq!(firsts, 1);
        }
    }
}
