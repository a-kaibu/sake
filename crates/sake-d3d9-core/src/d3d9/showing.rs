//! IDirect3DDevice9::Present と IDirect3DSwapChain9::Present。
//!
//! 実機 (guest/d3d9state.golden): COPY の裏の面は写した後も変わらない。裏の面が二つ以上の DISCARD は、Present の後、どの裏の面も
//! 一つ後の裏の面の画素を持ち、最後の裏の面は、今まで表に出ていた面の画素を持つ (初めの表の面は 0。guest/d3d9flip.golden)。面の
//! オブジェクトは変わらない。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_raster::drawing::Drawing;
use sake_user32_core::windows::Windows;
use sake_winapi::args::{ComObject, Flags, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::calling::{device, kind_mut, refused};
use super::cases::D3d9Case;
use super::image::{Image, Pixels};
use super::inquiry::chain;
use super::lookup::image;
use super::object::{Kind, Private, Surface};
use super::present::FLIP;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// D3DPRESENT_DONOTWAIT。
const DO_NOT_WAIT: u32 = 1;

/// Present の借りる状態。
pub struct Presenting<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<Kind, Private>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
}

/// 窓のクライアント領域を、面の色にしてホストへ見せる頼み。
pub struct Face {
    /// 窓。
    pub window: Hwnd,
    /// クライアント領域の大きさの面の色。
    pub drawing: Drawing,
}

impl Ask for Face {
    type Reply = ();
}

/// Present の引数のうち、オブジェクトの後の四つ: 写す元の矩形、写す先の矩形、装置の窓に優先する窓、書き換えた領域。
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// 写す元の矩形の番地。
    pub source: Va,
    /// 写す先の矩形の番地。
    pub target: Va,
    /// 装置の窓に優先する窓 (NULL なら装置の窓)。
    pub over: Hwnd,
    /// 書き換えた領域の番地。
    pub region: Va,
}

/// 出し元の、出す前の検査。
pub trait Source {
    /// 引数の組。
    type Args: PortableArgs;

    /// 出すスワップチェーンと頼み。出さずに返す答えなら `Err` の値。
    ///
    /// # Errors
    /// 答えずに止まる訳。
    fn chosen(objects: &Table<Kind, Private>, args: Self::Args) -> Result<Chosen, Halt>;
}

/// 出すか、出さずに返す答え。
#[derive(Clone, Copy, Debug)]
pub enum Chosen {
    /// このスワップチェーンを出す。
    Show(u32, Request),
    /// この値を返す。
    Answer(u32),
}

/// IDirect3DDevice9::Present — 0 番のスワップチェーン。場面の中なら INVALIDCALL。
pub struct FromDevice;

impl Source for FromDevice {
    type Args = (ComObject, Va, Va, Hwnd, Va);

    /// # 契約
    /// - 拒む: 装置でなければ止まる
    /// - 後: 場面の中なら INVALIDCALL、他は装置のスワップチェーン @test(tests::a_scene_shows_nothing)
    fn chosen(objects: &Table<Kind, Private>, (this, source, target, over, region): Self::Args) -> Result<Chosen, Halt> {
        let device = device(objects, this.0)?;
        Ok(if device.state.scene { Chosen::Answer(INVALIDCALL) } else { Chosen::Show(device.chain, Request { source, target, over, region }) })
    }
}

/// IDirect3DSwapChain9::Present。装置の Present と違い、場面の中でも出す (guest/d3d9chain.golden)。待たない旗でも、いつも直ちに出せる。
pub struct FromChain;

impl Source for FromChain {
    type Args = (ComObject, Va, Va, Hwnd, Va, Flags);

    /// # 契約
    /// - 拒む: スワップチェーンでないか、測っていない旗なら止まる
    /// - 後: そのスワップチェーン @test(tests::only_the_waiting_flag_is_taken)
    fn chosen(objects: &Table<Kind, Private>, (this, source, target, over, region, flags): Self::Args) -> Result<Chosen, Halt> {
        chain(objects, this.0)?;
        if flags.0 & !DO_NOT_WAIT != 0 {
            return Err(refused(D3d9Case::PresentPart));
        }
        Ok(Chosen::Show(this.0, Request { source, target, over, region }))
    }
}

/// 面 `this` の、書き換えられる中身。
fn back_mut(objects: &mut Table<Kind, Private>, this: u32) -> Result<&mut Image, Halt> {
    let Kind::Surface(Surface::Back { image, .. }) = kind_mut(objects, this)? else {
        return Err(Halt::Broken(Broken::State("裏の面でない物が裏の面の連なりにある")));
    };
    Ok(image)
}

