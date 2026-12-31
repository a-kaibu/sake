//! CreateClipper と CreatePalette。作ったインターフェイスのものにする ([`Table::owned_by`])。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Create, Creating, NewFace, Plan};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_INVALIDPARAMS};
use crate::device7::broken;
use crate::objects::{Kind, Table};
use crate::palette;
use crate::planes::{Clipper, Entries, Owner, Palette};

impl Table {
    /// DirectDraw `this` から作る面・色表・クリッパの持ち主。版が参照を持つなら `this` の参照を一つ増やす。
    pub(crate) fn owned_by(&mut self, this: ComObject) -> Result<Owner, Halt> {
        let refs = u32::from(self.draw_version(this.0)?.held());
        self.retain(this, refs)?;
        Ok(Owner { face: this.0, refs })
    }
}

/// 区画を待つ間に持つ、出力先と持ち主。
#[derive(Clone, Copy, Debug, Save)]
pub struct Given {
    out: Va,
    owner: Owner,
}

/// CreateClipper。ウィンドウを決めていないクリッパを作る。
pub struct NewClipper;

impl Creating for NewClipper {
    type Args = (ComObject, Flags, Va, ComObject);
    type Pending = Given;

    fn plan(state: Surfaces<'_>, (this, flags, out, outer): Self::Args) -> Result<Plan<Given>, Halt> {
        state.table.directdraw(this.0)?;
        if flags.0 != 0 || outer.0 != 0 {
            return Err(Halt::Refused(DdrawCase::OtherFlagsOrAggregation.into()));
        }
        let owner = state.table.owned_by(this)?;
        Ok(Plan::Make(NewFace::Clipper, Given { out, owner }))
    }

    fn finish(mut state: Surfaces<'_>, Given { out, owner }: Given, at: u32) -> Result<u32, Halt> {
        state.table.insert(at, Kind::Clipper(Clipper { owner: Some(owner), hwnd: None, list: None, pending: false }));
        state.put_words(out, &[at])?;
        Ok(DD_OK)
    }
}

/// 区画を待つ間に持つ、色表の中身。
#[derive(Clone, Debug, Save)]
pub struct Colors {
    given: Given,
    caps: u32,
    indexed: bool,
    bytes: Vec<u8>,
}

/// CreatePalette。深さに応じた色数を読んだ色表を作る。
pub struct NewPalette;

impl Creating for NewPalette {
    type Args = (ComObject, Flags, Va, Va, ComObject);
    type Pending = Colors;

    fn plan(mut state: Surfaces<'_>, (this, flags, entries, out, outer): Self::Args) -> Result<Plan<Colors>, Halt> {
        state.table.directdraw(this.0)?;
        if outer.0 != 0 {
            return Err(Halt::Refused(DdrawCase::Aggregation.into()));
        }
        let Some(made) = palette::made(flags.0) else { return Ok(Plan::Done(DDERR_INVALIDPARAMS)) };
        let length = palette::table_bytes(made, made.colors).ok_or(broken("色表の長さ"))?;
        let bytes = state.read(entries, host_len(length))?;
        let owner = state.table.owned_by(this)?;
        Ok(Plan::Make(NewFace::Palette, Colors { given: Given { out, owner }, caps: made.caps, indexed: made.indexed, bytes }))
    }

    fn finish(mut state: Surfaces<'_>, Colors { given: Given { out, owner }, caps, indexed, bytes }: Colors, at: u32) -> Result<u32, Halt> {
        let entries = if indexed {
            Entries::Indices(bytes)
        } else {
            let mut table = bytes.as_chunks::<4>().0.to_vec();
            // 実機: 8 ビットで ALLOW256 でなければ最初は黒・最後は白に強制される。
            palette::reserve_ends(caps, &mut table);
            Entries::Colors(table)
        };
        state.table.insert(at, Kind::Palette(Palette { owner, caps, entries }));
        state.put_words(out, &[at])?;
        Ok(DD_OK)
    }
}

/// CreateClipper の行。
pub type CreateClipper = Create<NewClipper>;
/// CreatePalette の行。
pub type CreatePalette = Create<NewPalette>;

#[cfg(test)]
mod tests;
