//! 値を引数で渡す glUniform。表示リストに取っておけるので、[`Order`] にして渡す。

use sake::win::args::GlInt;
use sake::win::ctx::Then;
use sake_gl::order::Order;
use sake_gl::shader::uniforms::Put;

/// 小数を引数で渡す `glUniform`。
///
/// # 契約
/// - 後: [`Order::Uniform`] @test(sake::guests gl2uniform::the_default_host_matches_windows)
pub(super) fn floats<const N: usize>(Then((location,), values): Then<(GlInt,), [f32; N]>) -> Order {
    Order::Uniform(Put::floats(location.0, values))
}
