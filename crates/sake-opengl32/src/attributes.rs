//! 汎用の頂点属性の値の呼び出し (glVertexAttrib)。ドライバーのある機械の OpenGL だけが持つ。

use sake::win::args::GlEnum;
use sake::win::ctx::Then;
use sake_gl::command::Command;
use sake_gl::component::Component;

/// 番号 `index` の値を、引数の値にする呼び出し。
///
/// # 契約
/// - 後: 足りない成分は (0, 0, 0, 1) のもの @test(sake::guests gl2attrib::the_default_host_matches_windows)
pub(super) fn given<T: Component, const N: usize>(Then((index,), values): Then<(GlEnum,), [T; N]>) -> Command {
    Command::vertex_attribute(index.0, &values.map(Component::number))
}

/// [`given`] の、整数を 1 までの値にするもの (`glVertexAttrib4N*`)。
///
/// # 契約
/// - 後: 最も大きい整数が 1 @test(sake::guests gl2attrib::the_default_host_matches_windows)
pub(super) fn scaled<T: Component, const N: usize>(Then((index,), values): Then<(GlEnum,), [T; N]>) -> Command {
    Command::vertex_attribute(index.0, &values.map(Component::color))
}
