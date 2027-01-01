use macho_unwind_info::UnwindInfo;
use proptest::prelude::*;

use super::*;

/// 表に載せる一つの関数。
#[derive(Clone, Debug)]
struct Made {
    encoding: u32,
    lsda: Option<u32>,
}

fn put(data: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        data.extend_from_slice(&word.to_le_bytes());
    }
}

/// `functions` (始まりの番地ごと) を、`split` 個ずつの頁に分けた `__unwind_info`。`compressed` は頁の形。
fn built(functions: &[(u32, Made)], end: u32, split: usize, compressed: bool, personalities: &[u32]) -> Vec<u8> {
    let all = functions;
    let pages: Vec<&[(u32, Made)]> = all.chunks(split).collect();
    let personality_at = 28usize;
    let index_at = personality_at.saturating_add(personalities.len().saturating_mul(4));
    let lsdas: Vec<(u32, u32)> = all.iter().filter_map(|(start, made)| made.lsda.map(|lsda| (*start, lsda))).collect();
    let lsda_at = index_at.saturating_add(pages.len().saturating_add(1).saturating_mul(12));
    let mut page_at = lsda_at.saturating_add(lsdas.len().saturating_mul(8));
    let small = |value: usize| u32::try_from(value).unwrap();
    let mut data = Vec::new();
    // (共通の符号は無い)
    put(&mut data, &[1, 28, 0, small(personality_at), small(personalities.len()), small(index_at), small(pages.len().saturating_add(1))]);
    put(&mut data, personalities);
    let mut bodies = Vec::new();
    let mut before = 0usize;
    for page in &pages {
        let first = page[0].0;
        let mut body = Vec::new();
        if compressed {
            let mut encodings: Vec<u32> = Vec::new();
            let mut entries = Vec::new();
            for (start, made) in *page {
                let which = encodings.iter().position(|known| *known == made.encoding).unwrap_or_else(|| {
                    encodings.push(made.encoding);
                    encodings.len().saturating_sub(1)
                });
                entries.push(start.wrapping_sub(first) | small(which) << 24);
            }
            let listed = 12usize.saturating_add(entries.len().saturating_mul(4));
            put(&mut body, &[3, 0x0C | small(entries.len()) << 16, small(listed) | small(encodings.len()) << 16]);
            put(&mut body, &entries);
            put(&mut body, &encodings);
        } else {
            put(&mut body, &[2, 8 | small(page.len()) << 16]);
            for (start, made) in *page {
                put(&mut body, &[*start, made.encoding]);
            }
        }
        put(&mut data, &[first, small(page_at), small(lsda_at.saturating_add(before.saturating_mul(8)))]);
        before = before.saturating_add(page.iter().filter(|(_, made)| made.lsda.is_some()).count());
        page_at = page_at.saturating_add(body.len());
        bodies.extend(body);
    }
    put(&mut data, &[end, 0, small(lsda_at.saturating_add(before.saturating_mul(8)))]);
    for (start, lsda) in lsdas {
        put(&mut data, &[start, lsda]);
    }
    data.extend(bodies);
    data
}

fn made() -> impl Strategy<Value = Made> {
    (any::<u32>(), prop::option::of(1u32..1000)).prop_map(|(encoding, lsda)| {
        let encoding = (encoding & !(HAS_LSDA | 3 << 28)) | if lsda.is_some() { HAS_LSDA } else { 0 };
        Made { encoding, lsda }
    })
}

proptest! {
    #[test]
    fn functions_are_found_as_by_another_reader(mut functions in prop::collection::vec((0x1000u32..0x9000, made()), 1..20), split in 1usize..5, compressed: bool, personal in 0u32..4, asked in 0u32..0xA000) {
        functions.sort_by_key(|(start, _)| *start);
        functions.dedup_by_key(|(start, _)| *start);
        if let Some((_, made)) = functions.first_mut() {
            made.encoding |= personal << 28;
        }
        let personalities = [0x100, 0x108, 0x110];
        let end = 0x9000;
        let data = built(&functions, end, split, compressed, &personalities);
        let found = find(&data, asked).unwrap();
        let reference = UnwindInfo::parse(&data).unwrap().lookup(asked).unwrap();
        prop_assert_eq!(found.map(|entry| (entry.start, entry.end, entry.encoding)), reference.map(|function| (function.start_address, function.end_address, function.opcode)));
        let expected = functions.iter().rev().find(|(start, _)| *start <= asked).filter(|_| asked < end);
        prop_assert_eq!(found.map(|entry| entry.start), expected.map(|(start, _)| *start));
        if let (Some(entry), Some((_, made))) = (found, expected) {
            prop_assert_eq!(entry.lsda, made.lsda);
            let which = (made.encoding >> 28) & 3;
            let personality = which.checked_sub(1).map(|at| personalities[usize::try_from(at).unwrap()]);
            prop_assert_eq!(entry.personality, personality);
        }
    }

    #[test]
    fn a_damaged_table_is_refused_without_a_panic(data in prop::collection::vec(any::<u8>(), 0..200), asked: u32) {
        prop_assert!(matches!(find(&data, asked), Ok(_) | Err(Malformed)));
    }
}
