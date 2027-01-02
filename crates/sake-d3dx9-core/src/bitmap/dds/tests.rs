//! DDS の段の試験。

use crate::texture::Kind;
use super::{MipFilter, Place, below, level, place};
use crate::bitmap::Unread;
use crate::image::{FileFormat, Info};
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

fn dds(width: u32, height: u32, mips: u32) -> Info {
    Info { width, height, depth: 1, mips, format: 21, resource: Kind::Flat, file: FileFormat::Dds }
}

proptest! {
    #[test]
    fn only_dds_skips_levels(asked in any::<u32>()) {
        let read = MipFilter::read(dds(4, 4, 3), asked);
        prop_assert!(read.skip < 32);
        if asked != u32::MAX {
            prop_assert_eq!(read.filter | read.skip << 26, asked);
        }
        let other = MipFilter::read(Info { file: FileFormat::Png, ..dds(4, 4, 1) }, asked);
        prop_assert_eq!(other, MipFilter { skip: 0, filter: asked });
    }

    #[test]
    fn dropping_levels_halves_the_sides(width in 1u32.., height in 1u32.., mips in 1u32..16, dropped in 0u32..20) {
        match below(dds(width, height, mips), dropped) {
            Some(found) => {
                prop_assert_eq!(found.mips, mips.saturating_sub(dropped));
                prop_assert_eq!(found.width, (width >> dropped).max(1));
                prop_assert_eq!(found.height, (height >> dropped).max(1));
            }
            None => prop_assert!(dropped >= mips),
        }
    }

    #[test]
    fn levels_follow_each_other(width in 1u32..9, height in 1u32..9, mips in 1u32..5, spare in 0usize..8) {
        let info = dds(width, height, mips);
        let sizes: Vec<usize> = (0..mips).map(|at| below(info, at).map_or(0, |found| usize::try_from(found.width.saturating_mul(found.height)).unwrap_or(0).saturating_mul(4))).collect();
        let total: usize = sizes.iter().sum();
        let data: Vec<u8> = (0u8..=250).cycle().take(total.saturating_add(128).saturating_add(spare)).collect();
        let mut from = 128usize;
        for (at, size) in (0u32..).zip(sizes) {
            let to = from.saturating_add(size);
            let read = level(&data, info, at).map(|bitmap| bitmap.bytes).ok();
            prop_assert_eq!(read.as_deref(), data.get(from..to));
            from = to;
        }
        prop_assert_eq!(level(&data, info, mips).map(|_| ()), Err(Unread::Broken));
        let short = data.get(..128).unwrap_or_default();
        prop_assert_eq!(level(short, info, 0).map(|_| ()), Err(Unread::Broken));
    }
}

proptest! {
    #[test]
    fn faces_follow_each_other(edge in 1u32..6, mips in 1u32..4) {
        let info = Info { resource: Kind::Cube, ..dds(edge, edge, mips) };
        let sizes: Vec<usize> = (0..mips).map(|at| below(info, at).map_or(0, |found| usize::try_from(found.width.saturating_mul(found.height)).unwrap_or(0).saturating_mul(4))).collect();
        let chain: usize = sizes.iter().sum();
        let data: Vec<u8> = (0u8..=250).cycle().take(chain.saturating_mul(6).saturating_add(128)).collect();
        for face in 0..6u32 {
            let mut from = chain.saturating_mul(usize::try_from(face).unwrap_or(0)).saturating_add(128);
            for (at, size) in (0u32..).zip(&sizes) {
                let to = from.saturating_add(*size);
                let read = place(&data, info, Place { face, level: at }).map(|bitmap| bitmap.bytes).ok();
                prop_assert_eq!(read.as_deref(), data.get(from..to));
                from = to;
            }
        }
        prop_assert_eq!(place(&data, info, Place { face: 6, level: 0 }).map(|_| ()), Err(Unread::Broken));
        prop_assert_eq!(place(&data, dds(edge, edge, mips), Place { face: 1, level: 0 }).map(|_| ()), Err(Unread::Broken));
    }
}

proptest! {
    #[test]
    fn a_level_is_shifted_by_the_skipped_ones(asked in any::<u32>(), level in any::<u32>()) {
        let read = MipFilter::read(dds(4, 4, 3), asked);
        let wide = u64::from(read.skip).saturating_add(u64::from(level));
        prop_assert_eq!(read.level(level), u32::try_from(wide).unwrap_or(u32::MAX));
    }
}
