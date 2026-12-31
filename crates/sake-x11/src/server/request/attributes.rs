//! ウィンドウの属性の値の読み取り (CreateWindow と ChangeWindowAttributes)。

use crate::server::screen::Background;
use sake_num::{Clamped as _};
use crate::server::{COLORMAP, Code, Fail, Unsupported};
use crate::server::id::PixmapId;
use crate::server::resource::Resources;
use crate::server::window::{EventMask, Kept, mask};
use super::at_most;

/// ウィンドウの属性の旗の全部 (15 個)。
pub(super) const ATTRIBUTES: u32 = 0x7FFF;
/// `InputOnly` のウィンドウが持てる属性 (win-gravity・override-redirect・event-mask・do-not-propagate・cursor)。
pub(super) const INPUT_ONLY_ATTRIBUTES: u32 = 0x5A20;
/// 属性の値を確かめて、ウィンドウに残すもの。
#[derive(Clone, Debug, Default)]
pub(super) struct Attributes {
    pub(super) events: Option<EventMask>,
    pub(super) do_not_propagate: Option<EventMask>,
    pub(super) override_redirect: Option<bool>,
    /// 0 は親から写す。
    pub(super) colormap: Option<u32>,
    pub(super) background: Option<Background>,
    /// 指定された属性のうち、残して返すもの。
    pub(super) kept: Vec<Keep>,
}

/// `Kept` の欄の一つを書き換える値。
#[derive(Clone, Copy, Debug)]
pub(super) enum Keep {
    BitGravity(u8),
    WinGravity(u8),
    BackingStore(u8),
    BackingPlanes(u32),
    BackingPixel(u32),
    SaveUnder(u8),
}

impl Keep {
    pub(super) const fn apply(self, mut kept: Kept) -> Kept {
        match self {
            Keep::BitGravity(value) => kept.bit_gravity = value,
            Keep::WinGravity(value) => kept.win_gravity = value,
            Keep::BackingStore(value) => kept.backing_store = value,
            Keep::BackingPlanes(value) => kept.backing_planes = value,
            Keep::BackingPixel(value) => kept.backing_pixel = value,
            Keep::SaveUnder(value) => kept.save_under = value,
        }
        kept
    }
}

/// 属性の pixmap。ウィンドウと同じ深さ 24 のものだけ使える。
fn backdrop(resources: &Resources, value: u32) -> Result<(), Fail> {
    let pixmap = resources.pixmap(PixmapId(value)).ok_or(Fail::Error(Code::Pixmap, value))?;
    if pixmap.depth == 24 { Ok(()) } else { Err(Fail::Error(Code::Match, 0)) }
}

pub(super) fn attributes(resources: &Resources, list: &[(u32, u32)], opcode: u8) -> Result<Attributes, Fail> {
    let mut found = Attributes::default();
    for &(bit, value) in list {
        match bit {
            // background-pixmap: None (0)・ParentRelative (1) か pixmap。border-pixmap: CopyFromParent (0) か pixmap。
            0 => {
                if value > 1 {
                    backdrop(resources, value)?;
                }
                found.background = Some(if value == 0 { Background::None } else { Background::Pattern });
            }
            // background-pixel は、background-pixmap の後で効く。
            1 => found.background = Some(Background::Pixel(value & 0x00FF_FFFF)),
            2 if value != 0 => backdrop(resources, value)?,
            4 | 5 => {
                at_most(value, 10)?;
                let gravity = u8::clamped(value);
                found.kept.push(if bit == 4 { Keep::BitGravity(gravity) } else { Keep::WinGravity(gravity) });
            }
            6 => {
                at_most(value, 2)?;
                found.kept.push(Keep::BackingStore(u8::clamped(value)));
            }
            7 => found.kept.push(Keep::BackingPlanes(value)),
            8 => found.kept.push(Keep::BackingPixel(value)),
            9 => {
                at_most(value, 1)?;
                found.override_redirect = Some(value == 1);
            }
            10 => {
                at_most(value, 1)?;
                found.kept.push(Keep::SaveUnder(u8::clamped(value)));
            }
            11 => {
                let events = EventMask(value);
                if !events.within(mask::ALL) {
                    return Err(Fail::Error(Code::Value, value));
                }
                // ウィンドウマネージャの横取りと KeymapNotify は扱わない。
                if events.intersects(mask::RESIZE_REDIRECT.or(mask::SUBSTRUCTURE_REDIRECT).or(mask::KEYMAP)) {
                    return Err(Fail::Unsupported(Unsupported::Argument(opcode)));
                }
                found.events = Some(events);
            }
            12 => {
                if !EventMask(value).within(mask::PROPAGATABLE) {
                    return Err(Fail::Error(Code::Value, value));
                }
                found.do_not_propagate = Some(EventMask(value));
            }
            13 => {
                if value != 0 && value != COLORMAP && !resources.colormap(value) {
                    return Err(Fail::Error(Code::Colormap, value));
                }
                found.colormap = Some(value);
            }
            14 if value != 0 && !resources.cursor(value) => return Err(Fail::Error(Code::Cursor, value)),
            _ => {}
        }
    }
    Ok(found)
}
