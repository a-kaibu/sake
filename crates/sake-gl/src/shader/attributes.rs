//! 頂点属性の場所 (glBindAttribLocation)。

use sake_glsl::Active;
use sake_ordered::BTreeMap;

use super::{Object, Program, Shaders};
use crate::error::GlError;
use crate::state::MOST_ATTRIBUTES;

/// `from` 以上で、`taken` を避けて `width` 個の場所が続く一番小さい場所。
fn free(taken: &[core::ops::Range<u32>], width: u32, from: u32) -> Option<u32> {
    let mut start = from;
    while start.saturating_add(width) <= MOST_ATTRIBUTES {
        let mut clear = true;
        for used in taken {
            clear &= start.saturating_add(width) <= used.start || start >= used.end;
        }
        if clear {
            return Some(start);
        }
        start = start.saturating_add(1);
    }
    None
}

/// 頂点の入力 `names` の属性の場所。組み込みの入力は場所が無い。行列は列の数だけ同じ名前が並び、続きの場所を使う。`bindings`
/// で決めた名前はその場所から。他は列の多い順 (同じなら並びの順) に、空きが続く一番小さい場所。`gl_Vertex` を使う段
/// (`positioned`) では 0 を飛ばす。決めた場所どうしは重なってよい。場所が足りなければ無い (guest/gl2matattr.golden)。
///
/// # 契約
/// - 後: 決めた名前はその場所からの続き、他は決めた場所と重ならない別々の場所 @test(free_names_get_different_places)
pub(super) fn located(names: &[Vec<u8>], bindings: &BTreeMap<Vec<u8>, u32>, positioned: bool, active: Option<&Active>) -> Option<Vec<Option<u32>>> {
    // 組み込みの入力と、有効でない属性は場所が無い。
    let builtin = |name: &[u8]| name.starts_with(b"gl_") || active.is_some_and(|active| !active.attributes.iter().any(|listed| listed.name == name));
    let mut groups: Vec<(&[u8], u32)> = Vec::new();
    for name in names {
        match groups.last_mut() {
            Some((last, width)) if *last == name.as_slice() => *width = width.saturating_add(1),
            Some(_) | None => groups.push((name, 1)),
        }
    }
    let mut taken = Vec::new();
    let mut first = vec![None; groups.len()];
    for (&(name, width), place) in groups.iter().zip(&mut first) {
        if !builtin(name)
            && let Some(&bound) = bindings.get(name)
        {
            if bound.saturating_add(width) > MOST_ATTRIBUTES {
                return None;
            }
            taken.push(bound..bound.saturating_add(width));
            *place = Some(bound);
        }
    }
    // 行列は最大 4 列なので、列の多い順に場所を配る。
    for columns in [4, 3, 2, 1] {
        for (&(name, width), place) in groups.iter().zip(&mut first) {
            if width != columns || builtin(name) || place.is_some() {
                continue;
            }
            let start = free(&taken, width, u32::from(positioned))?;
            taken.push(start..start.saturating_add(width));
            *place = Some(start);
        }
    }
    Some(groups.iter().zip(first).flat_map(|(&(_, width), start)| (0..width).map(move |column| start.map(|start| start.saturating_add(column)))).collect())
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
        /// 決めた名前はその場所からの続きで、他は決めた場所を避けた別々の場所。
        #[test]
        fn free_names_get_different_places(widths in proptest::collection::vec(1_usize..5, 0..8), bound in proptest::collection::vec((0_usize..8, 0_u32..16), 0..4), positioned in any::<bool>()) {
            let names: Vec<Vec<u8>> = core::iter::once(b"gl_Vertex".to_vec()).chain(widths.iter().enumerate().flat_map(|(at, &width)| core::iter::repeat_n(format!("a{at}").into_bytes(), width))).collect();
            let bindings: BTreeMap<Vec<u8>, u32> = bound.into_iter().map(|(at, place)| (format!("a{at}").into_bytes(), place)).collect();
            if let Some(made) = located(&names, &bindings, positioned, None) {
                prop_assert_eq!(made.len(), names.len());
                prop_assert_eq!(made.first(), Some(&None));
                let held: Vec<u32> = (0..widths.len()).filter_map(|at| bindings.get(format!("a{at}").as_bytes()).map(|&start| (start, widths[at]))).flat_map(|(start, width)| start..start.saturating_add(u32::try_from(width).unwrap())).collect();
                let mut unbound = Vec::new();
                let mut rest = &made[1..];
                for (at, &width) in widths.iter().enumerate() {
                    let (places, after) = rest.split_at(width);
                    rest = after;
                    let start = places[0].unwrap();
                    for (column, place) in places.iter().enumerate() {
                        let place = place.unwrap();
                        prop_assert_eq!(place, start.saturating_add(u32::try_from(column).unwrap()));
                        prop_assert!(place < 16);
                        if !bindings.contains_key(format!("a{at}").as_bytes()) {
                            prop_assert!(!unbound.contains(&place) && !held.contains(&place));
                            prop_assert!(!positioned || place > 0);
                            unbound.push(place);
                        }
                    }
                    if let Some(&bound) = bindings.get(format!("a{at}").as_bytes()) {
                        prop_assert_eq!(start, bound);
                    }
                }
            }
        }
    }
}
