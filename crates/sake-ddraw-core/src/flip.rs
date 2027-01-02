//! 面の Flip の連鎖と Flip。

#[cfg(test)]
mod tests;

use sake_winapi::args::{ComObject, Flags};
use sake_winapi::step::Halt;

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_INVALIDPARAMS, DDERR_NOEXCLUSIVEMODE, DDERR_NOTFLIPPABLE};
use crate::creation::{DDSCAPS_OVERLAY, DDSCAPS_PRIMARYSURFACE};
use crate::device7::broken;
use crate::effects::{Effect, Effecting, Effects};
use crate::objects::Table;
use crate::planes::Chain;
use crate::sizes::turned;

/// DDFLIP_WAIT。
pub const DDFLIP_WAIT: u32 = 0x1;
/// DDFLIP_EVEN。
pub const DDFLIP_EVEN: u32 = 0x2;
/// DDFLIP_ODD。
pub const DDFLIP_ODD: u32 = 0x4;
/// DDFLIP_NOVSYNC。
pub const DDFLIP_NOVSYNC: u32 = 0x8;
/// DDFLIP_DONOTWAIT。
pub const DDFLIP_DONOTWAIT: u32 = 0x20;
/// DDFLIP_INTERVAL2・3・4 の欄。
pub const DDFLIP_INTERVALS: u32 = 0x0700_0000;

/// 連鎖の長さの上限。
const LONGEST: usize = 64;

impl Table {
    /// 連鎖の面を `front` から輪の順に集める。連鎖でない面は `front` だけ。
    ///
    /// # Errors
    ///
    /// 輪の中に面でないものがあれば扱わない使い方。
    pub fn ring(&self, front: u32) -> Result<Vec<u32>, Halt> {
        let mut ring = vec![front];
        let mut at = front;
        while ring.len() < LONGEST {
            let next = match self.surface(at)?.chain {
                Chain::Front { next, backs: _ } | Chain::Back { next } => next,
                Chain::None | Chain::Whole { .. } | Chain::Part { .. } => break,
            };
            if next == front {
                break;
            }
            ring.push(next);
            at = next;
        }
        Ok(ring)
    }
}

/// IDirectDrawSurface::Flip。
///
/// # 契約
/// - 拒む: オーバレイの面の DDFLIP_EVEN・ODD、面でない `this` は扱わない使い方
/// - 後: 待ちと同期の旗 (WAIT・NOVSYNC・DONOTWAIT・間隔) のほかの旗は DDERR_INVALIDPARAMS (EVEN・ODD はオーバレイの面だけの旗。guest/ddflip.golden) @test(sake::guests ddflip::the_default_host_matches_windows)
/// - 後: 連鎖の先頭でなければ (連鎖でない面・裏の面) と、目標が連鎖の裏の面でなければ DDERR_NOTFLIPPABLE、排他でないレベルの主面は DDERR_NOEXCLUSIVEMODE。目標が無ければ各面が次の面の画素を受け取り、目標があれば先頭と目標の画素だけが入れ換わり、主面なら見せて DD_OK @test(sake::guests ddwindow::the_default_host_matches_windows)
pub struct Flip;

impl Effecting for Flip {
    type Args = (ComObject, ComObject, Flags);

    fn run(state: Surfaces<'_>, (this, target, flags): Self::Args, effects: &mut Effects) -> Result<u32, Halt> {
        // 実機: 知らない旗は面を見る前に断る。待ちや同期の旗は、描画の意味を変えない。
        let fields = flags.0 & (DDFLIP_EVEN | DDFLIP_ODD);
        if flags.0 & !(DDFLIP_WAIT | DDFLIP_NOVSYNC | DDFLIP_DONOTWAIT | DDFLIP_INTERVALS | fields) != 0 {
            return Ok(DDERR_INVALIDPARAMS);
        }
        let table = state.table;
        let current = table.surface(this.0)?;
        if fields != 0 {
            if current.is(DDSCAPS_OVERLAY) {
                return Err(Halt::Refused(DdrawCase::OverlayFieldFlip.into()));
            }
            return Ok(DDERR_INVALIDPARAMS);
        }
        // 実機: Flip は連鎖の先頭で呼ぶ。裏の面や連鎖でない面では DDERR_NOTFLIPPABLE。
        let Chain::Front { backs, next: _ } = current.chain else { return Ok(DDERR_NOTFLIPPABLE) };
        if current.is(DDSCAPS_PRIMARYSURFACE) && !table.directdraw(current.owner.face)?.exclusive {
            return Ok(DDERR_NOEXCLUSIVEMODE);
        }
        let front = table.core_of(this.0);
        let ring = table.ring(front)?;
        if usize::try_from(backs).ok().and_then(|backs| backs.checked_add(1)) != Some(ring.len()) {
            return Err(broken("連鎖の輪が壊れている"));
        }
        // 目標は連鎖の裏の面でなければならない (先頭自身や連鎖の外は失敗)。
        let target = table.core_of(target.0);
        let swapped = if target == 0 {
            None
        } else {
            match ring.iter().position(|addr| *addr == target) {
                Some(position) if position != 0 => Some(position),
                Some(_) | None => return Ok(DDERR_NOTFLIPPABLE),
            }
        };
        // 画素の記憶の入れ換え (実機はページの対応付け): 目標なしは輪を一つ回し、目標ありは先頭と目標だけを入れ換える。
        // 先に全ての面を確かめてから変える (変え始めてから失敗で抜けない)。
        let mut backings = Vec::new();
        for addr in &ring {
            backings.push(table.surface(*addr)?.backing);
        }
        let moved = match swapped {
            None => turned(&backings, 1),
            Some(position) => {
                backings.swap(0, position);
                backings
            }
        };
        for (addr, backing) in ring.iter().zip(moved) {
            table.surface_mut(*addr)?.backing = backing;
        }
        effects.push(Effect::Present(front));
        Ok(DD_OK)
    }
}
