//! GC の要求。

use sake_geom::FillRule;
use sake_num::Clamped as _;
use sake_geom::{Point, Rect};
use crate::region::Region;
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::server::id::{ContextId, FontId, PixmapId};
use crate::server::image::Paint;
use crate::server::line::{Dashes, Line};
use crate::server::resource::{Context, Function, Resource};
use crate::wire::Fields;
use super::{at_most, rectangles, values};

/// GC の属性の旗の全部 (23 個)。
pub(super) const COMPONENTS: u32 = 0x007F_FFFF;

impl Server {
    /// GC の属性の値を `context` に書く。
    pub(super) fn components(&self, mut context: Context, list: &[(u32, u32)], opcode: u8) -> Result<Context, Fail> {
        let beyond = Fail::Unsupported(Unsupported::Argument(opcode));
        for &(bit, value) in list {
            match bit {
                0 => {
                    at_most(value, 15)?;
                    context.function = Function::of(value);
                    context.paint.raster = value;
                }
                1 => context.paint.planes = value,
                2 => context.paint.foreground = value,
                3 => context.paint.background = value,
                8 => {
                    at_most(value, 3)?;
                    context.paint.solid = value == 0;
                }
                4 => context.line.width = value & 0xFFFF,
                // line-style と join-style は 0 から 2、cap-style と fill-style は 0 から 3。
                5 => {
                    at_most(value, 2)?;
                    context.line.style = value;
                }
                6 => {
                    at_most(value, 3)?;
                    context.line.cap = value;
                }
                7 => {
                    at_most(value, 2)?;
                    context.line.join = value;
                }
                9 => {
                    context.rule = FillRule::numbered(value).ok_or(Fail::Error(Code::Value, value))?;
                }
                // arc-mode と graphics-exposures は二つに一つ。
                22 => {
                    at_most(value, 1)?;
                    context.pie = value == 1;
                }
                16 => {
                    at_most(value, 1)?;
                    context.paint.exposures = value == 1;
                }
                // tile は GC と同じ深さ、stipple は深さ 1 の pixmap。塗り方は画面の木に出ないので、確かめるだけ。
                10 | 11 => {
                    // (Xorg はこの誤りの値の欄を 0 にする)
                    let pixmap = self.resources.pixmap(PixmapId(value)).ok_or(Fail::Error(Code::Pixmap, 0))?;
                    if pixmap.depth != if bit == 10 { context.depth } else { 1 } {
                        return Err(Fail::Error(Code::Match, 0));
                    }
                }
                14 => {
                    let font = FontId(value);
                    if self.resources.font(font).is_none() {
                        return Err(Fail::Error(Code::Font, value));
                    }
                    context.font = Some(font);
                }
                // subwindow-mode: IncludeInferiors (1) は子の上にも描く。
                15 => {
                    at_most(value, 1)?;
                    if value != 0 {
                        return Err(beyond);
                    }
                }
                17 => context.clip_origin.x = signed(value),
                18 => context.clip_origin.y = signed(value),
                // clip-mask: None なら切り抜かない。pixmap の形での切り抜きは扱わない。
                19 => {
                    if value == 0 {
                        context.clip = None;
                    } else if self.resources.pixmap(PixmapId(value)).is_some() {
                        return Err(beyond);
                    } else {
                        return Err(Fail::Error(Code::Pixmap, value));
                    }
                }
                20 => context.dashes.offset = u16::clamped(value & 0xFFFF),
                // dashes の値は一つの長さで、線と空きが同じ長さになる。
                21 => {
                    let [length, ..] = value.to_le_bytes();
                    if !context.dashes.set(&[length, length]) {
                        return Err(Fail::Error(Code::Value, 0));
                    }
                }
                _ => {}
            }
        }
        Ok(context)
    }

    pub(super) fn create_context(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = fields.u32()?;
        let drawable = fields.u32()?;
        let chosen = fields.u32()?;
        let list = values(fields, chosen, COMPONENTS)?;
        self.fresh(client, id)?;
        let (_, depth) = self.paintable(drawable)?;
        let context = self.components(Context { depth, function: Function::Copy, font: None, clip_origin: Point { x: 0, y: 0 }, clip: None, paint: Paint::default(), line: Line::default(), dashes: Dashes::default(), rule: FillRule::Alternate, pie: true }, &list, 55)?;
        self.resources.insert(id, Resource::Context(context));
        Ok(())
    }

    pub(super) fn change_context(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = ContextId(fields.u32()?);
        let chosen = fields.u32()?;
        let list = values(fields, chosen, COMPONENTS)?;
        let context = self.resources.context(id).cloned().ok_or(Fail::Error(Code::GContext, id.0))?;
        let context = self.components(context, &list, 56)?;
        self.resources.insert(id.0, Resource::Context(context));
        Ok(())
    }

    pub(super) fn set_clip_rectangles(&mut self, ordering: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = ContextId(fields.u32()?);
        let origin = fields.point()?;
        if !fields.remaining().is_multiple_of(8) {
            return Err(Fail::Error(Code::Length, 0));
        }
        let rects = rectangles(fields)?;
        at_most(u32::from(ordering), 3)?;
        let mut context = self.resources.context(id).cloned().ok_or(Fail::Error(Code::GContext, id.0))?;
        if !ordered(&rects, ordering) {
            return Err(Fail::Error(Code::Match, 0));
        }
        context.clip_origin = origin;
        context.clip = Some(Region::covering(&rects));
        self.resources.insert(id.0, Resource::Context(context));
        Ok(())
    }
}

/// 値の下位 16 ビットの符号付きの数 (GC の切り抜きの原点)。
fn signed(value: u32) -> i32 {
    let [low, high, _, _] = value.to_le_bytes();
    i32::from(i16::from_le_bytes([low, high]))
}

/// `SetClipRectangles` の宣言した並び (0 は順不同、1 は y の順、2 は y と x の順、3 は帯の順) に長方形が合うか
/// (Xorg の `VerifyRectOrder`)。
fn ordered(rects: &[Rect<i32>], ordering: u8) -> bool {
    rects.iter().zip(rects.iter().skip(1)).all(|(before, after)| match ordering {
        0 => true,
        1 => after.top >= before.top,
        2 => after.top > before.top || (after.top == before.top && after.left >= before.left),
        _ => {
            (after.top == before.top || after.top >= before.bottom)
                && (after.top != before.top || (after.bottom == before.bottom && after.left >= before.right))
        }
    })
}
