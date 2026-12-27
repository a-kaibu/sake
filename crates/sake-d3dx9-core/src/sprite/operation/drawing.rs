//! Begin、Draw、Flush、End、OnLostDevice、OnResetDevice。

use sake_float::Floats;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, Color, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::object::run;
use super::{Begun, Function, INVALIDCALL, Screen};
use crate::sprite::calls::{ADD_REF, After, Argument, Item, Object, begin, flush, lifetime};
use crate::sprite::geometry::{Placing, Quad, Source, effective};
use crate::sprite::{Modes, Sprite};

/// IDirect3DTexture9 の GetLevelDesc の欄と D3DSURFACE_DESC のバイト数。
const GET_LEVEL_DESC: u32 = 17;
const DESC_BYTES: usize = 32;

/// ID3DXSprite::Begin。
pub struct Begin;

impl Function for Begin {
    type Args = (ComObject, Flags);

    fn begin(screen: &mut Screen<'_>, (this, flags): Self::Args) -> Result<Begun, Halt> {
        let sprite = screen.sprite(this.0)?;
        if sprite.begun.is_some() {
            return Ok(Begun::Answer(INVALIDCALL));
        }
        let modes = Modes(flags.0);
        sprite.begun = Some(modes);
        if sprite.resources.vertices == 0 {
            sprite.resources.blocks.clear();
        }
        let mut items = begin::resources(sprite.caps, &sprite.resources);
        items.extend(begin::enter(modes));
        Ok(run(sprite, this.0, items, 0))
    }
}

/// 番地 `at` の `N` 語 (NULL は `None`)。
fn words_at<const N: usize, const BYTES: usize>(screen: &mut Screen<'_>, at: Va) -> Result<Option<[u32; N]>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let bytes: [u8; BYTES] = screen.guest.read(at)?;
    let mut words = [0; N];
    for (to, from) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *to = u32::from_le_bytes(*from);
    }
    Ok(Some(words))
}

/// ID3DXSprite::Draw。
pub struct Draw;

impl Function for Draw {
    type Args = (ComObject, ComObject, Va, Va, Va, Color);

    fn begin(screen: &mut Screen<'_>, (this, texture, rect, center, position, color): Self::Args) -> Result<Begun, Halt> {
        if screen.sprite(this.0)?.begun.is_none() || texture.0 == 0 {
            return Ok(Begun::Answer(INVALIDCALL));
        }
        let source = words_at::<4, 16>(screen, rect)?.map(|[left, top, right, bottom]| Source { left: left.cast_signed(), top: top.cast_signed(), right: right.cast_signed(), bottom: bottom.cast_signed() });
        let center = words_at::<3, 12>(screen, center)?.absent(Absent::Omitted, [0; 3]);
        let position = words_at::<3, 12>(screen, position)?.absent(Absent::Omitted, [0; 3]);
        queue(screen, this.0, Queued { texture: texture.0, source, center, position, color: color.0 })
    }
}

/// 一回の Draw の引数。
#[derive(Clone, Copy, Debug)]
pub struct Queued {
    /// テクスチャ (0 でない)。
    pub texture: u32,
    /// テクスチャの中の範囲。
    pub source: Option<Source>,
    /// 中心の浮動小数点数のビット。
    pub center: [u32; 3],
    /// 位置の浮動小数点数のビット。
    pub position: [u32; 3],
    /// D3DCOLOR。
    pub color: u32,
}

/// Begin した `this` に一つ積む。Begin していなければ D3DERR_INVALIDCALL。
///
/// # Errors
///
/// `this` がスプライトでない。
pub fn queue(screen: &mut Screen<'_>, this: u32, given: Queued) -> Result<Begun, Halt> {
    let Some(modes) = screen.sprite(this)?.begun else { return Ok(Begun::Answer(INVALIDCALL)) };
    let Queued { texture, source, center, position, color } = given;
    let sprite = screen.sprite(this)?;
    let cached = sprite.described.filter(|(known, _)| *known == texture);
    let mut items = Vec::new();
    if cached.is_none() {
        items.push(Item::then(Object::At(texture), GET_LEVEL_DESC, vec![Argument::Value(0), Argument::Block(vec![0; DESC_BYTES])], After::TextureSize(texture)));
    }
    if !modes.any(Modes::NO_ADD_REF) {
        items.push(Item::values(Object::At(texture), ADD_REF, &[]));
    }
    let size = cached.map(|(_, size)| size).absent(Absent::Unset, [0; 2]);
    let transform = sprite.transform.and_then(effective);
    sprite.queue.push(Quad { texture, size, source, center, position, color, transform });
    Ok(run(sprite, this, items, 0))
}

/// 積んだものを描く呼び出し。
fn drawn(sprite: &mut Sprite, floats: Floats, modes: Modes) -> Vec<Item> {
    let sized = sprite.transform.is_some() || sprite.world_view.is_some();
    let placing = Placing { floats, modes, world_view: sprite.world_view, sized };
    flush::flush(sprite, placing)
}

/// Begin した `this` に `items` の呼び出しを並べる。Begin していなければ D3DERR_INVALIDCALL。
fn drawing(screen: &mut Screen<'_>, this: u32, items: impl FnOnce(&mut Sprite, Floats, Modes) -> Vec<Item>) -> Result<Begun, Halt> {
    let Some(modes) = screen.sprite(this)?.begun else { return Ok(Begun::Answer(INVALIDCALL)) };
    let floats = screen.floats()?;
    let sprite = screen.sprite(this)?;
    let items = items(sprite, floats, modes);
    Ok(run(sprite, this, items, 0))
}

/// ID3DXSprite::Flush。
pub struct Flush;

impl Function for Flush {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        drawing(screen, this.0, drawn)
    }
}

/// ID3DXSprite::End。
pub struct End;

impl Function for End {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        drawing(screen, this.0, |sprite, floats, modes| {
            let mut items = if sprite.queue.is_empty() { Vec::new() } else { drawn(sprite, floats, modes) };
            items.extend(begin::leave(modes));
            sprite.begun = None;
            sprite.described = None;
            items
        })
    }
}

/// ID3DXSprite::OnLostDevice。
pub struct OnLostDevice;

impl Function for OnLostDevice {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let sprite = screen.sprite(this.0)?;
        let items = lifetime::lost(sprite);
        Ok(run(sprite, this.0, items, 0))
    }
}

/// ID3DXSprite::OnResetDevice。
pub struct OnResetDevice;

impl Function for OnResetDevice {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let sprite = screen.sprite(this.0)?;
        Ok(run(sprite, this.0, lifetime::reset(), 0))
    }
}
