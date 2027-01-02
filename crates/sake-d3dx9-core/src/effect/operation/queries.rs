//! ID3DXEffect の問い合わせの方法。構造体を書くものは [`desc`]、ハンドルを引くものはここ。

mod desc;

use sake_winapi::args::{ComObject, Handle, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

pub use desc::{GetDesc, GetParameterDesc, GetPassDesc, GetTechniqueDesc};

use super::addressed::Addressed;
use super::{Begun, EffectCase, Function, LONGEST, Screen, refused};
use crate::effect::Effect;
use crate::effect::lookup::{Child, Item, PassAt};

/// ハンドルとして渡された値。
pub(super) enum Given {
    Null,
    Item(Item),
    /// ハンドルの代わりの名前。
    Text(Vec<u8>),
}

pub(super) fn given(screen: &mut Screen<'_>, at: Addressed) -> Result<Given, Halt> {
    let handle = at.handle();
    let effect = screen.effect(at.on())?;
    if handle == 0 {
        return Ok(Given::Null);
    }
    let number = handle.wrapping_sub(effect.handles);
    let count = effect.table.items().ok_or(refused(EffectCase::BrokenEffect))?;
    if number < count {
        return effect.table.item(number).map(Given::Item).ok_or(refused(EffectCase::UnmeasuredHandle));
    }
    let text = screen.guest.c_string(Va::new(handle), LONGEST)?.ok_or(refused(EffectCase::UnmeasuredHandle))?;
    Ok(Given::Text(text))
}

/// 名前の引数を読む。
fn name_at(screen: &mut Screen<'_>, at: Va) -> Result<Vec<u8>, Halt> {
    if at.get() == 0 {
        return Err(refused(EffectCase::UnmeasuredName));
    }
    screen.guest.c_string(at, LONGEST)?.ok_or(refused(EffectCase::UnmeasuredName))
}

/// 引数を指すハンドルの引数。
enum Parent {
    /// NULL (一番上)。
    Top,
    Found(u32),
    /// どの名前でもない文字列。
    Unknown,
}

fn parameter(screen: &mut Screen<'_>, at: Addressed) -> Result<Parent, Halt> {
    Ok(match given(screen, at)? {
        Given::Null => Parent::Top,
        Given::Item(Item::Parameter(index)) => Parent::Found(index),
        Given::Item(Item::Technique(_) | Item::Pass(_)) => return Err(refused(EffectCase::UnmeasuredHandle)),
        Given::Text(text) => match screen.effect(at.on())?.table.by_name(None, &text) {
            Some(found) => Parent::Found(found),
            None => Parent::Unknown,
        },
    })
}

/// テクニックを指すハンドル (どの名前でもない文字列は `None`)。
fn technique(screen: &mut Screen<'_>, at: Addressed) -> Result<Option<u32>, Halt> {
    match given(screen, at)? {
        Given::Item(Item::Technique(index)) => Ok(Some(index)),
        Given::Text(text) => Ok(screen.effect(at.on())?.table.technique_by_name(&text)),
        Given::Null | Given::Item(Item::Parameter(_) | Item::Pass(_)) => Err(refused(EffectCase::UnmeasuredHandle)),
    }
}

/// 注釈を持つもの。
fn owner(screen: &mut Screen<'_>, at: Addressed) -> Result<Item, Halt> {
    match given(screen, at)? {
        Given::Item(item) => Ok(item),
        Given::Text(text) => screen.effect(at.on())?.table.by_name(None, &text).map(Item::Parameter).ok_or(refused(EffectCase::UnmeasuredHandle)),
        Given::Null => Err(refused(EffectCase::UnmeasuredHandle)),
    }
}

/// `item` のハンドル (`None` は 0)。
fn handle_of(effect: &Effect, item: Option<Item>) -> Result<Begun, Halt> {
    let Some(item) = item else { return Ok(Begun::Answer(0)) };
    let number = effect.table.number(item).ok_or(refused(EffectCase::BrokenEffect))?;
    Ok(Begun::Answer(effect.handles.wrapping_add(number)))
}

/// ID3DXEffect::GetParameter。
pub struct GetParameter;

impl Function for GetParameter {
    type Args = (ComObject, Handle, Index);

    fn begin(screen: &mut Screen<'_>, (this, Handle(parent), Index(index)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, parent)?;
        let this = at.on();
        let parent = parameter(screen, at)?;
        let effect = screen.effect(this)?;
        let found = match parent {
            Parent::Unknown => None,
            Parent::Top => effect.table.top.get(sake_num::host_len(index)).copied(),
            Parent::Found(parent) => {
                if effect.table.is_array(parent) {
                    return Err(refused(EffectCase::UnmeasuredArgument));
                }
                effect.table.member(Child { of: parent, at: index })
            }
        };
        handle_of(effect, found.map(Item::Parameter))
    }
}

/// ID3DXEffect::GetParameterByName。
pub struct GetParameterByName;

impl Function for GetParameterByName {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(parent), name): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, parent)?;
        let this = at.on();
        let parent = parameter(screen, at)?;
        let name = name_at(screen, name)?;
        let effect = screen.effect(this)?;
        let found = match parent {
            Parent::Unknown => None,
            Parent::Top => effect.table.by_name(None, &name),
            Parent::Found(at) => effect.table.by_name(Some(at), &name),
        };
        handle_of(effect, found.map(Item::Parameter))
    }
}

