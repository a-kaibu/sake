//! IDirect3DDevice8::Present と IDirect3DSwapChain8::Present。
//!
//! 実機 (guest/d3d8init.golden・d3d8flip.golden・d3d8full.golden): 初めの裏の面を窓へ出し、FLIP なら表と裏の面の画素を回す。

use core::marker::PhantomData;

use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_save::Save;
use sake_user32_core::windows::Windows;
use sake_winapi::args::{ComObject, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Axis, Presented, placed, takes_rects};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d8::address::turn;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::chain::{Chain, Chained, DEVICELOST};
use crate::d3d8::lock::spot::{latch, spot};
use crate::d3d8::pixels::{load, store};
use crate::d3d8::release::Full;
use crate::d3d8::words::read_words;

/// Present の借りる状態。
pub struct Presenter<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// 全画面の装置の窓。
    pub full: &'a mut BTreeMap<u32, Full>,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 窓へ画素を出す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Paint {
    /// クライアント領域の全体を、同じ大きさの画素にする。
    Whole {
        /// 窓。
        window: Hwnd,
        /// 画素 (青・緑・赤・0)。
        pixels: Vec<u8>,
    },
    /// 矩形を引き伸ばして書く。
    Part {
        /// 窓。
        window: Hwnd,
        /// 裏の面の画素。
        pixels: Vec<u8>,
        /// 裏の面の大きさ。
        surface: Size<u32>,
        /// 横の写し方。
        across: Axis,
        /// 縦の写し方。
        down: Axis,
        /// クライアント領域の幅。
        width: u32,
    },
}

impl Ask for Paint {
    type Reply = ();
}

/// 出した後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shown {
    /// 装置かスワップチェーン。
    this: u32,
    /// 全画面か。
    full: bool,
}

/// Present の引数: オブジェクト、元の矩形、行き先の矩形、窓、書き換えた領域。
type Args = (ComObject, Va, Va, Hwnd, Va);

fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// `this` の並び。装置なら失われたかも。
fn chain_of<K: Chained>(objects: &Table<K>, this: u32) -> Result<(Chain, bool), Halt> {
    let found = objects.get(&this).and_then(|object| object.kind.device_chain().or_else(|| Some((object.kind.swap_chain()?, false))));
    found.map(|(chain, lost)| (chain.clone(), lost)).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// 番地 `at` の矩形 (左・上・右・下)。0 なら `None`。
fn rect(guest: &mut Guest<'_>, at: Va) -> Result<Option<[i32; 4]>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let words: [u32; 4] = read_words(guest, at)?;
    Ok(Some(words.map(u32::cast_signed)))
}

/// 面 `surface` の画素と大きさ。
fn back<K: Chained>(objects: &mut Table<K>, guest: &mut Guest<'_>, surface: u32) -> Result<(Vec<u8>, Size<u32>), Halt> {
    let at = spot(objects, ComObject(surface))?;
    let shape = latch(objects, at)?.0.shape;
    Ok((load(objects, guest, at)?, Size { width: shape.width, height: shape.height }))
}

/// 表の面と裏の面の画素を一つずつ前へ回し (面そのものは変わらない)、最後のエラーを決めて D3D_OK。
fn finish<K: Chained>(objects: &mut Table<K>, guest: &mut Guest<'_>, chain: &Chain, full: bool) -> Result<Step<Paint, Shown>, Halt> {
    if chain.front != 0 {
        let ring: Vec<u32> = std::iter::once(chain.front).chain(chain.backs.iter().copied()).collect();
        let mut pixels = Vec::with_capacity(ring.len());
        for &surface in &ring {
            pixels.push(back(objects, guest, surface)?.0);
        }
        turn(&mut pixels);
        for (&surface, pixels) in ring.iter().zip(pixels) {
            let at = spot(objects, ComObject(surface))?;
            store(objects, guest, at, pixels)?;
        }
    }
    Ok(Step::Done(Answer::fail(if full { WinError::SUCCESS } else { WinError::INVALID_PARAMETER }, D3D_OK)))
}

/// 装置かスワップチェーン `this` の並びを窓へ出す。
fn show<K: Chained>(state: Presenter<'_, K>, (this, source, target, over, region): Args) -> Result<Step<Paint, Shown>, Halt> {
    let Presenter { objects, full, windows, mut guest } = state;
    let (chain, _) = chain_of(objects, this.0)?;
    let rects = source.get() != 0 || target.get() != 0;
    if region.get() != 0 || (rects && !takes_rects(chain.swap, chain.backs.len())) {
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    }
    let source = rect(&mut guest, source)?;
    let target = rect(&mut guest, target)?;
    let window = if over.0 == 0 { Hwnd(chain.window) } else { over };
    let first = *chain.backs.first().ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    let at = spot(objects, ComObject(first))?;
    let shape = latch(objects, at)?.0.shape;
    let surface = Size { width: shape.width, height: shape.height };
    let found = windows.get(&window).ok_or_else(|| refused(D3d8Case::WindowMissing))?;
    let (width, height) = found.client().size();
    let client = Size { width, height };
    let Some((across, down)) = placed(Presented { source, target, surface, client }) else { return Ok(Step::Done(Answer::new(INVALIDCALL))) };
    let mut covered = false;
    for covering in full.values_mut().filter(|covering| covering.window == chain.window) {
        covering.presented = true;
        covered = true;
    }
    if !found.visible() {
        return finish(objects, &mut guest, &chain, covered);
    }
    let (mut pixels, _) = back(objects, &mut guest, first)?;
    let paint = if !rects && client == surface {
        for [_, _, _, unused] in pixels.as_chunks_mut::<4>().0 {
            *unused = 0;
        }
        Paint::Whole { window, pixels }
    } else {
        Paint::Part { window, pixels, surface, across, down, width }
    };
    Ok(Step::Ask(paint, Shown { this: this.0, full: covered }))
}

/// 出し終えた後。
fn shown<K: Chained>(state: Presenter<'_, K>, Shown { this, full }: Shown) -> Result<Step<Paint, Shown>, Halt> {
    let Presenter { objects, mut guest, .. } = state;
    let (chain, _) = chain_of(objects, this)?;
    finish(objects, &mut guest, &chain, full)
}

/// 出し元ごとの、出す前の検査。
pub trait Source {
    /// `this` が出し元なら、出さずに返す答え。
    ///
    /// # Errors
    /// `this` が出し元の種類でない。
    fn gate<K: Chained>(objects: &Table<K>, this: u32) -> Result<Option<u32>, Halt>;
}

/// IDirect3DDevice8 の並び。Reset に失敗した後は D3DERR_DEVICELOST。
pub struct FromDevice;

impl Source for FromDevice {
    fn gate<K: Chained>(objects: &Table<K>, this: u32) -> Result<Option<u32>, Halt> {
        let found = objects.get(&this).and_then(|object| object.kind.device_chain()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
        Ok(found.1.then_some(DEVICELOST))
    }
}

/// IDirect3DSwapChain8 の並び。
pub struct FromChain;

impl Source for FromChain {
    fn gate<K: Chained>(objects: &Table<K>, this: u32) -> Result<Option<u32>, Halt> {
        objects.get(&this).and_then(|object| object.kind.swap_chain()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
        Ok(None)
    }
}

/// IDirect3DDevice8::Present と IDirect3DSwapChain8::Present。
pub struct Present<K, S>(PhantomData<(K, S)>);

impl<K: Chained + 'static, S: Source + 'static> Operation for Present<K, S> {
    type Args = Args;
    type State<'a> = Presenter<'a, K>;
    type Ask = Paint;
    type Next = Shown;

    /// Present。
    ///
    /// # 契約
    /// - 拒む: 出し元の種類でない、窓が無いなら止まる
    /// - 後: 裏の面を窓へ出して D3D_OK。最後のエラーは ERROR_INVALID_PARAMETER (全画面は 0)。矩形を使えない出し方の矩形、領域、空か逆向きの矩形は INVALIDCALL、Reset に失敗した後の装置は D3DERR_DEVICELOST @test(super::tests::only_a_usable_request_reaches_the_window) @test(sake::guests d3d8flip::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 変えうる objects — 画素を回す途中で止まる
    fn start(state: Presenter<'_, K>, args: Args) -> Result<Step<Paint, Shown>, Halt> {
        if let Some(answer) = S::gate(state.objects, args.0.0)? {
            return Ok(Step::Done(Answer::new(answer)));
        }
        show(state, args)
    }

    fn resume(state: Presenter<'_, K>, next: Shown, (): ()) -> Result<Step<Paint, Shown>, Halt> {
        shown(state, next)
    }
}
