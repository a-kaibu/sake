//! プロセスごとの持ち分と、今の場所の名前。

use sake_files::Links;
use super::*;

proptest! {
    /// 子は、分かれたときの自分の値を持ち続ける。
    #[test]
    fn holdings_stay_with_their_process(mask in 0..0o1000_u16, other in 0..0o1000_u16, extra in 0..60_i32) {
        let mut files = files();
        files.umask(mask);
        let before = files.holdings(Process(2));
        prop_assert_eq!(before.map(|(mask, _)| mask), Some(mask));
        prop_assert_eq!(files.holdings(Process(3)), None);
        prop_assert_eq!(files.fork(Process(3)), Ok(()));
        prop_assert_eq!(files.switch(Process(3)), Ok(()));
        files.umask(other);
        files.attach(extra, 1, Access::Read).unwrap();
        prop_assert_eq!(files.holdings(Process(2)), before);
        let (shown, size) = files.holdings(Process(3)).unwrap_or_default();
        prop_assert_eq!(shown, other);
        prop_assert!(size.is_power_of_two() || size.is_multiple_of(64));
        prop_assert!(size > extra.unsigned_abs());
    }

    /// 今の場所の名前は、たどった部分を並べたもの。届くかは、最後の名前を問わない。
    #[test]
    fn the_current_place_is_the_way_there(parts in prop::collection::vec("[a-c]{1,3}", 0..5), missing in 0..6_usize) {
        let mut files = files();
        for part in &parts {
            files.make_directory(Path::here(part.as_bytes()), 0o755).unwrap();
            files.enter(Path::here(part.as_bytes())).unwrap();
        }
        let place = format!("/{}", parts.join("/"));
        prop_assert_eq!(files.current(), Ok(place.clone().into_bytes()));
        let mut asked = parts.clone();
        asked.insert(missing.min(parts.len()), "zz".to_owned());
        let last = missing >= parts.len();
        let path = format!("/{}", asked.join("/"));
        prop_assert_eq!(files.reaches(Path::here(path.as_bytes())), if last { Ok(()) } else { Err(Refusal::NoEntry.into()) });
        prop_assert_eq!(files.stat(Path::here(path.as_bytes()), Links::Follow).map(|_| ()), Err(Refusal::NoEntry.into()));
    }
}
