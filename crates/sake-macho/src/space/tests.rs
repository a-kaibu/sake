//! セグメントの列を値から組み立てて置き、頁を一枚ずつ持つ遅いモデルと比べる。

use sake_ordered::BTreeMap;

use proptest::prelude::*;

use super::{END, Space};
use crate::bytes::PAGE;
use crate::fat::Slice;
use crate::{Fault, Rights};

/// ファイルの頁の数。
const PAGES: u64 = 6;

/// `LC_SEGMENT_64` の元の値。
#[derive(Clone, Copy, Debug)]
struct Fields {
    address: u64,
    size: u64,
    offset: u64,
    bytes: u64,
    most: u32,
    now: u32,
    flags: u32,
}

impl Fields {
    /// 番号と大きさの後のバイト列 (名前 16、欄、節の数、旗)。
    fn body(&self) -> Vec<u8> {
        let mut body = vec![0; 16];
        for value in [self.address, self.size, self.offset, self.bytes] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        for value in [self.most, self.now, 0, self.flags] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        body
    }
}

/// 一枚の頁の権限と、ファイルから写す位置 (0 の頁なら `None`)。
type Page = (Rights, Option<u64>);

#[derive(Debug, Default, PartialEq)]
struct Memory {
    lowest: u64,
    pages: BTreeMap<u64, Page>,
    started: bool,
    header: bool,
    sealed: Option<(u64, u64)>,
}

/// `number` 枚目の頁の位置。
fn step(from: u64, number: u64) -> u64 {
    from.saturating_add(number.saturating_mul(PAGE))
}

/// 番地を持つ頁の始まり。
fn down(at: u64) -> u64 {
    (at / PAGE).saturating_mul(PAGE)
}

/// 頁を `pages` 枚置く。塞がっているか、置けない所があれば何も置けない。
fn put(memory: &mut Memory, first: u64, pages: u64, page: impl Fn(u64) -> Page) -> Result<(), Fault> {
    let inside = pages.checked_mul(PAGE).and_then(|size| first.checked_add(size)).is_some_and(|end| end <= END);
    if !inside || first < memory.lowest {
        return Err(Fault::Space);
    }
    let places: Vec<u64> = (0..pages).map(|number| step(first, number)).collect();
    if places.iter().any(|at| memory.pages.contains_key(at)) {
        return Err(Fault::Space);
    }
    memory.pages.extend(places.into_iter().zip((0..pages).map(page)));
    Ok(())
}

/// 上の端の番地まで、頁に切り上げる (最後の頁の途中からは 0)。
fn up(at: u64) -> u64 {
    down(at.wrapping_add(PAGE - 1))
}

/// 列を置いたメモリ。
fn model(segments: &[Fields], slice: &Slice, slide: u64, entry: u64) -> Result<Memory, Fault> {
    let mut memory = Memory::default();
    for segment in segments {
        let in_file = segment.offset.checked_add(segment.bytes).is_some_and(|end| end <= slice.size);
        let at = slice.at.checked_add(segment.offset).ok_or(Fault::Segment)?;
        if !in_file || at % PAGE != 0 {
            return Err(Fault::Segment);
        }
        let start = segment.address.checked_add(slide).ok_or(Fault::Space)?;
        if segment.size != 0 && segment.address == 0 && segment.bytes == 0 && (segment.most | segment.now) % 8 == 0 {
            let lowest = up(start.checked_add(segment.size).ok_or(Fault::Space)?);
            if memory.pages.keys().any(|&page| page < lowest) || lowest < memory.lowest || lowest >= END {
                return Err(Fault::Space);
            }
            memory.lowest = lowest;
        } else if segment.size != 0 {
            let end = start.wrapping_add(segment.size);
            let (first, after) = (down(start), up(end));
            if segment.flags & 0x10 != 0 {
                if memory.sealed.is_some() {
                    return Err(Fault::Segment);
                }
                memory.sealed = Some((first, after.max(first)));
            }
            let size = after.checked_sub(first).ok_or(Fault::Space)?;
            if size != 0 {
                let filled = up(at.saturating_add(segment.bytes)).saturating_sub(at);
                let rights = Rights::of(crate::Masks { now: segment.now, most: segment.most });
                if filled != 0 {
                    put(&mut memory, first, filled / PAGE, |number| (rights, Some(step(at, number))))?;
                }
                if size > filled {
                    if (segment.now | segment.most) & !0x47 != 0 {
                        return Err(Fault::Segment);
                    }
                    let zeros = first.checked_add(filled).ok_or(Fault::Space)?;
                    put(&mut memory, zeros, size.saturating_sub(filled) / PAGE, |_| (rights, None))?;
                }
                if (start..end).contains(&entry) {
                    memory.started = segment.now & 5 == 5;
                }
            }
        }
        if segment.offset == 0 && segment.bytes != 0 {
            if memory.header || segment.now & 5 != 5 {
                return Err(Fault::Header);
            }
            memory.header = true;
        }
    }
    Ok(memory)
}

