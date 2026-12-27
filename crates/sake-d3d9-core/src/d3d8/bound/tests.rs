//! 装置に物を据える方法を、装置一つの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;

use super::*;
use crate::common::lives::Freed;
use crate::common::table::Object;
use crate::d3d8::fixed::tests::{AT, DEVICE, Thing, World};
use crate::d3d8::held::{get_indices, get_stream_source};

/// テクスチャの番地。
pub(crate) const TEXTURE: ComObject = ComObject(20);
/// 頂点バッファの番地。
pub(crate) const VERTICES: ComObject = ComObject(21);
/// 番号のバッファの番地。
pub(crate) const INDICES: ComObject = ComObject(22);

impl Bindable for Thing {
    fn binding(&self) -> Binding {
        match self {
            Thing::Held(binding) => *binding,
            Thing::Device(_) | Thing::Surface(_) | Thing::Other => Binding::Other,
        }
    }
}

/// 装置と、参照の無いテクスチャとバッファの世界。
pub(crate) fn world() -> World {
    let mut world = World::new();
    for (at, binding) in [(TEXTURE, Binding::Texture), (VERTICES, Binding::Vertices), (INDICES, Binding::Indices)] {
        world.objects.insert(at.0, Object::new(0, None, Thing::Held(binding)));
    }
    world
}

/// 資源の方法の借りる形。
pub(crate) fn lent(world: &mut World) -> Resourcing<'_, Thing> {
    let lent = world.lent();
    Resourcing { objects: lent.objects, guest: lent.guest }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_dropped_object_is_handed_back(stage in 0u32..8) {
        let mut world = world();
        let (answer, freed) = SetTexture::run(lent(&mut world), (DEVICE, Index(stage), TEXTURE)).expect("据える");
        prop_assert_eq!(answer, D3D_OK);
        prop_assert!(freed.is_empty());
        prop_assert_eq!(world.objects.get(&TEXTURE.0).map(|object| object.pins), Some(1));
        let (_, freed) = SetTexture::run(lent(&mut world), (DEVICE, Index(stage), ComObject(0))).expect("外す");
        prop_assert_eq!(freed.into_order(), vec![Freed::Object(TEXTURE.0)]);
        prop_assert!(!world.objects.contains_key(&TEXTURE.0));
    }

    #[test]
    fn a_value_holds_and_lets_go(stage in 0u32..8) {
        let mut world = world();
        let key = Key::Texture(stage);
        let kept = set_value(&mut world.objects, DEVICE, key, vec![TEXTURE.0]).map(|freed| freed.is_empty());
        prop_assert_eq!(kept, Ok(true));
        let freed = release_values(&mut world.objects, [(key, vec![TEXTURE.0])]).map(Cleanup::into_order);
        prop_assert_eq!(freed, Ok(vec![Freed::Object(TEXTURE.0)]));
    }

    #[test]
    fn only_the_right_kind_is_bound(stage in 8u32..100) {
        let mut world = world();
        let refusal = Err(refused(D3d8Case::NotDirect3dObject));
        prop_assert_eq!(SetTexture::run(lent(&mut world), (DEVICE, Index(0), VERTICES)), refusal.clone());
        prop_assert_eq!(SetStreamSource::run(lent(&mut world), (DEVICE, Index(0), INDICES, DataLength(4))), refusal.clone());
        prop_assert_eq!(SetIndices::run(lent(&mut world), (DEVICE, TEXTURE, Index(0))), refusal);
        prop_assert_eq!(SetTexture::run(lent(&mut world), (DEVICE, Index(stage), TEXTURE)), Err(refused(D3d8Case::StateNumber)));
    }

    #[test]
    fn a_null_keeps_the_stride(stride in any::<u32>(), base in any::<u32>()) {
        let mut world = world();
        prop_assert!(SetStreamSource::run(lent(&mut world), (DEVICE, Index(0), VERTICES, DataLength(stride))).is_ok());
        prop_assert!(SetStreamSource::run(lent(&mut world), (DEVICE, Index(0), ComObject(0), DataLength(0))).is_ok());
        prop_assert!(get_stream_source(lent(&mut world), (DEVICE, Index(0), Va::new(AT), Va::new(AT.wrapping_add(4)))).is_ok());
        let written: [u32; 2] = world.read(AT);
        prop_assert_eq!(written, [0, stride]);
        prop_assert!(SetIndices::run(lent(&mut world), (DEVICE, INDICES, Index(base))).is_ok());
        prop_assert!(SetIndices::run(lent(&mut world), (DEVICE, ComObject(0), Index(0))).is_ok());
        prop_assert!(get_indices(lent(&mut world), (DEVICE, Va::new(AT), Va::new(AT.wrapping_add(4)))).is_ok());
        let written: [u32; 2] = world.read(AT);
        prop_assert_eq!(written, [0, base]);
    }
}
