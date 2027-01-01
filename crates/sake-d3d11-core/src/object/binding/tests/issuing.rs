//! 命令を出す方法の性質の試験。

use sake_winapi::args::{ComObject, DataLength, DxgiFormat, Index, Number, Offset, SingleBits};

use super::*;
use crate::describe::plane;
use crate::object::commands::Command;

/// 一度の頼みの命令。
fn commands(told: Result<Step<Rebinding, Dropped>, sake_winapi::step::Halt>) -> Vec<Command> {
    match told {
        Ok(Step::Ask(Rebinding { commands, .. }, _)) => commands,
        Ok(Step::Done(_)) | Err(_) => Vec::new(),
    }
}

/// 形 `format`・旗 `bind` の 16x16 の面の、種類 `role` の見え方を面 [`BOUND`] に持つ世界。
fn seen(role: Role, format: u32, bind: u32) -> (World, Id) {
    let mut world = World::new();
    let described: Resource<()> = plane([16, 16, 1, 1, format, 1, 0, 0, bind, 0, 0]).expect("面");
    let made = described.holding(Memory::Host(Contents::default()));
    let resource = world.place(Kind::Child(Child::Resource(Box::new(made))), OTHER);
    let holds: Resource<()> = plane([16, 16, 1, 1, format, 1, 0, 0, bind, 0, 0]).expect("面");
    let view = check(role, resource, &holds, None).expect("全体の見え方");
    world.place(Kind::Child(Child::View(view)), BOUND);
    (world, resource)
}

/// 面 [`BOUND`] と [`OTHER`] に、同じ大きさのバッファを持つ世界。
fn two_buffers() -> (World, Id, Id) {
    let mut world = World::new();
    let first = world.buffer(BOUND, 1, 0);
    let second = world.buffer(OTHER, 1, 0);
    (world, first, second)
}

