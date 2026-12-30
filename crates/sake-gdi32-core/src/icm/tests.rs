//! SetICMMode の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::{Hdc, Number};
use sake_winapi::error::WinError;

use super::*;

/// 一つだけの DC。
struct Dc {
    mode: u32,
    named: bool,
    transform: bool,
}

impl Management for Dc {
    fn mode(&self, dc: Hgdi) -> Option<(u32, Hgdi)> {
        (dc == Hgdi(1)).then_some((self.mode, Hgdi(2)))
    }

    fn managed_on(&self, _: Hgdi, _: Hgdi) -> Managed {
        Managed::First(Transform::Named)
    }

    fn set_mode(&mut self, _: Hgdi, mode: u32) {
        self.mode = mode;
    }

    fn keep_transform(&mut self, _: Hgdi, kept: bool) {
        self.transform = kept;
    }

    fn first_profile_name(&mut self) -> bool {
        !core::mem::replace(&mut self.named, true)
    }
}

proptest! {
    /// set_icm_mode は状態を [`icm_step`] のとおりに替え、ON にしたら変換を持ち、DC でなければ失敗を返す。
    #[test]
    fn set_icm_mode_follows_the_step(mode in 0u32..6, named in any::<bool>()) {
        let mut dc = Dc { mode: ICM_OFF, named, transform: false };
        let answer = set_icm_mode(&mut dc, (Hdc(1), Number(mode))).expect("答え");
        let step = icm_step(ICM_OFF, Managed::First(Transform::Named), mode).expect("測った形");
        prop_assert_eq!((dc.mode, answer.value), (step.next, step.answer));
        prop_assert_eq!(dc.transform, mode == ICM_ON);
        let file_not_found = mode == ICM_ON && !named;
        prop_assert_eq!(answer.error == Some(WinError::FILE_NOT_FOUND), file_not_found);
        let missing = set_icm_mode(&mut dc, (Hdc(3), Number(mode))).expect("答え");
        prop_assert_eq!((missing.value, missing.error), (0, Some(WinError::INVALID_PARAMETER)));
    }
}
