//! 並べた呼び出しを一つずつ進める。

use sake_float::Single;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use super::{Answered, Given, Method, Next, Request, Screen, Stepped};
use crate::matrix;
use crate::projection::{self, Depth, Hand, Span};
use crate::sprite::calls::{After, Argument, Item, Object, begin};
use crate::sprite::{Sprite, Sprites};

/// IDirect3D9 の CheckDeviceFormat の欄。
const CHECK_DEVICE_FORMAT: u32 = 10;
/// D3DUSAGE_QUERY_POSTPIXELSHADER_BLENDING と D3DUSAGE_RENDERTARGET。
const BLENDED_TARGET: u32 = 0x0008_0001;

/// `sprite` の次の呼び出し。残りが無ければ `None`。最後の Release の後のスプライトは忘れる。
pub fn pop(sprites: &mut Sprites, address: u32) -> Option<(Method, After)> {
    let sprite = sprites.each.get_mut(&address)?;
    let Item { object, slot, args, after } = sprite.script.pop()?;
    let args = args
        .into_iter()
        .map(|argument| match argument {
            Argument::Value(value) => Given::Value(value),
            Argument::Block(bytes) => Given::Block(bytes),
            Argument::Of(object) => Given::Value(object.address(sprite)),
        })
        .collect();
    let object = object.address(sprite);
    let over = sprite.references == 0 && sprite.script.is_empty();
    if over {
        sprites.each.remove(&address);
    }
    Some((Method { object, slot, args, frees: over.then_some(address) }, after))
}

/// 呼んでいるスプライトと、終わりに答える値。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turn {
    /// スプライト。
    pub(crate) sprite: u32,
    /// 答え。
    pub(crate) answer: u32,
}

/// 次の呼び出しを頼むか、答える。
pub(crate) fn advance(sprites: &mut Sprites, turn: Turn) -> Step<Request, Next> {
    let Turn { sprite, answer } = turn;
    match pop(sprites, sprite) {
        Some((method, after)) => Step::Ask(Request::Call(method), Next { sprite, after, answer }),
        None => Step::Done(Answer::new(answer)),
    }
}

/// 読み戻した最初の中身の `at` 番目の語。
fn word(reply: &Answered, at: usize) -> u32 {
    reply.contents.first().and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0)
}

/// 頂点の宣言の呼び出しは中身を二つ置くので、最後の中身の最初の語。
fn last_word(reply: &Answered) -> u32 {
    reply.contents.last().and_then(|block| block.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0)
}

/// 次に呼ぶものを足す。
fn follow(sprite: &mut Sprite, item: Item) {
    sprite.script.push(item);
}

/// 呼び出しが戻った後。
///
/// # Errors
///
/// ゲストのメモリに書けないか、計算の環境が無い。
pub(crate) fn resume(mut screen: Screen<'_>, next: Next, reply: &Answered) -> Stepped {
    let address = if next.sprite == 0 { screen.sprites.newest } else { next.sprite };
    let mut answer = next.answer;
    let floats = screen.floats;
    let Some(sprite) = screen.sprites.each.get_mut(&address) else { return Ok(Step::Done(Answer::new(answer))) };
    match next.after {
        After::Nothing => {}
        After::Factory => sprite.factory = word(reply, 0),
        After::Declaration => sprite.declaration = last_word(reply),
        After::Caps => {
            sprite.adapter.kind = word(reply, 0);
            sprite.caps.comparisons = word(reply, 13);
            sprite.caps.filters = word(reply, 16);
            sprite.caps.anisotropy = word(reply, 27);
        }
        After::Creation => {
            sprite.adapter.number = word(reply, 0);
        }
        After::Target => sprite.surface = word(reply, 0),
        After::TargetFormat => sprite.adapter.target = word(reply, 0),
        After::DisplayFormat => {
            sprite.adapter.display = word(reply, 3);
            let adapter = sprite.adapter;
            follow(sprite, Item::values(Object::Factory, CHECK_DEVICE_FORMAT, &[adapter.number, adapter.kind, adapter.display, BLENDED_TARGET, 1, adapter.target]));
        }
        After::Publish(out) => screen.guest.write(Va::new(out), &address.to_le_bytes())?,
        After::GiveDevice(out) => screen.guest.write(Va::new(out), &sprite.device.to_le_bytes())?,
        After::IndexBuffer => sprite.resources.indices = word(reply, 0),
        After::IndexLocked => screen.guest.write(Va::new(word(reply, 0)), &begin::index_bytes())?,
        After::VertexBuffer => {
            if reply.result.cast_signed() < 0 {
                sprite.script.clear();
                sprite.begun = None;
                answer = reply.result;
            } else {
                sprite.resources.vertices = word(reply, 0);
            }
        }
        After::Recorded => sprite.resources.blocks.push(word(reply, 0)),
        After::Viewport => {
            let floats = floats.ok_or(Halt::Refused(super::SpriteCase::UnmaskedFloats.into()))?;
            let half = floats.single(0x3F00_0000);
            let [x, y, width, height] = [0, 1, 2, 3].map(|at| floats.count(word(reply, at)));
            let (left, top) = (x + half, y + half);
            let spans = [Span { low: left, high: left + width }, Span { low: top + height, high: top }];
            let depth = Depth { near: floats.zero(), far: floats.one() };
            let mut shown = matrix::flat(projection::parallel_sides(floats, Hand::Left, spans, depth)).map(Single::bits);
            // 近い面が 0 の奥行きの平行移動は、Windows では正の 0。
            let [.., shift, _] = &mut shown;
            *shift = 0;
            follow(sprite, begin::projection(&shown));
        }
        After::VertexLocked { offset, bytes } => screen.guest.write(Va::new(word(reply, 0)).wrapping_add(offset), &bytes)?,
        After::TextureSize(texture) => {
            let size = [word(reply, 6), word(reply, 7)];
            sprite.described = Some((texture, size));
            if let Some(quad) = sprite.queue.last_mut() {
                quad.size = size;
            }
        }
    }
    Ok(advance(screen.sprites, Turn { sprite: address, answer }))
}
