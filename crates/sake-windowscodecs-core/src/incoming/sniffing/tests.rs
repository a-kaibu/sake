use super::Sniffing;
use proptest::prelude::*;

const ALL: [Sniffing; 3] = [Sniffing::Short, Sniffing::Long, Sniffing::Unsure];

fn png(kinds: &[&[u8; 4]]) -> Vec<u8> {
    let mut file = super::SIGNATURE.to_vec();
    for kind in kinds {
        file.extend_from_slice(&1u32.to_be_bytes());
        file.extend_from_slice(*kind);
        file.extend_from_slice(&[0; 5]);
    }
    file
}

#[test]
fn the_length_follows_the_readers() {
    assert_eq!(ALL.map(Sniffing::sniffed), [Some(24), Some(33), None]);
    assert_eq!(ALL.map(Sniffing::read), [Sniffing::Long; 3]);
    assert_eq!(ALL.map(Sniffing::unloaded), [Sniffing::Short, Sniffing::Unsure, Sniffing::Unsure]);
}

#[test]
fn loading_a_file_follows_the_measured_cases() {
    let from = |file: &[u8]| Sniffing::Short.loaded(file);
    assert_eq!(from(b"BM123"), Sniffing::Short);
    assert_eq!(from(b"GIF89a"), Sniffing::Long);
    assert_eq!(from(&png(&[b"IHDR", b"IDAT", b"IEND"])), Sniffing::Short);
    assert_eq!(from(&png(&[b"IHDR", b"tEXt", b"IDAT", b"IEND"])), Sniffing::Long);
    assert_eq!(from(&png(&[b"IHDR", b"gAMA", b"IDAT", b"IEND"])), Sniffing::Unsure);
    assert_eq!(from(&[0xff, 0xd8]), Sniffing::Unsure);
    assert_eq!(Sniffing::Long.loaded(b"BM"), Sniffing::Long);
}

proptest! {
    #[test]
    fn a_long_sniff_stays_long_whatever_is_loaded(file in proptest::collection::vec(any::<u8>(), 0..64), before in 0..3usize) {
        let before = ALL.get(before).copied().unwrap_or_default();
        prop_assert_eq!(Sniffing::Long.loaded(&file), Sniffing::Long);
        if before == Sniffing::Unsure {
            prop_assert_ne!(before.loaded(&file), Sniffing::Short);
        }
    }
}

#[test]
fn reading_blocks_follows_the_measured_cases() {
    let read = |from: Sniffing, names: &[&[u8; 4]]| from.listed(names.iter().map(|&&name| name));
    assert_eq!(read(Sniffing::Short, &[b"gAMA", b"iTXt"]), Sniffing::Long);
    assert_eq!(read(Sniffing::Short, &[b"gAMA"]), Sniffing::Unsure);
    assert_eq!(read(Sniffing::Long, &[b"gAMA"]), Sniffing::Long);
    assert_eq!(read(Sniffing::Short, &[]), Sniffing::Short);
}

proptest! {
    /// 読み手を作った跡は、降りると長さが分からなくなる。塊の名前を読んだ後は、tEXt があれば長い読みになる。
    #[test]
    fn unloading_and_listing_keep_the_length_known_only_when_measured(at in 0..3_usize, text in any::<bool>(), other in any::<bool>()) {
        let before = ALL[at];
        prop_assert_eq!(before.unloaded() == Sniffing::Short, before == Sniffing::Short);
        prop_assert_eq!(before.unloaded().sniffed().is_some(), before == Sniffing::Short);
        let names = [text.then_some(*b"tEXt"), other.then_some(*b"gAMA")];
        let after = before.listed(names.iter().copied().flatten());
        if text {
            prop_assert_eq!(after.sniffed(), Some(33));
        } else if !other {
            prop_assert_eq!(after, before);
        } else {
            prop_assert_eq!(after == Sniffing::Long, before == Sniffing::Long);
        }
    }
}
