//! glReadPixels の本体: 面の窓の中の画素を画像にし、ゲストへ書く。

use sake_geom::Span;
use sake_mem::guest::Va;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::super::job::{Reading, read_image};
use crate::context::Context;
use crate::driver::calls::Wgl;
use crate::frame::Frame;
use crate::frame::read::{Overlap, Reader, Stretch};
use crate::image::{Packing, Piece};
use crate::memory::Twice;
use crate::number::{index, word};
use crate::transfer::Change;
use crate::view::View;

/// 読んだ画素の、書く所ごとのバイトと、残すビットのある画素の値。
pub type Written = Vec<(Piece, Vec<u8>, Vec<u8>)>;

/// glReadPixels の書くもの。窓の中の画素だけ。
pub fn taken(context: &Context, frame: &Frame, reading: Reading) -> Written {
    let Ok(image) = read_image(context, reading) else { return Vec::new() };
    let store = context.pack;
    let ([x, y], sake_geom::Size { width: wide, height: high }) = (reading.corner, frame.size());
    let (columns, rows) = (Overlap::new(Stretch { origin: x, size: image.width }, wide), Overlap::new(Stretch { origin: y, size: image.height }, high));
    let reader = Reader { frame, side: context.groups.read, change: Change { transfer: &context.groups.transfer, maps: &context.maps } };
    let window = columns.windows();
    (0..if columns.count == 0 { 0 } else { rows.count })
        .map(|row| {
            let piece = image.piece(&store, rows.image_at(row), Span { start: columns.image, len: columns.count });
            // 一画素が一ビットの画像は、同じバイトの他のビットを残すので、書いてよい所と値の二つを作る。
            let fill = |byte: u8| {
                let mut bytes = vec![byte; index(word(piece.len))];
                reader.row(&image, &store, rows.window_at(row), window.clone(), &mut bytes, piece.bit);
                bytes
            };
            (piece, fill(0), if image.packing == Packing::Bits { fill(u8::MAX) } else { Vec::new() })
        })
        .collect()
}

/// 読んだ画素 `written` をゲストの `reading` の番地へ書く。
pub fn store(state: &mut Wgl<'_>, reading: Reading, written: Written) -> Result<(), Halt> {
    let Some(image) = state.driver.current_state(state.thread).and_then(|(context, _)| read_image(context, reading).ok()) else { return Ok(()) };
    for (piece, bytes, kept) in written {
        let start = piece.address(reading.out);
        if kept.is_empty() {
            View { current: None, guest: state.guest.reborrow() }.put_whole(start, &bytes, image.unit(false))?;
        } else {
            // 二つの値の違うビットは、画素の無いビット。
            write_bits(&mut state.guest, start, bytes.into_iter().zip(kept).map(|(zeros, ones)| Twice { zeros, ones }.bits()))?;
        }
    }
    Ok(())
}

/// ゲストの `start` へ `bits` を、一バイトずつ先頭から書く。初めのバイトと、残すビットのあるバイトだけを、書く前に読む。
fn write_bits(guest: &mut Guest<'_>, start: Va, bits: impl Iterator<Item = crate::memory::Bits>) -> Result<(), Halt> {
    for (at, bits) in (0..).zip(bits) {
        let kept = bits.kept;
        let to = Va::new(crate::memory::Places::bytes(start.get()).at(at));
        let held = if kept == 0 && at != 0 { 0 } else { u8::from_le_bytes(guest.read::<1>(to)?) };
        guest.write(to, &[bits.over(held)])?;
    }
    Ok(())
}
