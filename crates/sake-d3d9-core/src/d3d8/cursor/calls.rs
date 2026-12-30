//! SetCursorProperties・SetCursorPosition・ShowCursor・GetFrontBuffer。
//!
//! 実機 (guest/d3d8cursor.golden・d3d8curfail.golden): 印は 32x32 の user32 のカーソルで、見せることは SetCursor で据えること、隠すことは
//! SetCursor(NULL)。カーソルと画面は user32 と gdi32 の持ち物なので、頼みにする。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_raster::geom::{Point, Size};
use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, Coord, Flags, Pixel};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Copied, Picture, Screen, Source, show};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d8::feed::words;
use crate::d3d8::fixed::{Deviced, device};
use crate::d3d8::image::{POOL_SYSTEMMEM, Shape};
use crate::d3d8::lock::Latching;
use crate::d3d8::lock::spot::{latch, spot};
use crate::d3d8::pixels::{load, store};
use crate::d3d8::release::Full;
use crate::d3d8::resource::Resourcing;

/// D3DFMT_A8R8G8B8。
const A8R8G8B8: u32 = 21;

/// user32 のカーソルのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct CursorHandle(pub u32);

/// 装置の印を作り替える頼み: `picture` のカーソルを作り、`before` を今のカーソルにしていれば新しいものに替えて、`before` を消す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reclothe {
    /// 新しい印の絵。`None` なら印を無くす。
    pub picture: Option<Picture>,
    /// 前の印。
    pub before: Option<CursorHandle>,
}

impl Ask for Reclothe {
    type Reply = Option<CursorHandle>;
}

/// ポインタを画面の位置へ動かす頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warp(pub Point<i32>);

impl Ask for Warp {
    type Reply = ();
}

/// 呼んだスレッドの今のカーソルを、`show` なら `cursor` に、他は NULL にする頼み。答えは今まで `cursor` だったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reveal {
    /// 装置の印。
    pub cursor: CursorHandle,
    /// 見せるか。
    pub show: bool,
}

impl Ask for Reveal {
    type Reply = bool;
}

/// 画面の画素 (青・緑・赤・0 の並び、上の行から) を写し取る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture(pub Size<u32>);

impl Ask for Capture {
    type Reply = Vec<u8>;
}

const fn invalid<A, N>() -> Result<Step<A, N>, Halt> {
    Ok(Step::Done(Answer::new(INVALIDCALL)))
}

/// 装置 `this` の印の置き場。
fn held<K: Deviced>(objects: &mut Table<K>, this: ComObject) -> Result<&mut Option<CursorHandle>, Halt> {
    Ok(device(objects, this)?.cursor)
}

/// 面 `surface` の形。
fn shape_of<K: Latching>(objects: &mut Table<K>, surface: ComObject) -> Result<Shape, Halt> {
    let at = spot(objects, surface)?;
    Ok(latch(objects, at)?.0.shape)
}

/// IDirect3DDevice8::SetCursorProperties。
pub struct SetCursorProperties<K>(PhantomData<K>);

impl<K: Deviced + Latching + 'static> Operation for SetCursorProperties<K> {
    type Args = (ComObject, Pixel, Pixel, ComObject);
    type State<'a> = Resourcing<'a, K>;
    type Ask = Reclothe;
    type Next = u32;

    /// IDirect3DDevice8::SetCursorProperties。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でない、面でない、読めない画素なら止まる
    /// - 後: 絵が NULL なら何も頼まず INVALIDCALL。A8R8G8B8 で [`Source::picture`] の受ける絵はその印に、他は前の印を消すことを頼む @test(super::tests::only_a_fitting_picture_becomes_the_cursor) @test(sake::guests d3d8curfail::the_default_host_matches_windows)
    fn start(state: Resourcing<'_, K>, (this, x, y, surface): Self::Args) -> Result<Step<Reclothe, u32>, Halt> {
        let Resourcing { objects, mut guest } = state;
        let before = *held(objects, this)?;
        if surface.0 == 0 {
            return invalid();
        }
        let shape = shape_of(objects, surface)?;
        let picture = if shape.format == A8R8G8B8 {
            let at = spot(objects, surface)?;
            let texels = words(&load(objects, &mut guest, at)?);
            Source { width: shape.width, height: shape.height, hot: Point { x: x.0, y: y.0 } }.picture(&texels)
        } else {
            None
        };
        Ok(Step::Ask(Reclothe { picture, before }, this.0))
    }

    fn resume(state: Resourcing<'_, K>, this: u32, after: Option<CursorHandle>) -> Result<Step<Reclothe, u32>, Halt> {
        *held(state.objects, ComObject(this))? = after;
        Ok(Step::Done(Answer::new(if after.is_some() { D3D_OK } else { INVALIDCALL })))
    }
}

/// IDirect3DDevice8::SetCursorPosition。
pub struct SetCursorPosition<K>(PhantomData<K>);

