//! 画素の形式の関数 (ChoosePixelFormat など)。Windows の gdi32 と同じく、opengl32 を (載っていなければ呼び出しの間だけ) 読み込んで任せる。gdi32 の状態には触れないので、文脈は土台の kernel32 のもの。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, Dll, api};
use crate::win::args::{DataLength, Hdc, Index};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::leaf::Requests;

use super::{DcState, Surface};

/// 画素の形式の関数。
pub static APIS: [Api; 5] = [
    api!(Gdi32, "ChoosePixelFormat", choose_pixel_format),
    api!(Gdi32, "DescribePixelFormat", describe_pixel_format),
    api!(Gdi32, "GetPixelFormat", get_pixel_format),
    api!(Gdi32, "SetPixelFormat", set_pixel_format),
    api!(Gdi32, "SwapBuffers", swap_buffers),
];

impl DcState {
    /// 描く先。
    ///
    /// # 契約
    /// - 後: DC を作ったときの描く先で、メモリ DC なら今選んでいるビットマップ @test(sake::guests pixopen::the_default_host_matches_windows)
    #[must_use]
    pub const fn surface(&self) -> Surface {
        self.surface
    }
}

/// # 契約
/// - 拒む: opengl32 の入口の拒むもの
/// - 後: opengl32 の入口の答え @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Hdc, Va)) -> Result<Reply, End>)]
fn choose_pixel_format(ctx: &mut Ctx<'_, '_, Kernel32>, mut requests: Requests<'_, '_>, (dc, wanted): (Hdc, Va)) -> Result<Reply, End> {
    requests.entry(ctx, (Dll::Opengl32, "ChoosePixelFormat"), &[dc.0, wanted.get()])
}

/// # 契約
/// - 拒む: opengl32 の入口の拒むもの
/// - 後: opengl32 の入口の答え @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Hdc, Index, DataLength, Va)) -> Result<Reply, End>)]
fn describe_pixel_format(ctx: &mut Ctx<'_, '_, Kernel32>, mut requests: Requests<'_, '_>, (dc, index, size, out): (Hdc, Index, DataLength, Va)) -> Result<Reply, End> {
    requests.entry(ctx, (Dll::Opengl32, "DescribePixelFormat"), &[dc.0, index.0, size.0, out.get()])
}

/// # 契約
/// - 拒む: opengl32 の入口の拒むもの
/// - 後: opengl32 の入口の答え @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Hdc,)) -> Result<Reply, End>)]
fn get_pixel_format(ctx: &mut Ctx<'_, '_, Kernel32>, mut requests: Requests<'_, '_>, (dc,): (Hdc,)) -> Result<Reply, End> {
    requests.entry(ctx, (Dll::Opengl32, "GetPixelFormat"), &[dc.0])
}

/// # 契約
/// - 拒む: opengl32 の入口の拒むもの
/// - 後: opengl32 の入口の答え @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Hdc, Index, Va)) -> Result<Reply, End>)]
fn set_pixel_format(ctx: &mut Ctx<'_, '_, Kernel32>, mut requests: Requests<'_, '_>, (dc, index, wanted): (Hdc, Index, Va)) -> Result<Reply, End> {
    requests.entry(ctx, (Dll::Opengl32, "SetPixelFormat"), &[dc.0, index.0, wanted.get()])
}

/// # 契約
/// - 拒む: opengl32 の入口の拒むもの
/// - 後: opengl32 の入口の答え @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Hdc,)) -> Result<Reply, End>)]
fn swap_buffers(ctx: &mut Ctx<'_, '_, Kernel32>, mut requests: Requests<'_, '_>, (dc,): (Hdc,)) -> Result<Reply, End> {
    requests.entry(ctx, (Dll::Opengl32, "SwapBuffers"), &[dc.0])
}
