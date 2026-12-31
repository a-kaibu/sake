use super::*;
use proptest::prelude::*;

const SENDER: Sender = Sender { process: 7, user: 1000, group: 100, privileged: false };

fn message(word: usize, level: u32, kind: u32, data: &[u32]) -> Vec<u8> {
    let header = if word == 8 { 16 } else { 12 };
    let length = data.len().checked_mul(4).and_then(|bytes| bytes.checked_add(header)).unwrap();
    let mut bytes = u64::try_from(length).unwrap().to_le_bytes()[..word].to_vec();
    bytes.extend(level.to_le_bytes());
    bytes.extend(kind.to_le_bytes());
    bytes.extend(data.iter().flat_map(|field| field.to_le_bytes()));
    bytes.resize(length.next_multiple_of(word), 0);
    bytes
}

#[test]
fn credentials_must_be_the_senders_own() {
    for word in [4, 8] {
        assert_eq!(ancillary(&message(word, 1, 2, &[7, 1000, 100]), word, SENDER), Ok(Ancillary::Nothing));
        for other in [[1, 1000, 100], [7, 0, 100], [7, 1000, 0]] {
            assert_eq!(ancillary(&message(word, 1, 2, &other), word, SENDER), Err(Errno::NotPermitted));
        }
        assert_eq!(ancillary(&message(word, 1, 2, &[7, 1000]), word, SENDER), Err(Errno::Invalid));
        assert_eq!(ancillary(&message(word, 1, 99, &[]), word, SENDER), Err(Errno::Invalid));
        assert_eq!(ancillary(&message(word, 41, 99, &[]), word, SENDER), Ok(Ancillary::Nothing));
        assert_eq!(ancillary(&message(word, 1, 1, &[3]), word, SENDER), Ok(Ancillary::Descriptors(vec![3])));
        let root = Sender { user: 0, privileged: true, ..SENDER };
        assert_eq!(ancillary(&message(word, 1, 2, &[1, 0, 100]), word, root), Ok(Ancillary::Impersonation));
    }
}

#[test]
fn walking_stops_where_no_header_fits() {
    let mut bytes = message(4, 1, 2, &[7, 1000, 100]);
    bytes.extend([0xFF; 11]);
    assert_eq!(ancillary(&bytes, 4, SENDER), Ok(Ancillary::Nothing));
    bytes.push(0xFF);
    assert_eq!(ancillary(&bytes, 4, SENDER), Err(Errno::Invalid));
    // 32 ビットは全部の長さを先に確かめ、64 ビットは順に確かめる。
    for (word, wanted) in [(4, Errno::Invalid), (8, Errno::NotPermitted)] {
        let mut bytes = message(word, 1, 2, &[1, 1000, 100]);
        bytes.extend([0xFF; 16]);
        assert_eq!(ancillary(&bytes, word, SENDER), Err(wanted));
    }
    assert_eq!(ancillary(&[1; 11], 4, SENDER), Err(Errno::Invalid));
    assert_eq!(ancillary(&[], 4, SENDER), Ok(Ancillary::Nothing));
    assert_eq!(ancillary(&[1; 15], 8, SENDER), Ok(Ancillary::Nothing));
}

#[test]
fn a_long_control_buffer_is_refused() {
    assert_eq!(control_length(MOST), Ok(131_072));
    assert_eq!(control_length(MOST + 1), Err(Errno::NoBuffers));
}

proptest! {
    #[test]
    fn only_lengths_within_the_limit_are_copied(length in 0..MOST * 2) {
        let wanted = if length <= MOST { Ok(usize::try_from(length).unwrap()) } else { Err(Errno::NoBuffers) };
        prop_assert_eq!(control_length(length), wanted);
    }

    #[test]
    fn any_bytes_are_accepted_or_refused(bytes in prop::collection::vec(any::<u8>(), 0..64), wide in any::<bool>()) {
        let answer = ancillary(&bytes, if wide { 8 } else { 4 }, SENDER);
        prop_assert!(matches!(answer, Ok(_) | Err(Errno::Invalid | Errno::NotPermitted)));
    }
}

proptest! {
    #[test]
    fn descriptors_are_gathered_in_order(first in prop::collection::vec(any::<u32>(), 1..130), second in prop::collection::vec(any::<u32>(), 1..130), wide in any::<bool>()) {
        let word = if wide { 8 } else { 4 };
        let mut bytes = message(word, 1, 1, &first);
        bytes.extend(message(word, 1, 1, &second));
        let all: Vec<i32> = first.iter().chain(&second).map(|fd| fd.cast_signed()).collect();
        let wanted = if all.len() <= 253 { Ok(Ancillary::Descriptors(all)) } else { Err(Errno::Invalid) };
        prop_assert_eq!(ancillary(&bytes, word, SENDER), wanted);
    }

    #[test]
    fn received_descriptors_fit_the_room(room in 0u64..200, wide in any::<bool>(), asked in prop::collection::vec(any::<i32>(), 0..50)) {
        let word = if wide { 8 } else { 4 };
        let fds: Vec<i32> = asked.into_iter().take(descriptors_fitting(room, word)).collect();
        let (bytes, length) = rights(&fds, word, room);
        prop_assert!(length <= room);
        prop_assert!(u64::try_from(bytes.len()).unwrap() <= length);
        if fds.is_empty() {
            prop_assert_eq!(length, 0);
        } else {
            prop_assert_eq!(ancillary(&bytes, word, SENDER), Ok(Ancillary::Descriptors(fds)));
        }
    }
}
