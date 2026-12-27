//! 転送元の画素の生の値を、転送先の形式の生の値にする。

use sake_num::{Absent, OrAbsent};
use sake_winapi::step::Halt;

use super::{Mix, Placing, broken, refused};
use crate::brushing::{BLACK, transferred};
use crate::canvas::Pixels;
use crate::cases::Gdi32Case;
use crate::surface::{Depth, Quad, Rgb, from_raw, to_raw};
use crate::transfer::slot_of;

/// [`Conversion`] が覚える組の数 (8 ビットの番号は全て別の場所に入る)。
const SEEN: usize = 256;

/// 画素の形式と色表。
type Palettized<'a> = (Depth, &'a [Quad]);

/// 同じ形式 (8 ビットは同じ色表) なら生の値のまま、違えば色を通して変える ([`transferred`])。
///
/// 形式と色表の比べは作るときの一度だけで、色を通す変換は最後に見た値の答えを覚える (絵は同じ値が続くことが多く、
/// 色表の全ての色との距離を画素ごとに計算し直さない)。
pub struct Conversion<'a> {
    /// 転送元の形式と色表。
    from: Palettized<'a>,
    /// 転送先の形式と色表。
    to: Palettized<'a>,
    /// 転送元の色表の外の番号の画素の色 (`None` は扱わない)。
    outside: Option<Rgb>,
    /// 置き方。
    placing: Placing,
    /// 生の値と変えた値の組。生の値から決まる場所に置き、同じ場所の古い組は捨てる。同じ形式の変換では空。
    seen: Vec<Option<(u32, u32)>>,
}

impl<'a> Conversion<'a> {
    /// 画素 `from` から `to` への、置き方 `placing` の変換。
    #[must_use]
    pub fn new(from: &'a Pixels, to: &'a Pixels, placing: Placing) -> Conversion<'a> {
        let (from, to) = ((from.layout().depth(), from.palette()), (to.layout().depth(), to.palette()));
        let same = from.0 == to.0 && (from.0.masks().is_some() || from.1 == to.1);
        Conversion { from, to, outside: None, placing, seen: if same { Vec::new() } else { vec![None; SEEN] } }
    }

    /// メモリの DIB の画素 `from` から `to` への、置き方 `placing` の変換 (SetDIBitsToDevice と StretchDIBits)。
    ///
    /// 同じ直接色の形式なら生の値のまま、色表の番号の形式は色表が同じでも色を通し、色表の外の番号を黒にする
    /// (guest/dibdevice.golden の index8.used10)。
    #[must_use]
    pub fn of_memory(from: Palettized<'a>, to: Palettized<'a>, placing: Placing) -> Conversion<'a> {
        let same = from.0 == to.0 && from.0.masks().is_some();
        Conversion { from, to, outside: Some(BLACK), placing, seen: if same { Vec::new() } else { vec![None; SEEN] } }
    }

    /// 混ぜ方 `mix` で、生の値をそのまま写す変換か。
    #[must_use]
    pub fn keeps(&self, mix: Mix) -> bool {
        mix == Mix::Same && self.seen.is_empty()
    }

    /// 生の値 `raw` を色を通して変えた値。
    fn convert(&self, raw: u32) -> Result<u32, Halt> {
        let color = from_raw(raw, self.from.0, self.from.1).or(self.outside).ok_or(refused(Gdi32Case::PixelOutsideColorTable))?;
        match self.placing {
            Placing::Copied => transferred(color, self.from.0, self.to.0, self.to.1).map_err(refused),
            Placing::Stretched => to_raw(color, self.to.0, self.to.1).ok_or(refused(Gdi32Case::DibEmptyColorTable)),
        }
    }

    /// 生の値の並び `raws` を変えて `out` の後ろに足す。
    ///
    /// # Errors
    ///
    /// 色表の外の番号の画素と、色表が空の転送先。変えられた画素までは足してある。
    pub fn row(&mut self, raws: &[u32], out: &mut Vec<u32>) -> Result<(), Halt> {
        if self.seen.is_empty() {
            out.extend_from_slice(raws);
            return Ok(());
        }
        for &raw in raws {
            let kept = self.seen.get(slot_of(raw)).ok_or(broken("覚えた画素の場所"))?.absent(Absent::Unset, (!raw, 0));
            let value = if kept.0 == raw { kept.1 } else { self.convert(raw)? };
            *self.seen.get_mut(slot_of(raw)).ok_or(broken("覚えた画素の場所"))? = Some((raw, value));
            out.push(value);
        }
        Ok(())
    }

    /// 生の値の並び `raws` を、混ぜ方 `mix` で転送先の形式の値にして `out` の後ろに足す。白黒と色の間は [`Mix::apply`]。
    ///
    /// # Errors
    ///
    /// 同じ種類の面の間で [`Conversion::row`] の拒むもの。
    pub fn mixed(&mut self, mix: Mix, raws: &[u32], out: &mut Vec<u32>) -> Result<(), Halt> {
        if mix == Mix::Same {
            return self.row(raws, out);
        }
        out.extend(raws.iter().map(|raw| mix.apply(*raw)));
        Ok(())
    }
}
