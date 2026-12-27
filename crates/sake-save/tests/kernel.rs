//! kome の番号と時刻の保存。

use kome::{Deadline, Duration, Instant, InstanceId, ObjectId, Period};
use sake_save::{LoadError, read, write};

use proptest::prelude::*;

#[test]
fn numbers_and_times_are_written_plainly() {
    assert_eq!(write(&InstanceId::new(5)), [5]);
    assert_eq!(write(&Instant::from_nanos(300)), [0xac, 0x02]);
    assert_eq!(write(&Deadline::At(Instant::from_nanos(300))), [0, 0xac, 0x02]);
    assert_eq!(write(&Deadline::Never), [1]);
    let id = read::<ObjectId>(&[1, 7, 1, 2, 1, 5]);
    assert_eq!(id.map(|id| (id.slot(), id.generation(), id.issuer())), Ok((7, 2, InstanceId::new(5))));
}

#[test]
fn values_that_never_existed_are_refused() {
    assert_eq!(read::<ObjectId>(&[1, 7, 1, 0, 1, 5]), Err(LoadError::Malformed), "世代 0 の番号");
    assert_eq!(read::<Period>(&write(&0u64)), Err(LoadError::Malformed), "長さ 0 の周期");
    assert_eq!(read::<Deadline>(&[2]), Err(LoadError::Malformed), "無い種類");
}

proptest! {
    #[test]
    fn times_return(nanos: u64) {
        let at = Instant::from_nanos(nanos);
        prop_assert_eq!(read(&write(&at)), Ok(at));
        prop_assert_eq!(read(&write(&Deadline::At(at))), Ok(Deadline::At(at)));
        let span = Duration::from_nanos(nanos);
        prop_assert_eq!(read(&write(&span)), Ok(span));
        let period = Period::new(span);
        prop_assert_eq!(read(&write(&period)), Ok(period));
    }
}
