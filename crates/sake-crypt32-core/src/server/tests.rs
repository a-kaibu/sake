use proptest::prelude::*;

use super::*;
use crate::signed::{Extension, certificate};

/// 中身 `body` の DER の値 (128 バイト未満)。
fn value(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut encoded = vec![tag, u8::try_from(body.len()).unwrap()];
    encoded.extend_from_slice(body);
    encoded
}

/// 有効期間が `years` の年の初めから終わりの証明書。
fn dated(from: u8, until: u8) -> Vec<u8> {
    let time = |year: u8| value(0x17, format!("{year:02}0101000000Z").as_bytes());
    let algorithm = value(SEQUENCE, &value(OID, &[0x2a]));
    let name = value(SEQUENCE, &[]);
    let validity = value(SEQUENCE, &[time(from), time(until)].concat());
    let key = value(SEQUENCE, &[algorithm.clone(), value(0x03, &[0])].concat());
    let signed_part = value(SEQUENCE, &[value(0x02, &[1]), algorithm.clone(), name.clone(), validity, name, key].concat());
    value(SEQUENCE, &[signed_part, algorithm, value(0x03, &[0])].concat())
}

proptest! {
    #[test]
    fn a_certificate_serves_when_its_usages_say_so(usages in proptest::collection::vec(0_u8..5, 0..3), present: bool) {
        let encoded = dated(20, 40);
        let mut held = certificate(&encoded).unwrap();
        // 1.3.6.1.5.5.7.3.n (1 が serverAuth)
        let listed: Vec<u8> = usages.iter().flat_map(|&usage| value(OID, &[0x2b, 6, 1, 5, 5, 7, 3, usage])).collect();
        let listed = value(SEQUENCE, &listed);
        if present {
            held.extensions.push(Extension { oid: EXTENDED_KEY_USAGE.to_owned(), critical: false, value: &listed });
        }
        prop_assert_eq!(serves(&held), !present || usages.contains(&1));
    }

    #[test]
    fn windows_overlap_and_clamp(from in 0_u8..49, until in 0_u8..49, other in (0_u64..100, 0_u64..100), now in 0_u64..100) {
        let encoded = dated(from, until);
        let read = Window::of(&certificate(&encoded).unwrap()).unwrap();
        // 2000 年の初めは 1970 年から 946684800 秒
        prop_assert_eq!(read.from >= 946_684_800, true);
        prop_assert_eq!(read.from <= read.until, from <= until);
        let one = Window { from: other.0, until: other.1 };
        let two = Window { from: other.1 / 2, until: other.0.saturating_add(10) };
        let both = one.and(two);
        prop_assert_eq!(both.holds(now), one.holds(now) && two.holds(now));
        if both.from <= both.until {
            prop_assert!(both.holds(both.nearest(now)));
        }
    }
}