/// スワップチェーン `this` の裏の面の画素を、表の面と共に一つ回す。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、裏の面が無ければ止まる
/// - 後: 裏の面が一つなら何も変えず、他は画素が一つずつ前へ回る @test(tests::the_pixels_rotate_one_step) @test(sake::guests d3d9flip::the_default_host_matches_windows)
/// - 失敗: 変えうる objects — 途中まで回して止まる
fn rotate(objects: &mut Table<Kind, Private>, this: u32) -> Result<(), Halt> {
    let Kind::SwapChain(chain) = kind_mut(objects, this)? else {
        return Err(refused(D3d9Case::NotSwapChain));
    };
    let first = chain.backs.first;
    let Some(mut flip) = chain.backs.flip.take() else { return Ok(()) };
    let ring: Vec<u32> = std::iter::once(first).chain(flip.later.iter().copied()).collect();
    // 後ろから、一つ後の面の画素を受け取って自分の画素を前へ渡す。先頭の画素が表に残る。
    for back in ring.into_iter().rev() {
        std::mem::swap(&mut back_mut(objects, back)?.pixels, &mut flip.front);
    }
    let Kind::SwapChain(chain) = kind_mut(objects, this)? else {
        return Err(refused(D3d9Case::NotSwapChain));
    };
    chain.backs.flip = Some(flip);
    Ok(())
}

/// 画素を回し、最後のエラーを 0 にして D3D_OK。
fn finish(objects: &mut Table<Kind, Private>, this: u32) -> Result<Step<Face, u32>, Halt> {
    rotate(objects, this)?;
    Ok(Step::Done(Answer::fail(WinError::SUCCESS, D3D_OK)))
}

/// 窓が見えていれば出す面の色。`client` はクライアント領域の大きさ。
///
/// # 契約
/// - 拒む: 大きさの違うクライアント領域か、ホストに無い画素なら止まる
/// - 後: 裏の面の色 @test(tests::only_a_fitting_back_buffer_is_shown)
fn shown(image: &Image, client: (u32, u32)) -> Result<Drawing, Halt> {
    if client != (image.shape.width, image.shape.height) {
        return Err(refused(D3d9Case::PresentStretch));
    }
    let Pixels::Host(drawing) = &image.pixels else {
        return Err(Halt::Broken(Broken::State("裏の面の画素がホストに無い")));
    };
    Ok(drawing.shown())
}

/// スワップチェーン `this` の 0 番の裏の面を、窓のクライアント領域へ写す。
fn show(state: Presenting<'_>, this: u32, Request { source, target, over, region }: Request) -> Result<Step<Face, u32>, Halt> {
    let Presenting { objects, windows } = state;
    let found = chain(objects, this)?;
    if (source.get(), target.get(), region.get()) != (0, 0, 0) || found.settled.swap == FLIP {
        return Err(refused(D3d9Case::PresentPart));
    }
    let back = found.backs.first;
    // 渡した窓は装置の窓に優先する。
    let window = if over.0 == 0 { Hwnd(found.settled.window) } else { over };
    let at = windows.get(&window).ok_or_else(|| refused(D3d9Case::WindowMissing))?;
    if !at.visible() {
        return finish(objects, this);
    }
    let drawing = shown(image(objects, back)?, at.client().size())?;
    Ok(Step::Ask(Face { window, drawing }, this))
}

/// Present の表の行。
pub struct Present<S>(PhantomData<S>);

impl<S: Source> Operation for Present<S> {
    type Args = S::Args;
    type State<'a> = Presenting<'a>;
    type Ask = Face;
    type Next = u32;

    /// Present。
    ///
    /// # 契約
    /// - 拒む: 出し元の種類でない、NULL でない矩形・領域、無い窓、見えている窓の裏の面と大きさの違うクライアント領域、裏の面を回す順を測っていない FLIP なら止まる
    /// - 後: D3D_OK で最後のエラーは 0、見えている窓のクライアント領域は 0 番の裏の面の色。裏の面が二つ以上なら画素を回す @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9flip::the_default_host_matches_windows) @test(sake::guests d3d9chain::the_default_host_matches_windows)
    /// - 順序: 窓へ写してから画素を回し、最後のエラーを 0 にする
    fn start(state: Presenting<'_>, args: S::Args) -> Result<Step<Face, u32>, Halt> {
        match S::chosen(state.objects, args)? {
            Chosen::Show(this, request) => show(state, this, request),
            Chosen::Answer(value) => Ok(Step::Done(Answer::new(value))),
        }
    }

    fn resume(state: Presenting<'_>, this: u32, (): ()) -> Result<Step<Face, u32>, Halt> {
        finish(state.objects, this)
    }
}