/// ID3DXEffect::GetParameterBySemantic。
pub struct GetParameterBySemantic;

impl Function for GetParameterBySemantic {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(parent), semantic): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, parent)?;
        let this = at.on();
        let parent = parameter(screen, at)?;
        let semantic = name_at(screen, semantic)?;
        let effect = screen.effect(this)?;
        let found = match parent {
            Parent::Unknown => None,
            Parent::Top => effect.table.by_semantic(None, &semantic),
            Parent::Found(at) => effect.table.by_semantic(Some(at), &semantic),
        };
        handle_of(effect, found.map(Item::Parameter))
    }
}

/// ID3DXEffect::GetParameterElement。
pub struct GetParameterElement;

impl Function for GetParameterElement {
    type Args = (ComObject, Handle, Index);

    fn begin(screen: &mut Screen<'_>, (this, Handle(parent), Index(index)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, parent)?;
        let this = at.on();
        let found = match parameter(screen, at)? {
            Parent::Top => return Err(refused(EffectCase::UnmeasuredArgument)),
            Parent::Unknown => None,
            Parent::Found(parent) => screen.effect(this)?.table.element(Child { of: parent, at: index }),
        };
        let effect = screen.effect(this)?;
        handle_of(effect, found.map(Item::Parameter))
    }
}

/// ID3DXEffect::GetTechnique。
pub struct GetTechnique;

impl Function for GetTechnique {
    type Args = (ComObject, Index);

    fn begin(screen: &mut Screen<'_>, (this, Index(index)): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        let found = (sake_num::host_len(index) < effect.table.techniques.len()).then_some(Item::Technique(index));
        handle_of(effect, found)
    }
}

/// ID3DXEffect::GetTechniqueByName。
pub struct GetTechniqueByName;

impl Function for GetTechniqueByName {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, name): Self::Args) -> Result<Begun, Halt> {
        let name = name_at(screen, name)?;
        let effect = screen.effect(this)?;
        let found = effect.table.technique_by_name(&name);
        handle_of(effect, found.map(Item::Technique))
    }
}

/// ID3DXEffect::GetPass。
pub struct GetPass;

impl Function for GetPass {
    type Args = (ComObject, Handle, Index);

    fn begin(screen: &mut Screen<'_>, (this, Handle(of), Index(index)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, of)?;
        let this = at.on();
        let of = technique(screen, at)?.ok_or(refused(EffectCase::UnmeasuredHandle))?;
        let effect = screen.effect(this)?;
        let passes = effect.table.techniques.get(sake_num::host_len(of)).map(|one| one.passes.len()).ok_or(refused(EffectCase::BrokenEffect))?;
        let found = (sake_num::host_len(index) < passes).then_some(Item::Pass(PassAt { technique: of, pass: index }));
        handle_of(effect, found)
    }
}

/// ID3DXEffect::GetPassByName。
pub struct GetPassByName;

impl Function for GetPassByName {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(of), name): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, of)?;
        let this = at.on();
        let of = technique(screen, at)?.ok_or(refused(EffectCase::UnmeasuredHandle))?;
        let name = name_at(screen, name)?;
        let effect = screen.effect(this)?;
        let found = effect.table.pass_by_name(of, &name);
        handle_of(effect, found.map(|pass| Item::Pass(PassAt { technique: of, pass })))
    }
}

/// ID3DXEffect::GetAnnotation。
pub struct GetAnnotation;

impl Function for GetAnnotation {
    type Args = (ComObject, Handle, Index);

    fn begin(screen: &mut Screen<'_>, (this, Handle(of), Index(index)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, of)?;
        let this = at.on();
        let of = owner(screen, at)?;
        let effect = screen.effect(this)?;
        handle_of(effect, effect.table.annotation(of, index).map(Item::Parameter))
    }
}

/// ID3DXEffect::GetAnnotationByName。
pub struct GetAnnotationByName;

impl Function for GetAnnotationByName {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(of), name): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, of)?;
        let this = at.on();
        let of = owner(screen, at)?;
        let name = name_at(screen, name)?;
        let effect = screen.effect(this)?;
        let found = effect.table.annotation_by_name(of, &name);
        handle_of(effect, found.map(Item::Parameter))
    }
}
