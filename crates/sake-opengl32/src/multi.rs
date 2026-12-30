//! 複数のテクスチャの座標の関数 (glMultiTexCoord と glClientActiveTexture)。ドライバーのある機械の OpenGL だけが持つ。

use sake::win::args::GlEnum;
use sake::win::ctx::Then;
use sake_gl::command::Command;
use sake_gl::component::Component;


/// 単位の語 `target` の座標を、引数の値にする呼び出し。
///
/// # 契約
/// - 後: 足りない成分は (0, 0, 0, 1) のもの @test(sake::guests gl2multi::the_default_host_matches_windows)
pub(super) fn given<T: Component, const N: usize>(Then((target,), values): Then<(GlEnum,), [T; N]>) -> Command {
    Command::multi_tex_coord(target.0, &values.map(Component::number))
}
