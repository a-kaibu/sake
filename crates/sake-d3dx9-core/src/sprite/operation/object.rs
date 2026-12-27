//! D3DXCreateSprite、IUnknown の方法、装置の出し入れ、変換の行列。

use sake_float::Single;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Answered, Begun, Function, INVALIDCALL, Next, Request, Screen, Stepped, script};
use crate::matrix;
use crate::sprite::calls::{self, ADD_REF, After, Item, Object, lifetime};
use crate::sprite::{IDENTITY, Sprite, WorldView, Words};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown。
const IID_UNKNOWN: [u32; 4] = [0, 0, 0x0000_00C0, 0x4600_0000];
/// IID_ID3DXSprite {BA0B762D-7D28-43EC-B9DC-2F84443B0614}。
const IID_SPRITE: [u32; 4] = [0xBA0B_762D, 0x43EC_7D28, 0x842F_DCB9, 0x1406_3B44];

/// 呼ぶものを、次に呼ぶ順の逆に並べる。
fn install(sprite: &mut Sprite, mut items: Vec<Item>) {
    items.reverse();
    sprite.script = items;
}

/// D3DXCreateSprite。一手目は、呼び出しの列を並べた新しいスプライトを作る頼み。
pub struct Create;

impl Operation for Create {
    type Args = (ComObject, Va);
    type State<'a> = Screen<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(_: Screen<'_>, (device, out): Self::Args) -> Stepped {
        if device.0 == 0 || out.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let mut sprite = Sprite { device: device.0, references: 1, ..Sprite::default() };
        install(&mut sprite, lifetime::create(out.get()));
        Ok(Step::Ask(Request::Create(Box::new(sprite)), Next { sprite: 0, after: After::Nothing, answer: 0 }))
    }

    fn resume(screen: Screen<'_>, next: Next, reply: Answered) -> Stepped {
        script::resume(screen, next, &reply)
    }
}

/// 呼び出し `items` を並べて、終わったら `answer`。
pub(super) fn run(sprite: &mut Sprite, this: u32, items: Vec<Item>, answer: u32) -> Begun {
    install(sprite, items);
    Begun::Run { sprite: this, answer }
}

/// ID3DXSprite::QueryInterface。
pub struct QueryInterface;

impl Function for QueryInterface {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, (this, iid, out): Self::Args) -> Result<Begun, Halt> {
        screen.sprite(this.0)?;
        let bytes: [u8; 16] = screen.guest.read(iid)?;
        let mut wanted = [0; 4];
        for (to, from) in wanted.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *to = u32::from_le_bytes(*from);
        }
        if wanted != IID_UNKNOWN && wanted != IID_SPRITE {
            screen.guest.write(out, &[0; 4])?;
            return Ok(Begun::Answer(E_NOINTERFACE));
        }
        screen.guest.write(out, &this.0.to_le_bytes())?;
        let sprite = screen.sprite(this.0)?;
        sprite.references = sprite.references.saturating_add(1);
        Ok(Begun::Answer(0))
    }
}

/// ID3DXSprite::AddRef。
pub struct AddRef;

impl Function for AddRef {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let sprite = screen.sprite(this.0)?;
        sprite.references = sprite.references.saturating_add(1);
        Ok(Begun::Answer(sprite.references))
    }
}

/// ID3DXSprite::Release。
pub struct Release;

impl Function for Release {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let sprite = screen.sprite(this.0)?;
        sprite.references = sprite.references.saturating_sub(1);
        let left = sprite.references;
        if left != 0 {
            return Ok(Begun::Answer(left));
        }
        let items = lifetime::destroy(sprite);
        Ok(run(sprite, this.0, items, 0))
    }
}

/// ID3DXSprite::GetDevice。
pub struct GetDevice;

impl Function for GetDevice {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Result<Begun, Halt> {
        let sprite = screen.sprite(this.0)?;
        if out.get() == 0 {
            return Ok(Begun::Answer(INVALIDCALL));
        }
        let items = vec![Item::then(Object::Device, ADD_REF, Vec::new(), After::GiveDevice(out.get()))];
        Ok(run(sprite, this.0, items, 0))
    }
}

/// ID3DXSprite::GetTransform。
pub struct GetTransform;

impl Function for GetTransform {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Result<Begun, Halt> {
        let words = screen.sprite(this.0)?.transform.absent(Absent::Unset, IDENTITY);
        if out.get() == 0 {
            return Ok(Begun::Answer(INVALIDCALL));
        }
        screen.guest.write(out, &calls::bytes_of(&words))?;
        Ok(Begun::Answer(0))
    }
}

/// 番地 `at` の行列 (NULL は `None`)。
fn matrix_at(screen: &mut Screen<'_>, at: Va) -> Result<Option<Words>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let bytes: [u8; 64] = screen.guest.read(at)?;
    let mut words = IDENTITY;
    for (to, from) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *to = u32::from_le_bytes(*from);
    }
    Ok(Some(words))
}

/// ID3DXSprite::SetTransform。
pub struct SetTransform;

impl Function for SetTransform {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, at): Self::Args) -> Result<Begun, Halt> {
        screen.sprite(this.0)?;
        let Some(words) = matrix_at(screen, at)? else { return Ok(Begun::Answer(INVALIDCALL)) };
        screen.sprite(this.0)?.transform = Some(words);
        Ok(Begun::Answer(0))
    }
}

/// SetWorldViewLH と RH。NULL の行列は単位行列。
fn set_world_view(screen: &mut Screen<'_>, (this, world, view): (ComObject, Va, Va), right_handed: bool) -> Result<Begun, Halt> {
    screen.sprite(this.0)?;
    let floats = screen.floats()?;
    let world = matrix_at(screen, world)?.absent(Absent::Omitted, IDENTITY);
    let view = matrix_at(screen, view)?.absent(Absent::Omitted, IDENTITY);
    let product = matrix::multiply(&matrix::read(floats, world), &matrix::read(floats, view));
    let product = matrix::flat(product).map(Single::bits);
    screen.sprite(this.0)?.world_view = Some(WorldView { product, right_handed });
    Ok(Begun::Answer(0))
}

/// ID3DXSprite::SetWorldViewRH。
pub struct SetWorldViewRh;

impl Function for SetWorldViewRh {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Result<Begun, Halt> {
        set_world_view(screen, args, true)
    }
}

/// ID3DXSprite::SetWorldViewLH。
pub struct SetWorldViewLh;

impl Function for SetWorldViewLh {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Result<Begun, Halt> {
        set_world_view(screen, args, false)
    }
}
