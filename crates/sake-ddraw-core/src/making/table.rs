//! 作った面をつなぎ、番号を付け直し、表示の層に持たせる。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use crate::creation::DDSCAPS2_MIPMAPSUBLEVEL;
use crate::device7::broken;
use crate::display::Depth;
use crate::objects::Table;
use crate::planes::Chain;

impl Table {
    /// 連鎖の面 `ring` を順の輪につなぐ: 先頭は最初の裏の面へ、裏の面は次へ、最後は先頭へ。
    pub(super) fn link_ring(&mut self, ring: &[u32]) -> Result<(), Halt> {
        for (at, following) in ring.iter().zip(ring.iter().copied().cycle().skip(1)) {
            match &mut self.surface_mut(*at)?.chain {
                Chain::Front { next, backs: _ } | Chain::Back { next } => *next = following,
                Chain::None | Chain::Whole { .. } | Chain::Part { .. } => return Err(broken("連鎖の面が連鎖を持たない")),
            }
        }
        Ok(())
    }

    /// 面 `root` と付いている面を、実機の作る順に番号付け直す: 根が初めで、面ごとに段の大きいものから。
    ///
    /// 付ける先より先に付く面を作るので、番号を付け直さなければ列挙の順が逆になる。
    pub(super) fn renumber(&mut self, root: u32) -> Result<(), Halt> {
        let mut rest = vec![root];
        while let Some(at) = rest.pop() {
            let serial = self.made;
            self.made = serial.saturating_add(1);
            self.objects.get_mut(&at).ok_or(broken("作った面のオブジェクト"))?.serial = serial;
            match &self.surface(at)?.chain {
                Chain::Whole { parts } | Chain::Part { parts } => {
                    // 同じ面の次の段が、キューブマップのほかの面より先。ほかの面は、付いている並びの逆 (旗の下から順) に作られる。
                    for sublevel in [false, true] {
                        for part in parts {
                            if (self.surface(*part)?.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0) == sublevel {
                                rest.push(*part);
                            }
                        }
                    }
                }
                Chain::None | Chain::Front { .. } | Chain::Back { .. } => {}
            }
        }
        Ok(())
    }

    /// 8 と 16 ビットの表示モードの主面の連鎖 `ring` を、表示の層が参照し続ける。
    pub(super) fn hold(&mut self, this: u32, (front, ring): (u32, &[u32])) -> Result<(), Halt> {
        let mode = self.directdraw(this)?.display.mode;
        let depth = mode.map(|shown| Depth::of(shown.mode.2)).absent(Absent::Unset, Depth::True);
        if depth.held() {
            for at in ring {
                self.retain(ComObject(*at), 1)?;
            }
            self.directdraw_mut(this)?.display.held = Some(front);
        }
        Ok(())
    }
}
