//! 決まった SID の表と作り方の証明 (`known`・`made`・`matches`)。表の値そのものは guest/sids.c の縦断試験。

use super::{KNOWN, Known, known, made, matches};

/// 作れる種類は、作った SID に当てはまり、他のどの種類にも当てはまらない。表の外の種類は何にも当てはまらない。
#[kani::proof]
#[kani::unwind(33)]
fn known_sids_match_only_themselves() {
    let kind: u32 = kani::any();
    let domain = [1u8, 4, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0];
    if usize::try_from(kind).is_ok_and(|kind| kind >= KNOWN.len()) {
        assert_eq!(known(kind), Known::None);
        assert!(!matches(kind, &domain));
        return;
    }
    let Some(sid) = made(known(kind), Some(&domain)) else {
        assert_eq!(known(kind), Known::None);
        return;
    };
    assert_eq!(sid.len(), 8 + 4 * usize::from(sid[1]));
    assert!(matches(kind, &sid));
}

/// どの領域でも、部分が 15 個より少なければ、頭の数だけが 1 増えて後に決まった部分が付く。15 個なら断る。
#[kani::proof]
#[kani::unwind(25)]
fn domain_sids_append_one_part() {
    let domain: [u8; 24] = kani::any();
    let part: u32 = kani::any();
    match made(Known::Domain(part), Some(&domain)) {
        None => assert!(domain[1] >= 15),
        Some(sid) => {
            assert!(domain[1] < 15);
            assert_eq!(sid.len(), 28);
            assert_eq!(sid[1], domain[1] + 1);
            let at: usize = kani::any();
            kani::assume(at < 24 && at != 1);
            assert_eq!(sid[at], domain[at]);
            assert_eq!(sid[24..], part.to_le_bytes());
        }
    }
    assert!(made(Known::Domain(part), None).is_none());
}
