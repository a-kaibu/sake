use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_geom::Size;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Number};
use sake_winapi::guest::{Guest, Va};

use super::{Desired, Header, Icons, Made, Plane, View, create_icon_from_resource, create_icon_from_resource_ex, header, made};
use crate::icon::plane_len;

proptest! {
    #[test]
    fn headers_name_their_planes(side in 1u32..=256, at in 0usize..5) {
        let bits = [1u16, 4, 8, 24, 32][at];
        let mut head = [0u8; 40];
        head[0] = 40;
        head[4..8].copy_from_slice(&side.to_le_bytes());
        head[8..12].copy_from_slice(&side.saturating_mul(2).to_le_bytes());
        head[12] = 1;
        head[14..16].copy_from_slice(&bits.to_le_bytes());
        let read = header(&head);
        prop_assert_eq!(read, Ok(Some(Header { side, bits })));
        let needed = Header { side, bits }.needed();
        prop_assert!(needed > 40);
        head[0] = 41;
        prop_assert_eq!(header(&head), Ok(None));
    }

    #[test]
    fn created_icons_have_the_asked_size(side in 1u32..=48, at in 0usize..5, width in 0u32..=64, height in 0u32..=64, seed in any::<u8>()) {
        let bits = [1u16, 4, 8, 24, 32][at];
        let header = Header { side, bits };
        let dib: Vec<u8> = (0..header.needed()).map(|i| u8::try_from(i % 251).map_or(0, |byte| byte.wrapping_mul(seed))).collect();
        let size = (if width == 0 { 32 } else { width }, if height == 0 { 32 } else { height });
        let made = made(&dib, header, Desired(Size { width, height }), false);
        let made = made.map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        prop_assert_eq!(made.size, size);
        prop_assert_eq!(made.and.len(), plane_len(Size { width: size.0, height: size.1 }));
        let pixels = usize::try_from(size.0.saturating_mul(size.1))?;
        match made.xor {
            Plane::Mono(plane) => prop_assert_eq!((bits, plane.len()), (1, made.and.len())),
            Plane::Color(colors) => prop_assert_eq!(colors.len(), pixels),
            Plane::Alpha(colors) => prop_assert_eq!((bits, colors.len()), (32, pixels)),
        }
    }

    /// ハンドルになるのは、受ける版の、欠けていない像だけ。
    #[test]
    fn only_whole_images_become_handles(cut in 0u32..200, version in prop_oneof![Just(0x0003_0000u32), Just(0x0001_0000)], extended in any::<bool>()) {
        const AT: u32 = 0x1000;
        // 16x16 の白黒のアイコン: 見出し 40、色の表 8、面 64 ずつ。
        let whole = 40 + 8 + 64 + 64u32;
        let mut memory: BTreeMap<u32, u8> = (AT..).take(200).map(|at| (at, 0)).collect();
        for (offset, byte) in [(0u32, 40u8), (4, 16), (8, 32), (12, 1), (14, 1)] {
            memory.insert(AT.saturating_add(offset), byte);
        }
        let mut kept = Vec::new();
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let view = View { icons: &mut kept, guest: Guest::new(&mut memory, process) };
        let answer = if extended {
            create_icon_from_resource_ex(view, (Va::new(AT), Number(cut), Number(1), Number(version), Number(0), Number(0), Flags(0)))
        } else {
            create_icon_from_resource(view, (Va::new(AT), Number(cut), Number(1), Number(version)))
        };
        let made = cut >= whole && version == 0x0003_0000;
        prop_assert_eq!(answer.map(|answer| answer.value != 0), Ok(made));
        prop_assert_eq!(kept.len(), usize::from(made));
    }
}

impl Icons for Vec<(bool, Made)> {
    fn keep(&mut self, icon: bool, made: Made) -> Option<u32> {
        self.push((icon, made));
        u32::try_from(self.len()).ok()
    }
}
