//! IDirect3DDevice9::Present と IDirect3DSwapChain9::Present。
//!
//! 実機 (guest/d3d9state.golden): COPY の裏の面は写した後も変わらない。裏の面が二つ以上の DISCARD は、Present の後、どの裏の面も
//! 一つ後の裏の面の画素を持ち、最後の裏の面は、今まで表に出ていた面の画素を持つ (初めの表の面は 0。guest/d3d9flip.golden)。面の
//! オブジェクトは変わらない。FLIP は裏の面の数に依らず同じように回し、矩形と領域は INVALIDCALL (guest/d3d9flip.golden)。
//!
//! 実機 (guest/d3d9present.golden): 矩形と領域を渡した Present と、大きさの違う窓への Present は、窓の指した所だけを書く ([`placing`])。空や面の外の矩形は
//! D3D_OK で何も出さない。矩形の無い領域は、最後のエラーも変えない。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_raster::drawing::Drawing;
use sake_raster::geom::Size;
use sake_user32_core::windows::Windows;
use sake_winapi::args::{ComObject, Flags, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::calling::{device, kind_mut, read_words, refused};
use super::cases::D3d9Case;
use super::image::{Image, Pixels};
use super::inquiry::chain;
use super::lookup::image;
use super::object::{Kind, Private, Surface};
use super::present::FLIP;
use crate::common::stretching::{Covered, Part, Presented, rectangle};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};

mod placing;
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
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 窓のクライアント領域へ面の色を書いて、ホストへ見せる頼み。
pub struct Face {
    /// 窓。
    pub window: Hwnd,
    /// 書くもの。
    pub picture: Picture,
}

/// 窓へ書くもの。
pub enum Picture {
    /// クライアント領域の全体を、同じ大きさの面の色にする。
    Whole(Drawing),
    /// 指した所だけを写し、他は窓の今の画素を残す。
    Part(Part),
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
/// - 後: 回す連なりが無ければ何も変えず、他は画素が一つずつ前へ回る @test(tests::the_pixels_rotate_one_step) @test(sake::guests d3d9flip::the_default_host_matches_windows)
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

/// 番地 `at` の RGNDATA の矩形。0 なら全体。
///
/// # 契約
/// - 拒む: 読めないか、見出しの大きさが 32 でないか、種類が RDH_RECTANGLES でなければ止まる
/// - 後: 矩形の並び @test(tests::regions_are_read_whole) @test(sake::guests d3d9present::the_default_host_matches_windows)
fn region(guest: &mut Guest<'_>, at: Va) -> Result<Covered, Halt> {
    if at.get() == 0 {
        return Ok(Covered::All);
    }
    let [size, kind, count, _, _, _, _, _] = read_words(guest, at)?;
    if (size, kind) != (32, 1) {
        return Err(refused(D3d9Case::PresentRegion));
    }
    let mut rects = Vec::new();
    let mut next = at.get().wrapping_add(32);
    for _ in 0..count {
        let words: [u32; 4] = read_words(guest, Va::new(next))?;
        rects.push(words.map(u32::cast_signed));
        next = next.wrapping_add(16);
    }
    Ok(Covered::Within(rects))
}

/// 裏の面 `image` を、クライアント領域の大きさ `client` の窓へ書くもの。書く所が無ければ `None`。
///
/// # 契約
/// - 拒む: ホストに無い画素なら止まる
/// - 後: 全体を同じ大きさへ出すなら裏の面の色、他は [`placing::placed`] の所だけ @test(tests::only_a_plain_fitting_present_replaces_the_window)
fn picture(image: &Image, presented: Presented, covered: Covered) -> Result<Option<Picture>, Halt> {
    let Pixels::Host(drawing) = &image.pixels else {
        return Err(Halt::Broken(Broken::State("裏の面の画素がホストに無い")));
    };
    let Presented { source, target, surface, client } = presented;
    if source.is_none() && target.is_none() && covered == Covered::All && client == surface {
        return Ok(Some(Picture::Whole(drawing.shown())));
    }
    Ok(placing::placed(presented).map(|(across, down)| Picture::Part(Part { pixels: drawing.shown().into_pixels(), surface, across, down, width: client.width, covered })))
}

/// スワップチェーン `this` の 0 番の裏の面を、窓のクライアント領域へ写す。
fn show(state: Presenting<'_>, this: u32, Request { source, target, over, region: changed }: Request) -> Result<Step<Face, u32>, Halt> {
    let Presenting { objects, windows, mut guest } = state;
    let found = chain(objects, this)?;
    let parts = (source.get(), target.get(), changed.get()) != (0, 0, 0);
    // FLIP と、裏の面が二つ以上の出し方は、矩形も領域も受けない (最後のエラーも変えない)。
    if parts && (found.settled.swap == FLIP || !found.backs.later().is_empty()) {
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    }
    let back = found.backs.first;
    // 渡した窓は装置の窓に優先する。
    let window = if over.0 == 0 { Hwnd(found.settled.window) } else { over };
    let source = rectangle(source, |at| read_words(&mut guest, at))?;
    let target = rectangle(target, |at| read_words(&mut guest, at))?;
    let covered = region(&mut guest, changed)?;
    // 矩形の無い領域は何もせず、最後のエラーも変えない。
    if matches!(&covered, Covered::Within(rects) if rects.is_empty()) {
        return Ok(Step::Done(Answer::new(D3D_OK)));
    }
    let at = windows.get(&window).ok_or_else(|| refused(D3d9Case::WindowMissing))?;
    if !at.visible() {
        return finish(objects, this);
    }
    let (width, height) = at.client().size();
    let image = image(objects, back)?;
    let surface = Size { width: image.shape.width, height: image.shape.height };
    match picture(image, Presented { source, target, surface, client: Size { width, height } }, covered)? {
        Some(picture) => Ok(Step::Ask(Face { window, picture }, this)),
        None => finish(objects, this),
    }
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
    /// - 拒む: 出し元の種類でない、無い窓、矩形の並びでない領域なら止まる
    /// - 後: D3D_OK で最後のエラーは 0、見えている窓の指した所は 0 番の裏の面の色 (大きさが違えば引き伸ばす)。裏の面が二つ以上なら画素を回す @test(sake::guests d3d9present::the_default_host_matches_windows) @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9flip::the_default_host_matches_windows) @test(sake::guests d3d9chain::the_default_host_matches_windows)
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
