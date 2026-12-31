use proptest::prelude::*;

use super::{Picked, Place, group_image, ico_count, ico_image, ico_planes, mono_icon, pick};

/// 像 `images` を並べたアイコンのファイル。
fn ico(images: &[Vec<u8>]) -> Vec<u8> {
    let count = u16::try_from(images.len()).unwrap_or(0);
    let mut file = vec![0, 0, 1, 0];
    file.extend_from_slice(&count.to_le_bytes());
    let mut at = u32::try_from(images.len()).unwrap_or(0).saturating_mul(16).saturating_add(6);
    for image in images {
        let len = u32::try_from(image.len()).unwrap_or(0);
        file.extend_from_slice(&[32, 32, 2, 0, 1, 0, 1, 0]);
        file.extend_from_slice(&len.to_le_bytes());
        file.extend_from_slice(&at.to_le_bytes());
        at = at.saturating_add(len);
    }
    for image in images {
        file.extend_from_slice(image);
    }
    file
}

proptest! {
    #[test]
    fn an_index_picks_by_order_or_by_id(ids in proptest::collection::vec(proptest::option::of(1..50u16), 0..6), index in -60i32..60) {
        let picked = pick(&ids, index.cast_unsigned());
        match picked {
            Picked::Count(count) => prop_assert!(index == -1 && usize::try_from(count) == Ok(ids.len())),
            Picked::Group(at) => prop_assert!(usize::try_from(index) == Ok(at) || ids.get(at).copied().flatten().map(i32::from) == Some(index.saturating_neg())),
            Picked::Out => prop_assert!(index != -1 && usize::try_from(index).map_or(true, |at| at >= ids.len())),
        }
        prop_assert_eq!(pick(&ids, 0x8000_0000), Picked::Out);
    }

    #[test]
    fn a_group_of_one_names_its_image(id in any::<u16>(), count in any::<u16>()) {
        let mut group = vec![0, 0, 1, 0];
        group.extend_from_slice(&count.to_le_bytes());
        group.resize(18, 0);
        group.extend_from_slice(&id.to_le_bytes());
        prop_assert_eq!(group_image(&group), (count == 1).then_some(id));
    }

    #[test]
    fn a_file_counts_its_images(images in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 1..20), 0..4)) {
        let file = ico(&images);
        prop_assert_eq!(ico_count(&file).map(usize::from), Some(images.len()));
        for (at, image) in images.iter().enumerate() {
            prop_assert_eq!(ico_image(&file, at), Some(image.as_slice()));
        }
        prop_assert_eq!(ico_image(&file, images.len()), None);
        prop_assert_eq!(ico_count(&[0, 0, 2, 0, 1, 0]), Some(1));
        prop_assert_eq!(ico_count(&[0, 0, 3, 0, 1, 0]), None);
        prop_assert_eq!(ico_planes(&file), None);
    }

    #[test]
    fn resource_bytes_are_found_by_position(contents in proptest::collection::vec(any::<u8>(), 0..40), rva in 0..50u32, size in 0..50u32, base in any::<u32>()) {
        let place = Place { rva, size };
        let found = place.bytes_in(&contents);
        let fits = usize::try_from(rva.saturating_add(size)).is_ok_and(|end| end <= contents.len());
        prop_assert_eq!(found.is_some(), fits);
        prop_assert!(found.is_none_or(|bytes| u32::try_from(bytes.len()) == Ok(size)));
        prop_assert_eq!(place.loaded_at(base).wrapping_sub(rva), base);
    }

    #[test]
    fn a_mono_image_is_read_top_down(and in proptest::collection::vec(any::<u8>(), 128), xor in proptest::collection::vec(any::<u8>(), 128)) {
        let mut dib = vec![40, 0, 0, 0, 32, 0, 0, 0, 64, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0];
        dib.resize(40, 0);
        dib.extend_from_slice(&[0, 0, 0, 0, 255, 255, 255, 0]);
        dib.extend_from_slice(&xor);
        dib.extend_from_slice(&and);
        let planes = mono_icon(&dib);
        prop_assert!(planes.is_some());
        if let Some(planes) = planes {
            prop_assert_eq!(planes.and.get(..4), and.get(124..128));
            prop_assert_eq!(planes.xor.len(), 128);
            prop_assert_eq!(planes.clone().into_pair(), [planes.and, planes.xor]);
        }
        let file = ico(&[dib.clone(), dib.clone()]);
        prop_assert_eq!(ico_planes(&file), mono_icon(&dib));
        dib.truncate(300);
        prop_assert_eq!(mono_icon(&dib), None);
    }
}
