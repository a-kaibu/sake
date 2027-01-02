//! 装置のマウスの印と画面の写しの頼み ([`sake_d3d9_core::d3d8::cursor`]) の運び方。カーソルは user32、画面の画素は gdi32 の持ち物。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3d9_core::d3d8::cursor::{Capture, CursorHandle, Fronted, Reclothe, Reveal, SIDE, Warp};
use sake_save::Save;
use sake_user32::cursor::{Cursor, Hcursor, Xor};

use super::D3d8;
use super::needs::{current_cursor, destroy_cursor, insert_cursor, point_at, screen, select_cursor};
use super::device::display_mode;

/// GetFrontBuffer の借りる状態。
pub(super) fn fronted<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Fronted<'a, super::object::Kind> {
    let shown = display_mode(ctx);
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Fronted { objects: &mut d3d.objects, full: &d3d.full, shown, guest: Guest::new(env, process) }
}

impl Carry<D3d8> for Reclothe {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<Option<CursorHandle>, N>, End> {
        const API: &str = "IDirect3DDevice8::SetCursorProperties";
        let Reclothe { picture, before } = self;
        let before = before.map(|cursor| Hcursor(cursor.0));
        let made = picture.map(|made| Cursor { hot: made.hot, size: sake_raster::geom::Size { width: SIDE, height: SIDE }, and: made.and, xor: Xor::Solid(made.colors), odd: false });
        let after = made.map(|cursor| insert_cursor(ctx, API, cursor)).transpose()?;
        if after.is_some() && before.is_some() && current_cursor(ctx) == before {
            select_cursor(ctx, after);
        }
        if let Some(before) = before {
            destroy_cursor(ctx, before);
        }
        Ok(Carried::Now(after.map(|cursor| CursorHandle(cursor.0)), keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<CursorHandle>, End> {
        Err(state("その場で済む印の頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d8> for Warp {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        point_at(ctx, (self.0.x, self.0.y))?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む印を動かす頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d8> for Reveal {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let cursor = Some(Hcursor(self.cursor.0));
        let was = current_cursor(ctx) == cursor;
        select_cursor(ctx, cursor.filter(|_| self.show));
        Ok(Carried::Now(was, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済む印を見せる頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d8> for Capture {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d8>, keep: Keep<N>) -> Result<Carried<Vec<u8>, N>, End> {
        Ok(Carried::Now(screen(ctx, (self.0.width, self.0.height)), keep))
    }

    fn received(_: Arrived<'_>) -> Result<Vec<u8>, End> {
        Err(state("その場で済む画面の写しの頼みに、後からの知らせが届いた"))
    }
}
