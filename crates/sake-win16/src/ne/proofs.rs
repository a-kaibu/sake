//! NE の解析の Kani の証明。

use super::relocations::chain;
use super::resources::span;
use super::read::full;
use super::{MAX_SEGMENTS, SegmentNumber, Source, sector_at};

impl kani::Arbitrary for Source {
    fn any() -> Source {
        match kani::any::<u8>() % 4 {
            0 => Source::LowByte,
            1 => Source::Segment,
            2 => Source::Far,
            _ => Source::Offset,
        }
    }
}

/// 作れた番号は、どの数の表でも表の中を指す。
#[kani::proof]
#[kani::unwind(1)]
fn segment_numbers_are_inside_the_table() {
    let (number, count): (u16, u16) = kani::any();
    match SegmentNumber::new(number, count) {
        Ok(made) => {
            assert!(u16::from(made.get()) == number);
            assert!(made.index() < usize::from(count) && made.index() + 1 == usize::from(number));
        }
        Err(_) => assert!(number == 0 || number > count || number > MAX_SEGMENTS),
    }
}

/// 長さの欄は 0 だけが 64 KiB で、他はそのままの長さである。
#[kani::proof]
#[kani::unwind(1)]
fn sizes_name_sixty_four_kilobytes_by_zero() {
    let len: u16 = kani::any();
    let bytes = full(len);
    assert!(if len == 0 { bytes == 0x1_0000 } else { bytes == usize::from(len) });
}

/// 区画の位置は、桁があふれるときだけ無く、あるときは番号の 2 の冪倍である。
#[kani::proof]
#[kani::unwind(1)]
fn sectors_scale_without_wrapping() {
    let (sector, shift): (u16, u16) = kani::any();
    let whole = if shift < 32 { Some(u64::from(sector) << shift) } else { None };
    match sector_at(sector, shift) {
        Some(at) => assert!(whole == Some(at as u64)),
        None => assert!(whole.is_none_or(|at| at > u64::from(u32::MAX))),
    }
}

/// 資源の範囲は、どのファイルの長さでもファイルの中に収まる。
#[kani::proof]
#[kani::unwind(1)]
fn resource_spans_stay_in_the_file() {
    let (file, sector, sectors, shift): (usize, u16, u16, u16) = kani::any();
    if let Ok((start, len)) = span(file, sector, sectors, shift) {
        assert!(start <= file && len <= file - start);
    }
}

/// どの内容の鎖でも、たどることは必ず終わり、場所は内容の中にあって互いに重ならない。
#[kani::proof]
#[kani::unwind(6)]
fn sites_never_overlap() {
    let contents: [u8; 5] = kani::any();
    let source: Source = kani::any();
    let width = source.width();
    let mut taken = [false; 5];
    if let Ok(sites) = chain(&contents, &mut taken, kani::any(), source) {
        assert!(!sites.is_empty() && sites.len() * width.max(2) <= contents.len());
        for (at, site) in sites.iter().enumerate() {
            assert!(usize::from(*site) + width <= contents.len());
            for other in &sites[..at] {
                assert!(site.abs_diff(*other) as usize >= width);
            }
        }
    }
}
