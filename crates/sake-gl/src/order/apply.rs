//! 描く先の面の要らない呼び出しを行う。

use super::Order;
use crate::context::Context;
use crate::shared::Shared;

impl Context {
    /// 文脈と組で共にするものだけを変える呼び出し `order` を行う。面に描く呼び出しとリストを呼ぶ呼び出しは何もしない。
    ///
    /// # 契約
    /// - 後: 呼び出しの誤りは文脈が覚える @test(sake-gl order::tests::state_orders_keep_their_errors)
    pub fn apply_order(&mut self, shared: &mut Shared, order: &Order) {
        match order {
            Order::Set(command) => self.run(shared, command),
            Order::Stipple(pattern) => match self.outside() {
                Ok(()) => self.groups.stipple = *pattern,
                Err(error) => self.record(error),
            },
            Order::PixelMap(name, table) => match self.outside() {
                Ok(()) => self.maps.fill(*name, table),
                Err(error) => self.record(error),
            },
            Order::Prioritize(names, priorities) => match self.outside() {
                Ok(()) => self.textures.prioritize(shared, names, priorities),
                Err(error) => self.record(error),
            },
            Order::ListBase(base) => match self.outside() {
                Ok(()) => self.groups.list_base = *base,
                Err(error) => self.record(error),
            },
            Order::UseProgram(name) => self.use_program(shared, *name),
            Order::Uniform(put) => self.place_uniform(shared, put),
            Order::Calls(Err(error)) => self.replace_error(*error),
            Order::Raise(error) => self.replay(*error),
            Order::Refuse(error) => {
                let refused = match self.outside() {
                    Ok(()) => *error,
                    Err(inside) => inside,
                };
                self.record(refused);
            }
            Order::RasterAt(_) | Order::Rectangle(_) | Order::End | Order::Batch(..) | Order::Clear(_) | Order::Accum(..) | Order::CopyPixels(..) | Order::Blit(_) | Order::DrawPixels(..) | Order::DrawBits(..) | Order::LoadTexture(..)
            | Order::PutTexture(..) | Order::Mipmap(_) | Order::ColorTable(..) | Order::ColorSubTable(..) | Order::CopyTexture(..) | Order::CopyTexturePart(..) | Order::Call(_) | Order::Calls(Ok(_)) => {}
        }
    }
}
