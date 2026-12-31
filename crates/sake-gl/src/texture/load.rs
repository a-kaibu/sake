//! テクスチャの画像を文脈に入れる (glTexImage・glTexSubImage・glColorTable の行う所)。

use sake_winapi::args::GlEnum;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::level::{At, Base, Keep, Level, Offered};
use super::palette::{Palette, Rewrite, Run};
use super::upload::{Elements, Place, Whole, Spot};
use crate::cases::GlCase;
use crate::context::Context;
use crate::error::GlError;
use crate::image::Image;
use crate::image::read::{Line, Pixels};
use crate::order::{NewLevel, NewTable, OldLevel, OldTable, Order};
use crate::pixel::Store;
use crate::shared::Shared;

#[cfg(test)]
mod tests;

/// 色の数の限り。これより多い表は、置くバイトが 64 MiB を超える。
pub(crate) const MOST: i32 = 1 << 24;

/// 下の行からの、行ごとの色。
type Texels = Vec<Vec<[f32; 4]>>;

fn colors_of(context: &Context, image: &Image, store: &Store, lines: &[Line]) -> Texels {
    lines.iter().map(|(bytes, bit)| context.change().texels(image, store, bytes, *bit, image.width)).collect()
}

fn filled(whole: &Whole, rows: &[Vec<[f32; 4]>], given: Offered) -> Level {
    let mut level = Level::new(whole.looks);
    for (row, colors) in (0..).zip(rows) {
        level.put(At { column: 0, row }, colors, given);
    }
    level
}

fn numbered(context: &Context, whole: &Whole, image: &Image, store: &Store, lines: &[Line]) -> Level {
    let mut level = Level::new(whole.looks);
    let rows = lines.iter().map(|(bytes, bit)| context.change().indices(image, store, bytes, *bit, image.width)).collect();
    for (row, indices) in (0..).zip(trimmed(rows, whole.margin)) {
        level.put_indices(At { column: 0, row }, &indices);
    }
    level
}

/// 画像の行 `rows` から、左右 `across` と上下 `up` の縁を除く。
fn trimmed<T>(rows: Vec<Vec<T>>, [across, up]: [u32; 2]) -> Vec<Vec<T>> {
    let (across, up) = (crate::number::index(across), crate::number::index(up));
    let high = rows.len().saturating_sub(up.saturating_mul(2));
    rows.into_iter().skip(up).take(high).map(|row| {
        let wide = row.len().saturating_sub(across.saturating_mul(2));
        row.into_iter().skip(across).take(wide).collect()
    }).collect()
}

impl Context {
    /// `made` の誤りを残す。
    pub(crate) fn noted<T>(&mut self, made: Result<T, GlError>) -> Option<T> {
        match made {
            Ok(done) => Some(done),
            Err(error) => {
                self.record(error);
                None
            }
        }
    }

    /// 番号の面の文脈で、番号からの画像を `size` の大きさに作れないことを確かめる。
    ///
    /// # Errors
    ///
    /// 番号の面の文脈で、番号からの画像を作る。
    pub fn colored(&mut self, image: Option<&Image>, Size { width, height }: Size<u32>) -> Result<(), Halt> {
        if width != 0 && height != 0 && self.takes_numbers(image) {
            return Err(Halt::Refused(GlCase::NumberedTexels.into()));
        }
        Ok(())
    }

    /// 面の行 `rows` (下から) の色を、新しい画像 `whole` にする (glCopyTexImage)。
    pub fn copy_into(&mut self, shared: &mut Shared, target: super::Target, whole: &Whole, rows: &[Vec<[f32; 4]>]) {
        let level = filled(whole, rows, self.offered(None));
        self.load_texture(shared, target, whole, level);
    }

    /// 画像を受け取る呼び出し `order` を行う。他の呼び出しは何もしない。
    ///
    /// # Errors
    ///
    /// 読めない番地か、扱わない使い方。
    pub fn apply_image(&mut self, shared: &mut Shared, order: &Order) -> Result<(), Halt> {
        match order {
            Order::LoadTexture(new, kind, kept) => self.load_image(shared, *new, *kind, kept.as_ref().map(Pixels::Kept)),
            Order::PutTexture(old, kind, kept) => self.replace_image(shared, *old, *kind, Pixels::Kept(kept)),
            Order::ColorTable(new, kind, kept) => self.load_palette(shared, *new, *kind, kept.as_ref().map(Pixels::Kept)),
            Order::ColorSubTable(old, kind, kept) => self.replace_palette(shared, *old, *kind, Pixels::Kept(kept)),
            Order::Mipmap(target) => self.generate_mipmap(shared, GlEnum(*target)),
            Order::Set(_) | Order::Stipple(_) | Order::PixelMap(..) | Order::Prioritize(..) | Order::UseProgram(_) | Order::Uniform(_) | Order::ListBase(_) | Order::Raise(_) | Order::Refuse(_) | Order::RasterAt(_)
            | Order::Rectangle(_) | Order::End | Order::Batch(..) | Order::Clear(_) | Order::Accum(..) | Order::CopyPixels(..) | Order::Blit(_) | Order::DrawPixels(..) | Order::DrawBits(..) | Order::CopyTexture(..)
            | Order::CopyTexturePart(..) | Order::Call(_) | Order::Calls(_) => Ok(()),
        }
    }

