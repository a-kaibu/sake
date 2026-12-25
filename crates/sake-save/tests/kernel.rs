//! kome の番号と時刻の保存。

use kome::{Deadline, Duration, Instant, InstanceId, ObjectId, Period};
use sake_save::{LoadError, read, write};

use proptest::prelude::*;

/// 書いた形は、後の版でも読めるように変えない。
#[test]
fn the_layout_never_changes() {
    assert_eq!(write(&InstanceId::new(5)), b"sake\x01\x05");
    assert_eq!(write(&Instant::from_nanos(300)), b"sake\x01\xac\x02");
    assert_eq!(write(&Deadline::At(Instant::from_nanos(300))), b"sake\x01\x01\x04\x01\x02\xac\x02");
    assert_eq!(write(&Deadline::Never), b"sake\x01\x02\x00");
    let id = read::<ObjectId>(b"sake\x01\x01\x01\x07\x02\x01\x02\x03\x01\x05");
    assert_eq!(id.map(|id| (id.slot(), id.generation(), id.issuer())), Ok((7, 2, InstanceId::new(5))));
}

#[test]
fn values_that_never_existed_are_refused() {
    assert_eq!(read::<ObjectId>(b"sake\x01\x01\x01\x07\x02\x01\x00\x03\x01\x05"), Err(LoadError::Malformed), "世代 0 の番号");
    assert_eq!(read::<Period>(&write(&0u64)), Err(LoadError::Malformed), "長さ 0 の周期");
    assert_eq!(read::<Deadline>(b"sake\x01\x03\x00"), Err(LoadError::Newer), "知らない種類");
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
