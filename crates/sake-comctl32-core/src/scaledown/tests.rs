use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Extent, FromArg as _, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Operation as _, Step};

use super::{LoadIconWithScaleDown, NOT_FOUND, S_OK};

const OUT: u32 = 0x1000;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 読めたアイコンを受け取り先に書いて `S_OK`、無ければ NULL を書いて無い資源の答え。負の大きさは読まずに断る。
    #[test]
    fn writes_the_loaded_icon(width in any::<i32>(), height in any::<i32>(), loaded in proptest::option::of(1..u32::MAX)) {
        let mut memory: BTreeMap<u32, u8> = (0..4_u32).map(|at| (OUT.saturating_add(at), 0xff)).collect();
        let args = (Hinstance(0x40_0000), Va::new(5), Extent(width), Extent(height), HandleOut::from_arg(OUT));
        let step = LoadIconWithScaleDown::start(Guest::sole(&mut memory), args);
        if width < 0 || height < 0 {
            prop_assert!(step.is_err());
            return Ok(());
        }
        let Ok(Step::Ask(_, next)) = step else { return Err(TestCaseError::fail("読まない")) };
        let done = LoadIconWithScaleDown::resume(Guest::sole(&mut memory), next, loaded);
        let expected = match loaded {
            Some(_) => Answer::fail(WinError::SUCCESS, S_OK),
            None => Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, NOT_FOUND),
        };
        prop_assert_eq!(done, Ok(Step::Done(expected)));
        let written = Guest::sole(&mut memory).words::<1>(Va::new(OUT));
        prop_assert_eq!(written, Ok([loaded.absent(Absent::NotFound, 0)]));
    }
}