/// 実装の置いたメモリを、頁ごとに直す。
fn placed(file: &[u8], segments: &[Fields], slice: Slice, slide: u64, entry: u64) -> Result<Memory, Fault> {
    let bodies: Vec<Vec<u8>> = segments.iter().map(Fields::body).collect();
    let mut space = Space::new(file, slice, slide, entry);
    for body in &bodies {
        space.segment(body)?;
    }
    let mut memory = Memory { lowest: space.lowest, pages: BTreeMap::new(), started: space.started, header: space.header, sealed: space.sealed };
    for region in &space.regions {
        // (内容は、ファイルの中の位置で比べる)
        let from = (!region.bytes.is_empty()).then(|| u64::try_from(region.bytes.as_ptr().addr().saturating_sub(file.as_ptr().addr())).unwrap());
        assert_ne!(region.size, 0);
        for number in 0..region.size / PAGE {
            let taken = memory.pages.insert(step(region.start, number), (region.rights, from.map(|from| step(from, number))));
            assert_eq!(taken, None);
        }
    }
    Ok(memory)
}

/// 番地は少ない頁に集め、重なりと境が起きるようにする。
fn near() -> impl Strategy<Value = u64> {
    (0_u64..8, prop_oneof![4 => Just(0), 1 => Just(1), 1 => Just(PAGE - 1)]).prop_map(|(page, within)| step(within, page))
}

fn address() -> impl Strategy<Value = u64> {
    prop_oneof![6 => near(), 1 => near().prop_map(|below| END.saturating_sub(below)), 1 => Just(u64::MAX - PAGE + 1), 1 => any::<u64>()]
}

/// 最初の頁を塞ぐもの (page zero) と、条件の一つを欠くもの。番地の終わりほどの大きさは、頁を置かないものだけ (モデルは頁を一枚ずつ持つ)。
fn zero() -> impl Strategy<Value = Fields> {
    let address = prop_oneof![8 => Just(0), 1 => Just(PAGE)];
    let bytes = prop_oneof![6 => Just(0), 1 => Just(PAGE)];
    let rights = || prop_oneof![6 => Just(0_u32), 1 => Just(1), 1 => Just(5), 1 => Just(8)];
    let offset = prop_oneof![Just(0), Just(PAGE)];
    let small = (address, near(), bytes, offset, rights(), rights()).prop_map(|(address, size, bytes, offset, most, now)| Fields { address, size, offset, bytes, most, now, flags: 0 });
    let large = prop_oneof![Just(END), Just(END - PAGE), Just(u64::MAX)].prop_map(nothing);
    prop_oneof![8 => small, 1 => large]
}

fn fields() -> impl Strategy<Value = Fields> {
    prop_oneof![4 => any_fields(), 1 => zero()]
}

fn any_fields() -> impl Strategy<Value = Fields> {
    let size = prop_oneof![8 => near(), 1 => Just(u64::MAX), 1 => any::<u64>()];
    let offset = prop_oneof![4 => Just(0), 4 => (0..PAGES).prop_map(|page| step(0, page)), 1 => near(), 1 => any::<u64>()];
    let bytes = prop_oneof![3 => Just(0), 6 => near(), 1 => any::<u64>()];
    let rights = prop_oneof![3 => Just(0_u32), 3 => Just(5), 2 => Just(3), 2 => Just(7), 1 => Just(0x45), 1 => Just(0x80), 1 => any::<u32>()];
    let flags = prop_oneof![8 => Just(0_u32), 2 => Just(0x10), 1 => any::<u32>()];
    (address(), size, offset, bytes, rights.clone(), rights, flags).prop_map(|(address, size, offset, bytes, most, now, flags)| Fields { address, size, offset, bytes, most, now, flags })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn segments_are_placed_as_the_model_does(
        segments in prop::collection::vec(fields(), 1..4),
        at in prop_oneof![Just(0), Just(PAGE), Just(1)],
        slide in prop_oneof![4 => Just(0), 2 => Just(PAGE), 1 => Just(END)],
        entry in near(),
    ) {
        // (置くファイルは、頁の端の途中で終わる)
        let file = vec![7; usize::try_from(PAGES * PAGE - 100).unwrap()];
        let size = u64::try_from(file.len()).unwrap().saturating_sub(at);
        let slice = || Slice { at, size, told: None };
        prop_assert_eq!(placed(&file, &segments, slice(), slide, entry), model(&segments, &slice(), slide, entry));
    }
}

