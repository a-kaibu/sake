//! 頂点属性の場所 (glBindAttribLocation)。

use sake_glsl::Active;
use sake_ordered::BTreeMap;

use super::{Object, Program, Shaders};
use crate::error::GlError;
use crate::state::MOST_ATTRIBUTES;

/// 頂点の入力 `names` の属性の場所。組み込みの入力は場所が無い。`bindings` で決めた名前はその場所で、他は使っていない一番小さい
/// 場所。`gl_Vertex` を使う段 (`positioned`) では 0 を飛ばす。場所が足りなければ無い。
///
/// # 契約
/// - 後: 決めた名前はその場所、他は決めた場所と重ならない別々の場所 @test(free_names_get_different_places)
pub(super) fn located(names: &[Vec<u8>], bindings: &BTreeMap<Vec<u8>, u32>, positioned: bool, active: Option<&Active>) -> Option<Vec<Option<u32>>> {
    // 組み込みの入力と、有効でない属性は場所が無い。
    let builtin = |name: &[u8]| name.starts_with(b"gl_") || active.is_some_and(|active| !active.attributes.iter().any(|listed| listed.name == name));
    let mut taken = Vec::new();
    for name in names {
        if !builtin(name)
            && let Some(&bound) = bindings.get(name)
        {
            taken.push(bound);
        }
    }
    let mut free = u32::from(positioned);
    let mut made = Vec::new();
    for name in names {
        if builtin(name) {
            made.push(None);
            continue;
        }
        if let Some(bound) = bindings.get(name) {
            made.push(Some(*bound));
            continue;
        }
        while taken.contains(&free) {
            free = free.saturating_add(1);
        }
        if free >= MOST_ATTRIBUTES {
            return None;
        }
        taken.push(free);
        made.push(Some(free));
    }
    Some(made)
}

impl Shaders {
    /// プログラム `name` の属性の場所。
    pub(crate) fn locations(&self, name: u32) -> &[Option<u32>] {
        match self.objects.get(&name) {
            Some(Object::Program(Program { linked: Some(linked), .. })) => &linked.locations,
            Some(Object::Program(_) | Object::Shader(_)) | None => &[],
        }
    }

    /// 属性 `attribute` の場所を決める (glBindAttribLocation)。
    pub(crate) fn bind_attribute(&mut self, program: u32, index: u32, attribute: &[u8]) -> Result<(), GlError> {
        if index >= MOST_ATTRIBUTES {
            return Err(GlError::InvalidValue);
        }
        let program = self.program(program)?;
        if attribute.starts_with(b"gl_") {
            return Err(GlError::InvalidOperation);
        }
        program.bindings.insert(attribute.to_vec(), index);
        Ok(())
    }

    /// 属性 `attribute` の場所 (glGetAttribLocation)。無い名前と組み込みの名前は `None`。リンクしていなければ誤り。
    pub(crate) fn attribute_location(&mut self, program: u32, attribute: &[u8]) -> Result<Option<u32>, GlError> {
        let linked = self.program(program)?.linked.as_ref().ok_or(GlError::InvalidOperation)?;
        let Some(built) = linked.built.as_deref() else { return Ok(None) };
        Ok(built.attributes.iter().zip(&linked.locations).find(|(name, _)| name.as_slice() == attribute).and_then(|(_, location)| *location))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_ordered::BTreeMap;

    use super::located;

    proptest! {
        /// 決めた名前はその場所で、他は決めた場所を避けた別々の場所。
        #[test]
        fn free_names_get_different_places(count in 0_usize..20, bound in proptest::collection::vec((0_usize..20, 0_u32..16), 0..4), positioned in any::<bool>()) {
            let names: Vec<Vec<u8>> = core::iter::once(b"gl_Vertex".to_vec()).chain((0..count).map(|at| format!("a{at}").into_bytes())).collect();
            let bindings: BTreeMap<Vec<u8>, u32> = bound.into_iter().map(|(at, place)| (format!("a{at}").into_bytes(), place)).collect();
            if let Some(made) = located(&names, &bindings, positioned, None) {
                prop_assert_eq!(made.len(), names.len());
                prop_assert_eq!(made.first(), Some(&None));
                let mut unbound = Vec::new();
                for (name, place) in names.iter().zip(&made).skip(1) {
                    let place = place.unwrap();
                    prop_assert!(place < 16);
                    if let Some(&held) = bindings.get(name) {
                        prop_assert_eq!(place, held);
                    } else {
                        prop_assert!(!unbound.contains(&place) && !names.iter().any(|other| bindings.get(other) == Some(&place)));
                        prop_assert!(!positioned || place > 0);
                        unbound.push(place);
                    }
                }
            }
        }
    }
}
