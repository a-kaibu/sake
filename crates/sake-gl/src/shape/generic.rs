//! 頂点を渡すことと、汎用の頂点属性。

use sake_save::Save;

use crate::context::Context;
use crate::error::GlError;
use crate::state::{Generic, MOST_ATTRIBUTES};

/// プログラムの頂点の段が読む、頂点ごとの今の値。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Held {
    /// 汎用の属性の値。
    pub attributes: Generic,
    /// 法線 (`gl_Normal`)。
    pub normal: [f32; 3],
}

impl Context {
    /// 今の頂点ごとの値。
    pub(super) const fn held(&self) -> Held {
        Held { attributes: self.groups.current.generic, normal: self.groups.current.normal }
    }
}

impl Context {
    /// glBegin と glEnd の間なら、位置 `place` の頂点を加える。
    ///
    /// # 契約
    /// - 後: プログラムを使うなら、今の汎用の属性の値と法線を頂点が指す @test(sake::guests gl2attrib::the_default_host_matches_windows)
    pub(crate) fn give(&mut self, place: [f32; 4]) {
        let Some(drawing) = self.drawing else { return };
        let mut vertex = self.vertex(&self.batch.camera, place, drawing);
        if self.program != 0 {
            let current = self.held();
            if self.batch.generics.last() != Some(&current) {
                self.batch.generics.push(current);
            }
            // 形の頂点は 2^32 より少ないので、変換はいつも通る。
            if let Ok(at) = u32::try_from(self.batch.generics.len().saturating_sub(1)) {
                vertex.generic = at;
            }
        }
        self.batch.vertices.push(vertex);
    }

    /// glVertexAttrib。番号 0 は glVertex と同じく頂点も渡す。
    ///
    /// # 契約
    /// - 拒む: 番号が [`MOST_ATTRIBUTES`] 以上は [`GlError::InvalidValue`] @test(attributes_past_the_end_are_refused)
    /// - 後: その番号の今の値が `value` になる @test(attributes_past_the_end_are_refused)
    /// - 失敗: 何も変えない @test(attributes_past_the_end_are_refused)
    pub(crate) fn set_attribute(&mut self, index: u32, value: [f32; 4]) -> Result<(), GlError> {
        if index >= MOST_ATTRIBUTES {
            return Err(GlError::InvalidValue);
        }
        let held = self.groups.current.generic.get_mut(crate::number::index(index)).ok_or(GlError::InvalidValue)?;
        *held = value;
        if index == 0 {
            self.give(value);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use crate::context::Context;
    use crate::error::GlError;
    use crate::format::Number;

    proptest! {
        /// 番号 16 未満だけが置ける。
        #[test]
        fn attributes_past_the_end_are_refused(index in 0_u32..40, x in -2.0_f32..2.0) {
            let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 1, height: 1 });
            let before = context.groups.current.generic;
            let done = context.set_attribute(index, [x, 0.0, 0.0, 1.0]);
            prop_assert_eq!(done.is_ok(), index < 16);
            prop_assert!(done.is_ok() || done == Err(GlError::InvalidValue) && context.groups.current.generic == before);
        }
    }
}
