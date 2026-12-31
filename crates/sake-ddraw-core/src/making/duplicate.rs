//! DuplicateSurface。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_CANTDUPLICATE, E_INVALIDARG};
use crate::create::{Create, Creating, NewFace, Plan as Decided};
use crate::creation::DDSCAPS_PRIMARYSURFACE;
use crate::faces::SurfaceVersion;
use crate::objects::Kind;
use crate::planes::Chain;

/// DuplicateSurface の書く所と写し。
#[derive(Clone, Copy, Debug, Save)]
pub struct Copying {
    out: Va,
    this: u32,
    source: u32,
    version: SurfaceVersion,
}

/// DuplicateSurface の、区画を頼む前と後の手。
pub struct Duplicating;

impl Creating for Duplicating {
    type Args = (ComObject, ComObject, Va);
    type Pending = Copying;

    fn plan(state: Surfaces<'_>, (this, surf, out): Self::Args) -> Result<Decided<Copying>, Halt> {
        state.table.directdraw(this.0)?;
        if surf.0 == 0 || out.get() == 0 {
            return Ok(Decided::Done(E_INVALIDARG));
        }
        let version = state.table.draw_version(this.0)?.surface();
        let original = state.table.surface(surf.0)?;
        if original.is(DDSCAPS_PRIMARYSURFACE) {
            return Ok(Decided::Done(DDERR_CANTDUPLICATE));
        }
        if !original.links.all().is_empty() || matches!(original.chain, Chain::Back { .. } | Chain::Part { .. }) {
            return Err(Halt::Refused(DdrawCase::DuplicateWithAttachments.into()));
        }
        Ok(Decided::Make(NewFace::Surface(version), Copying { out, this: this.0, source: surf.0, version }))
    }

    fn finish(mut state: Surfaces<'_>, Copying { out, this, source, version }: Copying, at: u32) -> Result<u32, Halt> {
        let copy = state.table.surface(source)?.duplicate(this, version);
        state.table.insert(at, Kind::Surface(Box::new(copy)));
        state.put_words(out, &[at])?;
        Ok(DD_OK)
    }
}

/// DuplicateSurface。面か出力先が NULL なら E_INVALIDARG、主面なら DDERR_CANTDUPLICATE。面の写しを、呼んだ版で作って DD_OK。
pub type DuplicateSurface = Create<Duplicating>;
