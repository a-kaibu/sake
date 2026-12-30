//! ゲストのメモリの画像を出し入れする関数 (glReadPixels・glDrawPixels・glBitmap)。


use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_gl::order::Bitmap;
use sake_gl::render::calls::{self, DrawPixels, Images, ReadPixels};
use sake::win::args::Extent;
use sake::win::step::{Halt, ended};

use super::Opengl32;
use super::contexts::wgl;
use super::orders::drive;

/// 画像を出し入れする関数。
pub static APIS: [Api; 3] = [
    api!(Opengl32, "glBitmap", gl_bitmap),
    api!(Opengl32, "glDrawPixels", narrow step(wgl) Images<DrawPixels>),
    api!(Opengl32, "glReadPixels", narrow step(wgl) Images<ReadPixels>),
];

/// # 契約
/// - 拒む: 扱わない使い方と、描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。引数の位置と進みは単精度の小数 @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Extent, Extent, f32, f32, f32, f32, Va)) -> Result<Reply, End>)]
fn gl_bitmap(ctx: &mut Ctx<'_, '_, Opengl32>, (Extent(width), Extent(height), left, bottom, right, up, from): (Extent, Extent, f32, f32, f32, f32, Va)) -> Result<Reply, End> {
    match calls::bitmap(wgl(ctx), Bitmap { size: [width, height], origin: [left, bottom], step: [right, up] }, from) {
        Ok(stepped) => drive(ctx, stepped),
        Err(Halt::Fault(fault)) => Ok(match ctx.or_raise(Err::<(), _>(fault)) {
            Ok(()) => Reply::Return(0),
            Err(reply) => reply,
        }),
        Err(halt) => Err(ended("glBitmap", halt)),
    }
}