proptest! {
    #[test]
    fn a_draw_carries_the_state(count in any::<u32>(), first in any::<u32>(), slot in 0u32..16) {
        let mut world = World::new();
        let sampler = world.sampler(BOUND);
        let mut bytes = memory(BOUND);
        prop_assert!(SetSamplers::<Pixel>::start(world.view(&mut bytes), one(slot)).is_ok());
        let made = commands(Draw::start(world.view(&mut bytes), (ComObject(CONTEXT), DataLength(count), Index(first))));
        let carried = matches!(made.as_slice(), [Command::Draw { pipeline, count: asked, .. }] if *asked == count && pipeline.all().contains(&sampler));
        prop_assert!(carried);
        let listed = commands(DrawIndexedInstanced::start(world.view(&mut bytes), (ComObject(CONTEXT), DataLength(count), Number(2), Index(first), Offset(u32::MAX), Index(3))));
        prop_assert_eq!(listed.len(), 1);
        let plain = commands(DrawIndexed::start(world.view(&mut bytes), (ComObject(CONTEXT), DataLength(count), Index(first), Offset(0))));
        let repeated = commands(DrawInstanced::start(world.view(&mut bytes), (ComObject(CONTEXT), DataLength(count), Number(2), Index(first), Index(0))));
        let computed = commands(Dispatch::start(world.view(&mut bytes), (ComObject(CONTEXT), Number(count), Number(1), Number(1))));
        prop_assert_eq!((plain.len(), repeated.len(), computed.len()), (1, 1, 1));
    }

    #[test]
    fn an_indirect_command_names_its_buffer(offset in any::<u32>()) {
        let (mut world, first, _) = two_buffers();
        let mut bytes = memory(0);
        let args = (ComObject(CONTEXT), ComObject(BOUND), Index(offset));
        for made in [
            commands(DrawInstancedIndirect::start(world.view(&mut bytes), args)),
            commands(DrawIndexedInstancedIndirect::start(world.view(&mut bytes), args)),
            commands(DispatchIndirect::start(world.view(&mut bytes), args)),
        ] {
            let named = made.len() == 1 && made.iter().all(|command| command.objects().contains(&first));
            prop_assert!(named);
        }
        let refused = CopyStructureCount::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), Index(offset), ComObject(OTHER)));
        prop_assert!(refused.is_err());
    }

    #[test]
    fn a_copy_covers_the_source(x in 0u32..4, flags in any::<u32>()) {
        let (mut world, first, second) = two_buffers();
        let mut bytes = memory(0);
        let whole = commands(CopyResource::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), ComObject(OTHER))));
        let copied = matches!(whole.as_slice(), [Command::Copy { to, from, .. }] if *to == first && *from == second);
        prop_assert!(copied);
        let itself = commands(CopyResource::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), ComObject(BOUND))));
        prop_assert!(itself.is_empty());
        let beyond = CopySubresourceRegion::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), Index(0), Number(x.saturating_add(1)), Number(0), Number(0), ComObject(OTHER), Index(0), Va::new(0)));
        prop_assert!(beyond.is_err());
        let flagged = CopySubresourceRegion1::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), Index(0), Number(0), Number(0), Number(0), ComObject(OTHER), Index(0), Va::new(0), Flags(flags)));
        prop_assert!(flagged.is_ok());
    }

    #[test]
    fn an_update_carries_the_guest_bytes(value in any::<u8>()) {
        let mut world = World::new();
        world.buffer(BOUND, 1, 0);
        let mut bytes = memory(0);
        for at in 0..256u32 {
            bytes.insert(OUT.saturating_add(at), value);
        }
        let args = (ComObject(CONTEXT), ComObject(BOUND), Index(0), Va::new(0), Va::new(OUT), DataLength(0), DataLength(0));
        let made = commands(UpdateSubresource::start(world.view(&mut bytes), args));
        let carried = matches!(made.as_slice(), [Command::Write { bytes, .. }] if *bytes == vec![value; 256]);
        prop_assert!(carried);
        let (this, target, sub, corners, data, row, slice) = args;
        let unknown = UpdateSubresource1::start(world.view(&mut bytes), (this, target, sub, corners, data, row, slice, Flags(0x100)));
        prop_assert!(commands(unknown).is_empty());
    }

    #[test]
    fn rows_are_packed(stride in 4u32..16, high in 1u32..4) {
        let mut bytes = memory(0);
        let mut guest = Guest::sole(&mut bytes);
        let rows = Rows { at: Va::new(OUT), row: DataLength(stride), slice: DataLength(0) };
        let unit = plane([4, 4, 1, 1, 28, 1, 0, 0, 0, 0, 0]).map_err(|_| TestCaseError::fail("面"))?.unit;
        let packed = gather(&mut guest, unit, [1, high, 1], rows);
        let length = usize::try_from(high.saturating_mul(4)).map_err(|_| TestCaseError::fail("長さ"))?;
        prop_assert_eq!(packed, Ok(vec![0xAA; length]));
    }

    #[test]
    fn a_null_box_is_the_whole_level(width in 1u32..64) {
        let mut bytes = memory(0);
        let mut guest = Guest::sole(&mut bytes);
        prop_assert_eq!(read_box(&mut guest, Va::new(0), [width, 1, 1]), Ok(Some(([0; 3], [width, 1, 1]))));
    }

    #[test]
    fn a_resource_is_not_resolved_into_a_buffer(format in any::<u32>()) {
        let (mut world, ..) = two_buffers();
        let mut bytes = memory(0);
        let args = (ComObject(CONTEXT), ComObject(BOUND), Index(0), ComObject(OTHER), Index(0), DxgiFormat(format));
        prop_assert!(commands(ResolveSubresource::start(world.view(&mut bytes), args)).is_empty());
    }

    #[test]
    fn a_null_view_makes_no_levels(at in 1u32..0x800) {
        let mut world = World::new();
        let mut bytes = memory(0);
        prop_assert!(commands(GenerateMips::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(0)))).is_empty());
        prop_assert!(GenerateMips::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(at))).is_err());
    }

    #[test]
    fn a_clear_paints_every_seen_pixel(stencil in any::<u32>(), color in any::<u32>()) {
        let (mut world, resource) = seen(Role::Target, 28, 0x28);
        let mut bytes = memory(0);
        for at in 0..16u32 {
            bytes.insert(OUT.saturating_add(at), color.to_le_bytes().first().copied().unwrap_or_default());
        }
        let args = (ComObject(CONTEXT), ComObject(BOUND), Va::new(OUT));
        let painted = commands(ClearRenderTargetView::start(world.view(&mut bytes), args));
        let filled = matches!(painted.as_slice(), [Command::Fill { resource: at, sheets, pixel, .. }] if *at == resource && pixel.len() == 4 && sheets.len() == 1);
        prop_assert!(filled);
        let (this, view, values) = args;
        let cut = commands(ClearView::start(world.view(&mut bytes), (this, view, values, Va::new(0), Number(0))));
        prop_assert_eq!(cut.len(), 1);
        prop_assert!(ClearRenderTargetView::start(world.view(&mut bytes), (this, view, Va::new(0))).is_err());
        prop_assert!(ClearUnorderedAccessViewUint::start(world.view(&mut bytes), args).is_err());
        prop_assert!(ClearUnorderedAccessViewFloat::start(world.view(&mut bytes), args).is_err());
        let (mut world, _) = seen(Role::Depth, 40, 0x40);
        let deep = commands(ClearDepthStencilView::start(world.view(&mut bytes), (this, view, Flags(1), SingleBits(0), Number(stencil))));
        prop_assert_eq!(deep.len(), 1);
        let outside = commands(ClearDepthStencilView::start(world.view(&mut bytes), (this, view, Flags(1), SingleBits(2.0f32.to_bits()), Number(stencil))));
        prop_assert!(outside.is_empty());
    }
}