    /// 新しい画像を置くか、置けるかを確かめる (glTexImage)。
    pub(crate) fn load_image(&mut self, shared: &mut Shared, NewLevel { target, word, level, internal, size }: NewLevel, kind: [u32; 2], from: Option<Pixels<'_, '_>>) -> Result<(), Halt> {
        let made = self.outside().and_then(|()| {
            // 画素の変え方は、引数を断る前に確かめる。
            self.settle_transfer();
            Whole::given(target, Spot { word, level }, internal, size, kind.into(), self.groups.sides())
        });
        let Some((whole, image)) = self.noted(made) else { return Ok(()) };
        let mut lines = Vec::new();
        let mut store = Store::START;
        if let Some(mut from) = from {
            store = from.store();
            if matches!(whole.place, Place::Bound(_)) {
                self.colored(Some(&image), Size { width: whole.looks.width, height: whole.looks.height })?;
                let order = self.hurried(&image, whole.looks.internal.keep);
                lines = from.lines(order.as_deref(), &image)?;
            }
        }
        self.settle_transfer();
        match whole.place {
            Place::Proxy(proxy) => self.try_texture(proxy, &whole),
            Place::Bound(target) => {
                let level = if whole.looks.internal.base == Base::Index {
                    numbered(self, &whole, &image, &store, &lines)
                } else {
                    filled(&whole, &trimmed(colors_of(self, &image, &store, &lines), whole.margin), self.offered(Some(&image)))
                };
                self.load_texture(shared, target, &whole, level);
            }
        }
        Ok(())
    }

    /// 画像の一部を替える (glTexSubImage)。
    pub(crate) fn replace_image(&mut self, shared: &mut Shared, OldLevel { target, word, level, rect }: OldLevel, kind: [u32; 2], mut from: Pixels<'_, '_>) -> Result<(), Halt> {
        let given = self.outside().and_then(|()| self.given_part(shared, target, Spot { word, level }, rect, Elements::from(kind)));
        let Some((part, image)) = self.noted(given) else { return Ok(()) };
        self.colored(Some(&image), Size { width: part.width, height: part.height })?;
        let order = self.hurried(&image, part.keep);
        let lines = from.lines(order.as_deref(), &image)?;
        let store = from.store();
        self.settle_transfer();
        if part.indexed {
            for (row, (bytes, bit)) in (0..).zip(&lines) {
                let indices = self.change().indices(&image, &store, bytes, *bit, image.width);
                self.put_texture_indices(shared, &part, row, &indices);
            }
        } else {
            let given = self.offered(Some(&image));
            for (row, colors) in (0..).zip(colors_of(self, &image, &store, &lines)) {
                self.put_texture(shared, &part, row, &colors, given);
            }
        }
        Ok(())
    }

    /// 色の表を置くか、置けるかを確かめる (glColorTableEXT)。
    pub(crate) fn load_palette(&mut self, shared: &mut Shared, NewTable { word, internal, width }: NewTable, kind: [u32; 2], from: Option<Pixels<'_, '_>>) -> Result<(), Halt> {
        let made = self.outside().and_then(|()| {
            self.settle_transfer();
            self.given_table(word, super::palette::Shaped { internal, width }, Elements::from(kind))
        });
        let Some(whole) = self.noted(made) else { return Ok(()) };
        match whole.place {
            Place::Proxy(proxy) => self.try_table(proxy, whole.shape),
            Place::Bound(target) => {
                if width > MOST {
                    return Err(Halt::Refused(GlCase::TableTooWide.into()));
                }
                let Some(mut from) = from else { return Ok(()) };
                let order = self.hurried(&whole.image, Keep::Bytes);
                let lines = from.lines(order.as_deref(), &whole.image)?;
                let store = from.store();
                self.settle_transfer();
                let mut colors = whole.shape.blank();
                let given = self.offered(Some(&whole.image));
                for (row, line) in (0..).zip(colors_of(self, &whole.image, &store, &lines)) {
                    colors.put(At { column: 0, row }, &line, given);
                }
                self.load_table(shared, target, Palette::new(whole.shape.word, colors));
            }
        }
        Ok(())
    }

    /// 色の表の一部を替える (glColorSubTableEXT)。
    pub(crate) fn replace_palette(&mut self, shared: &mut Shared, OldTable { word, start, count }: OldTable, kind: [u32; 2], mut from: Pixels<'_, '_>) -> Result<(), Halt> {
        self.settle_transfer();
        let found = self.table_part(shared, word, Run { start, count }, Elements::from(kind));
        let (target, start, image) = match self.noted(found).absent(Absent::Unset, Rewrite::Nothing) {
            Rewrite::Nothing => return Ok(()),
            Rewrite::Outside => return Err(Halt::Refused(GlCase::TableOutside.into())),
            Rewrite::Put { target, start, image } => (target, start, image),
        };
        let order = self.hurried(&image, Keep::Bytes);
        let lines = from.lines(order.as_deref(), &image)?;
        let store = from.store();
        self.settle_transfer();
        let given = self.offered(Some(&image));
        for line in colors_of(self, &image, &store, &lines) {
            self.put_table(shared, target, start, &line, given);
        }
        Ok(())
    }
}
