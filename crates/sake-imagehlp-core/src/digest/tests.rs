use proptest::prelude::*;

use super::headers::Headers;
use super::{Cut, pieces, plan};

/// 節の中身の位置を持つ、小さな像。
fn image(sections: &[(&[u8], u32, u32, u32)], directories: &[(usize, u32, u32)], length: usize) -> Vec<u8> {
    let mut file = vec![0; length];
    let put = |file: &mut [u8], at: usize, value: u32| file.get_mut(at..at.saturating_add(4)).unwrap().copy_from_slice(&value.to_le_bytes());
    file.get_mut(..2).unwrap().copy_from_slice(b"MZ");
    put(&mut file, 0x3C, 0x80);
    put(&mut file, 0x80, 0x4550);
    put(&mut file, 0x84, u32::try_from(sections.len()).unwrap().checked_shl(16).unwrap());
    put(&mut file, 0x94, 224);
    put(&mut file, 0x98, 0x000E_010B);
    put(&mut file, 0x98 + 8, 0x300);
    put(&mut file, 0x98 + 56, 0x9000);
    put(&mut file, 0x98 + 60, 0x400);
    put(&mut file, 0x98 + 64, 0x1234);
    put(&mut file, 0x98 + 92, 16);
    for &(index, rva, size) in directories {
        put(&mut file, 0x98 + 96 + index * 8, rva);
        put(&mut file, 0x98 + 96 + index * 8 + 4, size);
    }
    for (n, &(name, address, raw, size)) in sections.iter().enumerate() {
        let at = 0x178 + n * 40;
        file.get_mut(at..at.checked_add(name.len()).unwrap()).unwrap().copy_from_slice(name);
        put(&mut file, at + 8, size);
        put(&mut file, at + 12, address);
        put(&mut file, at + 16, size);
        put(&mut file, at + 20, raw);
    }
    file
}

fn cut() -> impl Strategy<Value = Cut> {
    (0u64..60, 0u64..12).prop_map(|(start, length)| Cut { start, end: start.saturating_add(length) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn pieces_are_the_bytes_outside_the_cuts(span in cut(), mut cuts in prop::collection::vec(cut(), 0..5)) {
        cuts.sort_unstable();
        let left = pieces(span, &cuts);
        prop_assert!(left.iter().all(|p| p.start < p.end));
        prop_assert!(left.windows(2).all(|w| w.first().unwrap().end <= w.get(1).unwrap().start));
        let kept: Vec<u64> = left.iter().flat_map(|p| p.start..p.end).collect();
        let model: Vec<u64> = (span.start..span.end).filter(|&b| !cuts.iter().any(|c| c.start <= b && b < c.end)).collect();
        prop_assert_eq!(kept, model);
    }

    #[test]
    fn headers_hide_the_signature_fields(level in any::<u32>(), start in 0u32..0x600, size in 0u32..0x100) {
        let file = image(&[(b".text", 0x1000, 0x400, 0x200), (b".debug", 0x2000, 0x600, 0x200)], &[(4, start, size)], 0x800);
        let listed = plan(&file, level).unwrap();
        prop_assert!(listed.complete);
        let nt = listed.chunks.get(1).unwrap();
        prop_assert_eq!(nt.get(24 + 64..24 + 68).unwrap(), &[0; 4]);
        prop_assert_eq!(nt.get(24 + 96 + 32..24 + 96 + 40).unwrap(), &[0; 8]);
        prop_assert_eq!(&listed, &plan(&file, level & 7).unwrap());
        let sections = listed.chunks.len().saturating_sub(3);
        prop_assert_eq!(sections, if level & 1 == 0 { 1 } else { 2 });
    }

    #[test]
    fn any_bytes_are_answered(file in prop::collection::vec(any::<u8>(), 0..64), level in 0u32..8) {
        let mut whole = image(&[(b".text", 0x1000, 0x400, 0x200)], &[(1, 0x1000, 0x28), (2, 0x1040, 0x20), (5, 0x1100, 0x20)], 0x600);
        whole.get_mut(0x400..0x400 + file.len()).unwrap().copy_from_slice(&file);
        prop_assert!(plan(&whole, level).is_ok());
        prop_assert!(Headers::open(&file).is_none());
    }
}
