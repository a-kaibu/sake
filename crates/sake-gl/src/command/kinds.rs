//! 呼び出しの作り方と分け方。

use crate::framebuffer::COLOR;
use super::*;

impl Command {
    /// 単位の語 `unit` の座標を `values` (横から順。足りない成分は (0, 0, 0, 1) のもの) にする呼び出し。
    ///
    /// # 契約
    /// - 後: [`Command::MultiTexCoord`] @test(sake-gl command::tests::missing_coords_are_filled)
    #[must_use]
    pub fn multi_tex_coord(unit: u32, values: &[f32]) -> Command {
        let mut coords = FIRST_COORDS;
        for (to, from) in coords.iter_mut().zip(values) {
            *to = *from;
        }
        Command::MultiTexCoord(unit, coords)
    }

    /// 番号 `index` の属性を `values` (横から順。足りない成分は (0, 0, 0, 1) のもの) にする呼び出し。
    ///
    /// # 契約
    /// - 後: [`Command::VertexAttrib`] @test(sake-gl command::tests::missing_attribute_parts_are_filled)
    #[must_use]
    pub fn vertex_attribute(index: u32, values: &[f32]) -> Command {
        let mut held = FIRST_COORDS;
        for (to, from) in held.iter_mut().zip(values) {
            *to = *from;
        }
        Command::VertexAttrib(index, held)
    }

    /// 2.x で足された呼び出し (GL_ADD の合わせ方と、GL_COLOR_ATTACHMENT0 の面) か。
    ///
    /// # 契約
    /// - 後: glTexEnv の合わせ方を GL_ADD にするものと、面に GL_COLOR_ATTACHMENT0 を選ぶものだけ真 @test(sake-gl command::tests::missing_coords_are_filled)
    #[must_use]
    pub const fn is_modern(&self) -> bool {
        matches!(self, Command::TexEnv(_, name, value) if adds(*name, value)) || matches!(self, Command::DrawBuffer(COLOR) | Command::ReadBuffer(COLOR) | Command::Enable(0x8643, _))
    }

    /// 値の数を決めるときに分かる誤り。リストは、この呼び出しの代わりに、いつでも同じ誤りになる呼び出しを取っておく。
    #[must_use]
    pub(crate) fn sizing_error(&self) -> Option<GlError> {
        if let Command::Begin(primitive) = *self {
            return Primitive::new(primitive).is_none().then_some(GlError::InvalidEnum);
        }
        let (shape, given) = if let Command::Light(_, name, value) = *self {
            (Shape::of_light(name), value)
        } else if let Command::LightModel(name, value) = *self {
            (Shape::of_scene(name), value)
        } else if let Command::Fog(name, value) = *self {
            (Shape::of_fog(name), value)
        } else if let Command::TexParameter(_, name, value) = *self {
            (Shape::of_texture(name), value)
        } else if let Command::TexEnv(_, name, value) = *self {
            (Shape::of_env(name), value)
        } else if let Command::TexGen(_, name, value) = *self {
            (Shape::of_gen(name), value)
        } else {
            return None;
        };
        let many = matches!(shape, Shape::Color | Shape::Three | Shape::Four);
        (shape == Shape::Unknown || many && matches!(given, Given::One(_))).then_some(GlError::InvalidEnum)
    }

    /// glBegin と glEnd の間で呼べるか。
    ///
    /// # 契約
    /// - 後: 頂点を渡すもの、今の値と材質を変えるもの、glFlush、glFinish だけが真 @test(only_vertex_values_change_between_begin_and_end)
    #[must_use]
    pub const fn inside(&self) -> bool {
        matches!(self, Command::Vertex(_) | Command::Flush | Command::Color(_) | Command::TexCoord(_) | Command::VertexAttrib(..) | Command::MultiTexCoord(..) | Command::Normal(_) | Command::Index(_) | Command::Edge(_) | Command::Material(..))
    }

    /// 頂点とその値を渡す呼び出しか。他の呼び出しは、描いた後の今の色を往復させる。
    ///
    /// # 契約
    /// - 後: glBegin・glVertex と頂点の値を置くものだけが真 @test(sake::guests glfeedback::the_default_host_matches_windows)
    pub(crate) const fn gives_vertices(&self) -> bool {
        matches!(self, Command::Begin(_) | Command::Vertex(_) | Command::Color(_) | Command::TexCoord(_) | Command::VertexAttrib(..) | Command::MultiTexCoord(..) | Command::Normal(_) | Command::Index(_) | Command::Edge(_) | Command::Material(..))
    }
}
