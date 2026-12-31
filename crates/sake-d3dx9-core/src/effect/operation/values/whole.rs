//! SetValue と GetValue。値の語をそのまま写し、BOOL の語は 0 か 1 にする。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{done, invalid, named, pointed, read, write};
use crate::effect::operation::script::Item;
use crate::effect::operation::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::values::{Kind, Sort, convert};

/// 引数の扱い方と値の場所。
struct Value {
    sort: Sort,
    kinds: Vec<Kind>,
    at: usize,
    bytes: u32,
}

fn value(screen: &mut Screen<'_>, this: ComObject, handle: u32) -> Result<Option<Value>, Halt> {
    let Some(index) = named(screen, this, handle)? else { return Ok(None) };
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
        let Some(found) = value(screen, this, handle)? else { return Ok(invalid()) };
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
                let slots = screen.effect(this)?.values.write(found.at..end).ok_or(refused(EffectCase::BrokenEffect))?;
                for (slot, word) in slots.iter_mut().zip(given) {
                    *slot = word;
                }
                Ok(done())
            }
            Sort::Text | Sort::Other => Err(refused(EffectCase::UnmeasuredArgument)),
        }
    }
}

/// 番地 `at` の値の語のテクスチャを `object` にする。
pub(in crate::effect::operation) fn texture(screen: &mut Screen<'_>, this: ComObject, at: usize, object: u32) -> Result<Begun, Halt> {
    let effect = screen.effect(this)?;
    let range = at..at.saturating_add(1);
    let held = effect.values.get(range.clone()).and_then(<[u32]>::first).copied().ok_or(refused(EffectCase::BrokenEffect))?;
    // 同じテクスチャを置いても、書いたことにしない (CommitChanges は送り直さない)。
    if held == object {
        return Ok(done());
    }
    if let Some(slot) = effect.values.write(range).and_then(<[u32]>::first_mut) {
        *slot = object;
    }
    // 次に呼ぶ順の逆に並べる。
    effect.script.extend((held != 0).then_some(Item::Unhold(held)));
    effect.script.extend((object != 0).then_some(Item::Hold(object)));
    Ok(Begun::Run { effect: this.0, answer: 0 })
}

/// ID3DXEffect::GetValue。テクスチャは AddRef する。
#[derive(Debug)]
pub struct GetValue;

impl Function for GetValue {
    type Args = (ComObject, Handle, Va, DataLength);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out, DataLength(bytes)): Self::Args) -> Result<Begun, Halt> {
        let Some(found) = value(screen, this, handle)? else { return Ok(invalid()) };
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