/// 番地 `address` から `size` バイト、ファイルの `offset` から `bytes` バイトの、読んで実行できるセグメント。
fn code(address: u64, size: u64, offset: u64, bytes: u64) -> Fields {
    Fields { address, size, offset, bytes, most: 5, now: 5, flags: 0 }
}

/// page zero。
fn nothing(size: u64) -> Fields {
    Fields { address: 0, size, offset: 0, bytes: 0, most: 0, now: 0, flags: 0 }
}

/// 乱数では当たりにくい境。
#[test]
fn the_edges_of_the_address_space_and_of_the_file() {
    let file = vec![7; usize::try_from(PAGES * PAGE).unwrap()];
    let length = PAGES * PAGE;
    let slice = || Slice { at: 0, size: length, told: None };
    let held = |segments: &[Fields]| {
        let held = placed(&file, segments, slice(), 0, 0);
        assert_eq!(held, model(segments, &slice(), 0, 0), "{segments:?}");
        held.map(|memory| memory.lowest)
    };
    // ファイルの終わりちょうどまでと、その一バイト先
    assert_eq!(held(&[code(PAGE, PAGE, PAGE, length - PAGE)]), Ok(0));
    assert_eq!(held(&[code(PAGE, PAGE, PAGE, length - PAGE + 1)]), Err(Fault::Segment));
    // page zero はすぐ上の範囲に接してよく、重なれない
    assert_eq!(held(&[code(PAGE, PAGE, 0, PAGE), nothing(PAGE)]), Ok(PAGE));
    assert_eq!(held(&[code(PAGE, PAGE, 0, PAGE), nothing(2 * PAGE)]), Err(Fault::Space));
    // 狭められず、同じ広さは置き直せる
    assert_eq!(held(&[nothing(2 * PAGE), nothing(PAGE)]), Err(Fault::Space));
    assert_eq!(held(&[nothing(PAGE), nothing(PAGE)]), Ok(PAGE));
    // 番地の終わりの手前まで
    assert_eq!(held(&[nothing(END - PAGE)]), Ok(END - PAGE));
    assert_eq!(held(&[nothing(END)]), Err(Fault::Space));
    // page zero より下には置けない
    assert_eq!(held(&[nothing(2 * PAGE), code(PAGE, PAGE, 0, PAGE)]), Err(Fault::Space));
    // ファイルの頁で足りれば、0 の頁の権限のビットは調べない
    assert_eq!(held(&[Fields { most: 0x85, now: 0x85, ..code(PAGE, PAGE, PAGE, PAGE) }]), Ok(0));
    // セグメントのすぐ後の番地は、入口を持たない
    for (entry, started) in [(2 * PAGE - 1, true), (2 * PAGE, false)] {
        let memory = placed(&file, &[code(PAGE, PAGE, 0, PAGE)], slice(), 0, entry).unwrap();
        assert_eq!(memory.started, started, "{entry:#x}");
    }
    // 接する範囲は重ならない (後のものが下でも上でも)
    for (first, second) in [(PAGE, 2 * PAGE), (2 * PAGE, PAGE)] {
        assert_eq!(held(&[code(first, PAGE, 0, PAGE), code(second, PAGE, PAGE, PAGE)]), Ok(0));
    }
}

/// 節の表がコマンドに収まらないセグメントと、欄の足りないセグメントは拒む。
#[test]
fn a_segment_holds_its_fields_and_sections() {
    let place = |body: &[u8]| Space::new(&[], Slice { at: 0, size: 0, told: None }, 0, 0).segment(body);
    let body = Fields { address: 0, size: 0, offset: 0, bytes: 0, most: 0, now: 0, flags: 0 }.body();
    assert_eq!(place(&body), Ok(()));
    assert_eq!(place(&body[..body.len() - 1]), Err(Fault::Segment));
    // 節は一つにつき 80 バイト
    let mut one = body.clone();
    one[56] = 1;
    for (more, held) in [(79, Err(Fault::Segment)), (80, Ok(()))] {
        let mut body = one.clone();
        body.resize(body.len() + more, 0);
        assert_eq!(place(&body), held, "{more}");
    }
}
