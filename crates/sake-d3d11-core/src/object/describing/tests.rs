use proptest::collection::vec;
use proptest::prelude::{prop_assert, prop_assert_eq, proptest};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Described, blend_desc, blend_desc1, blend_desc10, blend_desc101, depth_desc, raster_desc, raster_desc1, raster_desc2, sampler_desc};
use crate::lives::Objects;
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::parts::State;
use crate::object::testing::{OUT, THIS, memory, table, words};
use crate::states::{Class, described10, described101};

type Handler = fn(Described<'_>, (ComObject, Va)) -> Result<Answer, Halt>;

/// `class` の状態 `desc` を一つ持つ表に `handler` を呼び、書かれた語を返す。
fn asked(handler: Handler, class: Class, desc: &[u32]) -> Result<Vec<u32>, Halt> {
    let mut placed = Objects::default();
    let device = placed.place(Kind::Output, Vec::new(), Vec::new()).expect("装置の代わり");
    let objects = table(Kind::Child(Child::State(State { class, device, desc: desc.to_vec() })));
    let mut memory = memory(0);
    handler(Described { objects: &objects, guest: Guest::sole(&mut memory) }, (ComObject(THIS), Va::new(OUT)))?;
    Ok(words(&memory))
}

proptest! {
    /// 版の古い説明は新しい説明のはじめの語で、版の無いものは全部を書く。
    #[test]
    fn older_versions_are_prefixes(desc in vec(0u32..0x100, 13)) {
        prop_assert_eq!(asked(depth_desc, Class::Depth, &desc), Ok(desc.clone()));
        prop_assert_eq!(asked(sampler_desc, Class::Sampler, &desc), Ok(desc.clone()));
        prop_assert_eq!(asked(blend_desc1, Class::Blend, &desc), Ok(desc.clone()));
        let prefix = |most: usize| desc.iter().copied().take(most).collect::<Vec<_>>();
        prop_assert_eq!(asked(raster_desc, Class::Raster, &desc), Ok(prefix(10)));
        prop_assert_eq!(asked(raster_desc1, Class::Raster, &desc), Ok(prefix(11)));
        prop_assert_eq!(asked(raster_desc2, Class::Raster, &desc), Ok(prefix(12)));
    }

    /// 混ぜ方の三つの版は、同じ説明からそれぞれの並びを書く。
    #[test]
    fn each_blend_version_writes_its_own_layout(desc in vec(0u32..0x100, 82)) {
        prop_assert_eq!(asked(blend_desc, Class::Blend, &desc), Ok(described101(&desc)));
        prop_assert_eq!(asked(blend_desc101, Class::Blend, &desc), Ok(described101(&desc)));
        prop_assert_eq!(asked(blend_desc10, Class::Blend, &desc), Ok(described10(&desc).to_vec()));
    }

    /// 違う種類の状態は、どの関数も扱わない。
    #[test]
    fn a_state_of_another_class_is_refused(desc in vec(0u32..0x100, 82)) {
        prop_assert!(asked(blend_desc, Class::Depth, &desc).is_err());
        prop_assert!(asked(depth_desc, Class::Raster, &desc).is_err());
        prop_assert!(asked(raster_desc2, Class::Sampler, &desc).is_err());
        prop_assert!(asked(sampler_desc, Class::Blend, &desc).is_err());
    }
}
