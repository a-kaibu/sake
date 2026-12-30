//! 多角形の模様を置く関数と読む関数 (glPolygonStipple・glGetPolygonStipple)。

use sake_geom::Span;
use sake_mem::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::image::{Image, Packing, Piece, PixelFormat};
use crate::memory::{Bits, Places};
use crate::number::{index, word};
use crate::order::Order;
use crate::order::perform::Makes;
use crate::view::View;

#[cfg(test)]
mod tests;

/// 32 × 32 の 1 ビットの画像。
const PATTERN: Image = Image { width: 32, height: 32, format: PixelFormat::ColorIndex, packing: Packing::Bits };

/// 画像の先頭 `base` からの、一行の一部 `piece` の番地 (32 ビットで回る)。
const fn place(base: Va, piece: &Piece) -> Va {
    Va::new(Places::bytes(base.get()).wrapped(piece.at))
}

/// `glPolygonStipple(mask)`。模様は呼び出したときに、下の行から読む。
#[derive(Debug)]
pub struct PolygonStipple;

impl Makes for PolygonStipple {
    type Args = (Va,);

    fn make(mut state: View<'_>, (from,): (Va,)) -> Result<Option<Order>, Halt> {
        let Some(store) = state.taken(|context| Ok(context.unpack)) else { return Ok(None) };
        let mut pattern = [0u32; 32];
        for (row, bits) in (0..).zip(&mut pattern) {
            let piece = PATTERN.piece(&store, row, Span { start: 0, len: 32 });
            let bytes = state.guest.read_vec(place(from, &piece), index(word(piece.len)))?;
            *bits = store.gathered(&bytes, usize::from(piece.bit));
        }
        Ok(Some(Order::Stipple(pattern)))
    }
}

/// `glGetPolygonStipple(mask)`。
///
/// # Errors
///
/// 触れられない番地がある。その前のバイトまでは書いてある。
pub fn get_polygon_stipple(mut state: View<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    let Some((store, pattern)) = state.act(|context, _| Ok((context.pack, context.groups.stipple))) else { return Ok(Answer::new(0)) };
    for (row, bits) in (0..).zip(pattern) {
        let piece = PATTERN.piece(&store, row, Span { start: 0, len: 32 });
        state.put_bits(place(out, &piece), store.scattered(bits, usize::from(piece.bit), piece.len))?;
    }
    Ok(Answer::new(0))
}

impl View<'_> {
    /// 番地 `start` へ `bits` を、一バイトずつ先頭から書く。初めのバイトと、残すビットのあるバイトだけを、書く前に読む。
    pub(crate) fn put_bits(&mut self, start: Va, bits: impl IntoIterator<Item = Bits>) -> Result<(), Halt> {
        for (at, bits) in (0..).zip(bits) {
            let to = Va::new(Places::bytes(start.get()).at(at));
            let held = if bits.kept == 0 && at != 0 {
                0
            } else {
                let [held] = self.guest.read::<1>(to)?;
                held
            };
            self.guest.write(to, &[bits.over(held)])?;
        }
        Ok(())
    }
}
