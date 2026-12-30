//! ゲストの源を持つ物への呼び出しに答える。

use super::*;

/// ゲストの作った源の上の物の CopyPixels の引数 (矩形、行の幅、大きさ、置き場)。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Call(pub Va, pub u32, pub u32, pub u32);

/// `this` がゲストの作った源の上の物なら、方法 `call` の答え。他の物なら `None`。
///
/// # 契約
/// - 拒む: CopyPixels の引数は、切り抜きは切り抜きの矩形の規則と置き場の NULL、そのままの向きは幅と高さの符号・置き場の NULL・大きさ、他の向きも同じ (行の幅は見ない)
/// - 後: 大きさは初期化のときのもの。形式・解像度 (縦横を入れ替えるなら出力先も入れ替える)・パレットと、切り抜きとそのままの向きの画素は、源の方法そのもの @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Call) -> Result<Option<Reply>, Halt>)]
pub(crate) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: Call) -> Result<Option<Reply>, Halt> {
    const API: &str = "IWICBitmapSource";
    let (source, size, turner, rect) = match object(ctx, API, this)? {
        Object::Converter(_) => return convert::answered(ctx, this, call),
        Object::GuestClipper(clipper) => (clipper.source, clipper.rect.size, None, Some(clipper.rect)),
        Object::GuestTurner(turner) => (turner.source, turner.size, Some(*turner), None),
        Object::GuestBitmap(_) => return lazy::answered(ctx, this, call).map(Some),
        Object::GuestDirect(direct) | Object::GuestDirectScaler(direct) => {
            let direct = *direct;
            return direct::answered(ctx, direct, call).map(Some);
        }
        Object::Bitmap(bitmap) => {
            let Some(source) = bitmap.guest() else { return Ok(None) };
            let Call(rect, stride, size, out) = call;
            return view::copy(ctx, source, [rect.get(), stride, size, out]).map(Some);
        }
        Object::GuestScaler(_) => {
            let Call(rect, stride, bytes, out) = call;
            return scale::copy(ctx, this, rect, Buffer { stride, size: bytes }, out).map(Some);
        }
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => return Ok(None),
    };
    let Call(asked_rect, stride, bytes, out) = call;
    let words = super::super::source::words_at(ctx, asked_rect, size)?;
    let reply = if let Some(cut) = rect {
        let part = clipped(words, size)?;
        given(Va::new(out))?;
        let shifted = cut.part(part).ok_or(Refusal::InvalidArgument)?;
        copied_from(ctx, source, [shifted.x, shifted.y, shifted.size.width, shifted.size.height], (stride, bytes, out))?
    } else {
        let turner = turner.ok_or(state("向きの変換"))?;
        let extent = rect::extent(words)?;
        given(Va::new(out))?;
        turned::holds(turner.format, extent, Space { stride, size: bytes })?;
        if turner.turn.keeps() {
            copied_from(ctx, source, words.map(i32::cast_unsigned), (stride, bytes, out))?
        } else {
            sized(ctx, source, Step::Sizing(Sizing { turner, words, out, stride }))?
        }
    };
    Ok(Some(reply))
}

/// ゲストの作った源の上の物なら、消すときに参照を返すポインタを返す順に。
///
/// # 契約
/// - 後: 持つ参照の数だけ並ぶ @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows)
pub(crate) fn held(object: &Object) -> Vec<u32> {
    let one = match object {
        Object::GuestDirect(direct) | Object::GuestDirectScaler(direct) => return direct.held().to_vec(),
        Object::GuestScaler(scaled) => return scale::held(scaled),
        Object::GuestClipper(clipper) => Some((clipper.source, 1)),
        Object::GuestTurner(turner) => Some((turner.source, 1)),
        Object::Bitmap(bitmap) => bitmap.guest().map(|source| (source, 1)),
        Object::GuestBitmap(lazy) => Some((lazy.source, 1)),
        Object::Converter(converter) => converter.outside(),
        Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => None,
    };
    one.into_iter().flat_map(|(source, count)| vec![source; count]).collect()
}
