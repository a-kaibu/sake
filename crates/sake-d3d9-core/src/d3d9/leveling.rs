//! テクスチャの段への方法: GetType・GetLevelCount・GetLevelDesc と、段の面と立体の段を渡す方法。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{ComObject, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::calling::{Calling, raise_words, stopped, write_words};
use super::lookup::{texture, texture_mut};
use super::object::{Kind, Surface, VolumeLevel};
use super::setting::vertex::NewImplied;
use super::texture::{Form, Numbers, Place};
use crate::common::lives::retain;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// D3DRTYPE_TEXTURE。
const TYPE_TEXTURE: u32 = 3;
/// D3DRTYPE_VOLUMETEXTURE。
const TYPE_VOLUME: u32 = 4;
/// D3DRTYPE_CUBETEXTURE。
const TYPE_CUBE: u32 = 5;

/// IDirect3DResource9::GetType — テクスチャの D3DRESOURCETYPE。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 形の D3DRESOURCETYPE @test(tests::a_texture_tells_its_form)
pub fn texture_type(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(match texture(state.objects, this.0)?.form {
        Form::Flat => TYPE_TEXTURE,
        Form::Cube => TYPE_CUBE,
        Form::Volume => TYPE_VOLUME,
    }))
}

/// IDirect3DBaseTexture9::GetLevelCount。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段の数 @test(tests::a_texture_tells_its_form)
pub fn get_level_count(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let levels = texture(state.objects, this.0)?.shapes().len();
    Ok(Answer::new(u32::try_from(levels).map_err(|_| Halt::Broken(Broken::State("テクスチャの段の数")))?))
}

/// IDirect3DTexture9::GetLevelDesc と、立方体と立体の同じ方法。
///
/// # 契約
/// - 拒む: テクスチャでなければ止まる
/// - 後: 段が無ければ INVALIDCALL で何も書かず、在れば D3DSURFACE_DESC か D3DVOLUME_DESC。書けない出力先ならアクセス違反の例外 @test(tests::a_level_describes_itself)
pub fn get_level_desc(state: Calling<'_>, (this, level, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let texture = texture(objects, this.0)?;
    let Some(image) = texture.image(Place::of(Numbers { face: 0, level: level.0 })) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    match texture.form {
        Form::Flat | Form::Cube => raise_words(&mut guest, out, &image.desc())?,
        Form::Volume => raise_words(&mut guest, out, &image.shape.volume_desc())?,
    }
    Ok(Answer::new(D3D_OK))
}

/// 段を渡す一つの方法の、引数の読み方。
pub trait Levelling {
    /// 引数の組。
    type Args: PortableArgs;

    /// テクスチャと、面と段の番号と、出力先。
    fn asked(args: Self::Args) -> (ComObject, Numbers, Va);
}

/// IDirect3DTexture9::GetSurfaceLevel。
pub struct SurfaceLevel;

impl Levelling for SurfaceLevel {
    type Args = (ComObject, Index, Va);

    fn asked((this, level, out): Self::Args) -> (ComObject, Numbers, Va) {
        (this, Numbers { face: 0, level: level.0 }, out)
    }
}

/// IDirect3DCubeTexture9::GetCubeMapSurface。
pub struct CubeSurface;

impl Levelling for CubeSurface {
    type Args = (ComObject, ValueType, Index, Va);

    fn asked((this, face, level, out): Self::Args) -> (ComObject, Numbers, Va) {
        (this, Numbers { face: face.0, level: level.0 }, out)
    }
}

/// IDirect3DVolumeTexture9::GetVolumeLevel。
pub struct VolumeSlice;

impl Levelling for VolumeSlice {
    type Args = (ComObject, Index, Va);

    fn asked(args: Self::Args) -> (ComObject, Numbers, Va) {
        SurfaceLevel::asked(args)
    }
}

/// 段のオブジェクトを作る頼みの続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Giving {
    /// テクスチャ。
    texture: u32,
    /// 面の番号。
    face: u32,
    /// 段の番号。
    level: u32,
    /// 出力先。
    out: Va,
}

/// 段のオブジェクト `object` を、参照を一つ増やして `out` に書く。
fn handed(state: Calling<'_>, object: u32, out: Va) -> Result<Step<NewImplied, Giving>, Halt> {
    let Calling { objects, mut guest } = state;
    retain(objects, object).map_err(stopped)?;
    write_words(&mut guest, out, &[object])?;
    Ok(Step::Done(Answer::new(D3D_OK)))
}

/// [`Levelling`] の表の行。
pub struct Levelled<L>(PhantomData<L>);

impl<L: Levelling> Operation for Levelled<L> {
    type Args = L::Args;
    type State<'a> = Calling<'a>;
    type Ask = NewImplied;
    type Next = Giving;

    /// 段の面か立体の段を渡す。同じ段はいつも同じ物で、その参照はテクスチャの参照。
    ///
    /// # 契約
    /// - 拒む: テクスチャでなければ止まる
    /// - 後: 面か段が無ければ NULL を書いて INVALIDCALL、在ればその段の物を書き、テクスチャの参照が一つ増える。物がまだ無ければ作る頼み。書けない出力先なら何も変えずアクセス違反の例外 @test(tests::a_level_is_made_once)
    fn start(state: Calling<'_>, args: L::Args) -> Result<Step<NewImplied, Giving>, Halt> {
        let Calling { objects, mut guest } = state;
        let (this, Numbers { face, level }, out) = L::asked(args);
        let owner = texture(objects, this.0)?;
        let form = owner.form;
        let place = Place::of(Numbers { face, level });
        let known = owner.level(place).map(|level| level.surface);
        raise_words(&mut guest, out, &[0])?;
        let Some(known) = known else {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        };
        if let Some(object) = known {
            return handed(Calling { objects, guest }, object, out);
        }
        let kind = match form {
            Form::Flat | Form::Cube => Kind::Surface(Surface::Level { texture: this.0, level: place.level, face: place.face }),
            Form::Volume => Kind::Volume(VolumeLevel { texture: this.0, level: place.level }),
        };
        Ok(Step::Ask(NewImplied(kind), Giving { texture: this.0, face, level, out }))
    }

    /// 作った物を段に覚えさせて渡す。
    ///
    /// # 契約
    /// - 拒む: テクスチャでないか、書けない出力先なら止まる
    /// - 後: 段が物を覚え、参照を一つ増やして渡す @test(tests::a_level_is_made_once)
    fn resume(state: Calling<'_>, Giving { texture, face, level, out }: Giving, made: u32) -> Result<Step<NewImplied, Giving>, Halt> {
        let owner = texture_mut(state.objects, texture)?;
        if let Some(found) = owner.index(Place::of(Numbers { face, level })).and_then(|index| owner.levels.get_mut(index)) {
            found.surface = Some(made);
        }
        handed(state, made, out)
    }
}
