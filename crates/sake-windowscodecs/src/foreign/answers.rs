//! ゲストの源を持つ物への呼び出しに答える。

use super::*;

/// ゲストの作った源の上の物の CopyPixels の引数 (矩形、行の幅、大きさ、置き場)。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Call(pub Va, pub u32, pub u32, pub u32);

/// `this` がゲストの作った源の上の物なら、方法 `call` の答え。他の物なら `None`。
///
/// # 契約
/// - 拒む: 各々の写しの拒み
/// - 後: 変換器・写していないビットマップ・向きを変えた写しを持つ源の上の物・大きさの変換の写し。切り抜きと向きの変換は core の `source::pixels` が写す @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Call) -> Result<Option<Reply>, Halt>)]
pub(crate) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: Call) -> Result<Option<Reply>, Halt> {
    const API: &str = "IWICBitmapSource";
    match object(ctx, API, this)? {
        Object::Converter(_) => convert::answered(ctx, this, call),
        Object::GuestBitmap(_) => lazy::answered(ctx, this, call).map(Some),
        Object::GuestDirect(direct) | Object::GuestDirectScaler(direct) => {
            let direct = *direct;
            direct::answered(ctx, direct, call).map(Some)
        }
        Object::GuestScaler(_) => {
            let Call(rect, stride, bytes, out) = call;
            scale::copy(ctx, this, rect, Buffer { stride, size: bytes }, out).map(Some)
        }
        Object::GuestClipper(_) | Object::GuestTurner(_) | Object::Bitmap(_) | Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) => Ok(None),
    }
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
