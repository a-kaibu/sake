//! プログラムのリンク。

use std::rc::Rc;

use sake_glsl::{Refused, Stage, link, link_alone, read};
use sake_ordered::BTreeMap;

use super::{Object, Pair, Shaders, Stages, VERTEX_SHADER, attributes};
use crate::error::GlError;

impl Shaders {
    /// 付けたシェーダーを組にする。できなければ無い。
    fn stages(&self, attached: &[u32], bindings: &BTreeMap<Vec<u8>, u32>) -> Option<Stages> {
        let (mut vertex, mut fragment) = (None, None);
        for name in attached {
            let Some(Object::Shader(shader)) = self.objects.get(name) else { return None };
            let held = if shader.word == VERTEX_SHADER { &mut vertex } else { &mut fragment };
            if held.is_some() {
                return None;
            }
            *held = Some(shader.compiled.as_deref()?);
        }
        let (pair, linked) = match (vertex, fragment) {
            (Some(vertex), Some(fragment)) => (Pair::Both, link(&read(Stage::Vertex, vertex).ok()?, &read(Stage::Fragment, fragment).ok()?).ok()?),
            (Some(vertex), None) => (Pair::Alone, link_alone(&read(Stage::Vertex, vertex).ok()?).ok()?),
            (None, Some(fragment)) => (Pair::Alone, link_alone(&read(Stage::Fragment, fragment).ok()?).ok()?),
            (None, None) => return Some(Stages::default()),
        };
        match linked.build() {
            Ok(built) => {
                let count = built.uniforms.iter().fold(0_usize, |sum, uniform| sum.saturating_add(uniform.registers()));
                let locations = attributes::located(&built.attributes, bindings, built.positioned, built.active.as_ref())?;
                Some(Stages { built: Some(Rc::new(built)), pair, values: vec![[0; 4]; count], locations })
            }
            Err(Refused::Directive | Refused::Version | Refused::Syntax | Refused::Name | Refused::Type | Refused::Mismatch | Refused::Translation | Refused::Unassigned | Refused::Invalid) => Some(Stages::default()),
        }
    }

    /// リンクする (glLinkProgram)。
    pub(crate) fn link_up(&mut self, name: u32) -> Result<(), GlError> {
        let program = self.program(name)?;
        let (attached, bindings) = (program.attached.clone(), program.bindings.clone());
        let linked = self.stages(&attached, &bindings);
        self.program(name)?.linked = linked;
        Ok(())
    }
}
