//! SetValue と GetValue。値の語をそのまま写し、BOOL の語は 0 か 1 にする。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{done, invalid, named, pointed, read, write};
use crate::effect::operation::addressed::Addressed;
use crate::effect::operation::script::Item;
use crate::effect::operation::{Begun, EffectCase, Function, Screen, block, refused};
use crate::effect::written::{Patch, Texture};
use crate::effect::values::{Kind, Sort, convert};

/// 引数の扱い方と値の場所。
struct Value {
    sort: Sort,
    kinds: Vec<Kind>,
    at: usize,
    bytes: u32,
}

fn value(screen: &mut Screen<'_>, at: Addressed) -> Result<Option<Value>, Halt> {
    let this = at.on();
    let Some(index) = named(screen, at)? else { return Ok(None) };
    let table = &screen.effect(this)?.table;
    let Some(parameter) = table.parameters.get(sake_num::host_len(index)) else { return Ok(None) };
    let sort = table.sort(index);
    if sort == Sort::Other {
        return Err(refused(EffectCase::UnmeasuredArgument));
    }
    // テクスチャと文字列には語の型が無い。
    let kinds = table.kinds(index).absent(Absent::Omitted, Vec::new());
    Ok(Some(Value { sort, kinds, at: sake_num::host_len(parameter.at), bytes: parameter.bytes }))
}

/// ID3DXEffect::SetValue。テクスチャは AddRef してから、持っていたものを Release する。
#[derive(Debug)]
pub struct SetValue;

impl Function for SetValue {
    type Args = (ComObject, Handle, Va, DataLength);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, DataLength(bytes)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some(found) = value(screen, at)? else { return Ok(invalid()) };
        if bytes < found.bytes {
            return Ok(invalid());
        }
        let data = pointed(data)?;
        match found.sort {
            Sort::Texture => {
                let object = read(screen, data, 0)?;
                texture(screen, this, found.at, object)
            }
            Sort::Numbers => {
                let mut given = Vec::new();
                for (index, kind) in (0..).zip(&found.kinds) {
                    let word = read(screen, data, index)?;
                    given.push(if *kind == Kind::Bool { convert(word, Kind::Int, Kind::Bool) } else { word });
                }
                let end = found.at.saturating_add(given.len());
                let patches = (found.at..end).zip(given).map(|(at, word)| sake_num::len32(at).map(|at| Patch { word: at, bits: word, ..Patch::WHOLE })).collect::<Option<Vec<_>>>();
                let patches = patches.ok_or(refused(EffectCase::BrokenEffect))?;
                screen.effect(this)?.values.store(found.at..end, patches).ok_or(refused(EffectCase::BrokenEffect))?;
                Ok(done())
            }
            Sort::Text | Sort::Other => Err(refused(EffectCase::UnmeasuredArgument)),
        }
    }
}

/// 番地 `at` の値の語のテクスチャを `object` にする。
pub(in crate::effect::operation) fn texture(screen: &mut Screen<'_>, this: ComObject, at: usize, object: u32) -> Result<Begun, Halt> {
    let at = sake_num::len32(at).ok_or(refused(EffectCase::BrokenEffect))?;
    let items = block::place(screen.effect(this)?, Texture { at, object })?;
    block::call(screen, this, items)
}

/// ID3DXEffect::GetValue。テクスチャは AddRef する。
#[derive(Debug)]
pub struct GetValue;

impl Function for GetValue {
    type Args = (ComObject, Handle, Va, DataLength);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out, DataLength(bytes)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some(found) = value(screen, at)? else { return Ok(invalid()) };
        if bytes < found.bytes {
            return Ok(invalid());
        }
        let out = pointed(out)?;
        let count = sake_num::host_len(found.bytes / 4);
        let effect = screen.effect(this)?;
        let end = found.at.checked_add(count).ok_or(refused(EffectCase::BrokenEffect))?;
        let words = effect.values.get(found.at..end).ok_or(refused(EffectCase::BrokenEffect))?.to_vec();
        for (index, word) in (0..).zip(&words) {
            write(screen, out, index, *word)?;
        }
        let object = words.first().copied().filter(|object| found.sort == Sort::Texture && *object != 0);
        let Some(object) = object else { return Ok(done()) };
        screen.effect(this)?.script.push(Item::Hold(object));
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}