impl<K: Deviced + 'static> Operation for SetCursorPosition<K> {
    type Args = (ComObject, Coord, Coord, Flags);
    type State<'a> = Resourcing<'a, K>;
    type Ask = Warp;
    type Next = ();

    /// IDirect3DDevice8::SetCursorPosition。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でなければ止まる
    /// - 後: 装置の印があれば SetCursorPos と同じ動きを頼み、無ければ何もしない @test(super::tests::a_device_without_a_cursor_leaves_the_pointer)
    fn start(state: Resourcing<'_, K>, (this, x, y, _): Self::Args) -> Result<Step<Warp, ()>, Halt> {
        Ok(match *held(state.objects, this)? {
            Some(_) => Step::Ask(Warp(Point { x: x.0, y: y.0 }), ()),
            None => Step::Done(Answer::new(0)),
        })
    }

    fn resume(_: Resourcing<'_, K>, (): (), (): ()) -> Result<Step<Warp, ()>, Halt> {
        Ok(Step::Done(Answer::new(0)))
    }
}

/// IDirect3DDevice8::ShowCursor。
pub struct ShowCursor<K>(PhantomData<K>);

impl<K: Deviced + 'static> Operation for ShowCursor<K> {
    type Args = (ComObject, Bool32);
    type State<'a> = Resourcing<'a, K>;
    type Ask = Reveal;
    type Next = ();

    /// IDirect3DDevice8::ShowCursor。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でなければ止まる
    /// - 後: 装置の印が無ければ 0。あれば据えるか今のカーソルを無くすことを頼み、答えは今まで装置の印だったか @test(super::tests::showing_answers_whether_it_was_shown)
    fn start(state: Resourcing<'_, K>, (this, show): Self::Args) -> Result<Step<Reveal, ()>, Halt> {
        Ok(match *held(state.objects, this)? {
            Some(cursor) => Step::Ask(Reveal { cursor, show: show.0 != 0 }, ()),
            None => Step::Done(Answer::new(0)),
        })
    }

    fn resume(_: Resourcing<'_, K>, (): (), was: bool) -> Result<Step<Reveal, ()>, Halt> {
        Ok(Step::Done(Answer::new(u32::from(was))))
    }
}

/// GetFrontBuffer の借りる状態。
pub struct Fronted<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// 全画面の装置の窓。
    pub full: &'a BTreeMap<u32, Full>,
    /// 今の表示の形 (幅、高さ、周波数、形式)。
    pub shown: [u32; 4],
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 画面を写し取った後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Front {
    this: u32,
    surface: u32,
}

/// IDirect3DDevice8::GetFrontBuffer。
pub struct GetFrontBuffer<K>(PhantomData<K>);

impl<K: Deviced + Latching + 'static> Operation for GetFrontBuffer<K> {
    type Args = (ComObject, ComObject);
    type State<'a> = Fronted<'a, K>;
    type Ask = Capture;
    type Next = Front;

    /// IDirect3DDevice8::GetFrontBuffer。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でないか、面でなければ止まる
    /// - 後: 面が NULL か、D3DPOOL_DEFAULT か D3DPOOL_MANAGED か、A8R8G8B8 でないか、画面より小さければ INVALIDCALL。他は画面の写しを頼む @test(super::tests::only_a_large_system_surface_takes_the_screen)
    fn start(state: Fronted<'_, K>, (this, surface): Self::Args) -> Result<Step<Capture, Front>, Halt> {
        let Fronted { objects, shown: [width, height, ..], .. } = state;
        held(objects, this)?;
        if surface.0 == 0 {
            return invalid();
        }
        let shape = shape_of(objects, surface)?;
        if shape.pool < POOL_SYSTEMMEM || shape.format != A8R8G8B8 || shape.width < width || shape.height < height {
            return invalid();
        }
        Ok(Step::Ask(Capture(Size { width, height }), Front { this: this.0, surface: surface.0 }))
    }

    /// 写した画面を面の左上に置く。
    ///
    /// # 契約
    /// - 拒む: 面の画素が読めないか書けなければ止まる
    /// - 後: 画面の全体をアルファ 0xFF (全画面の装置は 0) で写して D3D_OK。外の画素は変わらない @test(sake::guests d3d8cursor::the_default_host_matches_windows) @test(sake::guests d3d8full::the_default_host_matches_windows)
    fn resume(state: Fronted<'_, K>, Front { this, surface }: Front, screen: Vec<u8>) -> Result<Step<Capture, Front>, Halt> {
        let Fronted { objects, full, shown: [width, ..], mut guest } = state;
        // 全画面の装置の表の写しにはアルファが無い (guest/d3d8full.golden の front)。
        let alpha = if full.contains_key(&this) { 0 } else { 0xFF };
        let shape = shape_of(objects, ComObject(surface))?;
        let at = spot(objects, ComObject(surface))?;
        let mut pixels = load(objects, &mut guest, at)?;
        let (pitch, _) = shape.rows().ok_or(Halt::Broken(Broken::State("面の行の幅")))?;
        show(Screen { pixels: &screen, width }, Copied { pixels: &mut pixels, pitch, alpha });
        store(objects, &mut guest, at, pixels)?;
        Ok(Step::Done(Answer::new(D3D_OK)))
    }
}
