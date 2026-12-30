use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::{Buffer, ComKind, Kind, Object, Private, Surface};
use crate::common::lives::{release, retain};
use crate::common::table::Table;
use crate::d3d9::declaration::Declaration;
use crate::d3d9::reset::Held;

fn buffer(device: u32, pool: u32) -> Buffer {
    Buffer { device, length: 16, usage: 0, form: 0, pool, base: Va::new(0x1000) }
}

/// 装置 `device` の作った物の一つ。`which` が種類を選ぶ。
fn made(device: u32, (which, pool): (u32, u32)) -> Kind {
    match which {
        0 => Kind::VertexBuffer(buffer(device, pool)),
        1 => Kind::IndexBuffer(buffer(device, pool)),
        _ => Kind::Declaration(Declaration::new(device, Vec::new())),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 装置の作った物は装置が持ち主で、DEFAULT の置き場かどうかが Reset の見る種類に出る。
    #[test]
    fn kinds_report_their_owner(choice in (0u32..3, 0u32..4), implicit in any::<bool>()) {
        let kind = made(9, choice);
        prop_assert_eq!(kind.owner(), Some(9));
        let held = match &kind {
            Kind::VertexBuffer(buffer) | Kind::IndexBuffer(buffer) => Held::Resource { default_pool: buffer.pool == 0 },
            Kind::Factory | Kind::Device(_) | Kind::Surface(_) | Kind::Texture(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => Held::Declaration,
        };
        prop_assert_eq!(kind.held(implicit), Some(held));
        prop_assert_eq!(Kind::Factory.owner(), None);
        prop_assert_eq!(Kind::Factory.held(implicit), None);
        let level = Kind::Surface(Surface::Level { texture: 1, level: 0, face: 0 });
        prop_assert_eq!((level.owner(), level.held(implicit)), (None, None));
    }

    /// 参照を全て返すと物は表から消え、持ち主の参照も戻る。
    #[test]
    fn releasing_the_last_reference_frees_the_object(choice in (0u32..3, 0u32..4), extra in 0u32..4) {
        let kind = made(1, choice);
        let mut objects: Table<Kind, Private> = Table::new();
        objects.insert(1, Object::new(1, None, Kind::Factory));
        objects.insert(2, Object::new(0, Some(1), kind));
        for _ in 0..=extra {
            prop_assert!(retain(&mut objects, 2).is_ok());
        }
        for left in (0..=extra).rev() {
            let released = release(&mut objects, 2).map(|(left, _)| left);
            prop_assert_eq!(released, Ok(left));
        }
        prop_assert!(!objects.contains_key(&2));
        prop_assert_eq!(objects.get(&1).map(|object| object.refs), Some(1));
    }
}

/// どのインターフェイスも、測っていないもの以外は自分の番号を持ち、資源は親の番号も持つ。
#[test]
fn identities_include_the_parents() {
    assert_eq!(ComKind::Texture.identities().map(<[_]>::len), Some(3));
    assert_eq!(ComKind::VertexBuffer.identities().map(<[_]>::len), Some(2));
    assert_eq!(ComKind::Device.identities().map(<[_]>::len), Some(1));
    assert_eq!(ComKind::StateBlock.identities(), None);
}
