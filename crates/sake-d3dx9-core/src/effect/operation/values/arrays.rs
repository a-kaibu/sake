//! 数の配列とベクトルの配列の読み書き。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, Handle, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::scalars::Typed;
use super::{Target, done, invalid, kind, pointed, read, stored, target, write};
use crate::effect::operation::{Begun, Function, Screen};
use crate::effect::values::{Kind, convert};

/// ID3DXEffect::SetBoolArray、SetIntArray、SetFloatArray。`count` は語の数で、多い分は使わない。
#[derive(Debug)]
pub struct SetArray<T>(PhantomData<T>);

impl<T: Typed> Function for SetArray<T> {
    type Args = (ComObject, Handle, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, Number(count)): Self::Args) -> Result<Begun, Halt> {
        let Some((found, to)) = target(screen, this, handle)?.as_ref().and_then(kind) else { return Ok(invalid()) };
        let mut given = Vec::new();
        for index in found.shape.visited(count) {
            given.push((index, read(screen, pointed(data)?, index)?));
        }
        let values = stored(screen.effect(this)?, &found)?;
        for (index, word) in given {
            if let Some(slot) = values.get_mut(sake_num::host_len(index)) {
                *slot = convert(word, T::GIVEN, to);
            }
        }
        Ok(done())
    }
}

/// ID3DXEffect::GetBoolArray、GetIntArray、GetFloatArray。
#[derive(Debug)]
pub struct GetArray<T>(PhantomData<T>);

impl<T: Typed> Function for GetArray<T> {
    type Args = (ComObject, Handle, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out, Number(count)): Self::Args) -> Result<Begun, Halt> {
        let Some((found, from)) = target(screen, this, handle)?.as_ref().and_then(kind) else { return Ok(invalid()) };
        let values = stored(screen.effect(this)?, &found)?.to_vec();
        for index in found.shape.visited(count) {
            let Some(value) = values.get(sake_num::host_len(index)) else { continue };
            write(screen, pointed(out)?, index, convert(*value, from, T::WANTED))?;
        }
        Ok(done())
    }
}

/// `count` 個のベクトルを持てる、ベクトルの配列。
fn vectors(found: Option<Target>, count: u32) -> Option<(Target, Kind)> {
    let found = found.filter(|found| found.shape.vector() && found.shape.elements != 0 && count <= found.shape.elements)?;
    kind(&found)
}

/// ID3DXEffect::SetVectorArray。
#[derive(Debug)]
pub struct SetVectorArray;

impl Function for SetVectorArray {
    type Args = (ComObject, Handle, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, Number(count)): Self::Args) -> Result<Begun, Halt> {
        let Some((found, to)) = vectors(target(screen, this, handle)?, count) else { return Ok(invalid()) };
        let columns = found.shape.columns.min(4);
        let mut given = Vec::new();
        for element in 0..count {
            for column in 0..columns {
                let from = element.saturating_mul(4).saturating_add(column);
                let to_index = element.saturating_mul(columns).saturating_add(column);
                given.push((to_index, read(screen, pointed(data)?, from)?));
            }
        }
        let values = stored(screen.effect(this)?, &found)?;
        for (index, word) in given {
            if let Some(slot) = values.get_mut(sake_num::host_len(index)) {
                *slot = convert(word, Kind::Float, to);
            }
        }
        Ok(done())
    }
}

/// ID3DXEffect::GetVectorArray。
#[derive(Debug)]
pub struct GetVectorArray;

impl Function for GetVectorArray {
    type Args = (ComObject, Handle, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out, Number(count)): Self::Args) -> Result<Begun, Halt> {
        let Some((found, from)) = vectors(target(screen, this, handle)?, count) else { return Ok(invalid()) };
        let columns = found.shape.columns.min(4);
        let values = stored(screen.effect(this)?, &found)?.to_vec();
        for element in 0..count {
            for column in 0..4 {
                let at = element.saturating_mul(columns).saturating_add(column);
                let value = (column < columns).then(|| values.get(sake_num::host_len(at))).flatten();
                let word = match value {
                    Some(value) => convert(*value, from, Kind::Float),
                    None => 0,
                };
                write(screen, pointed(out)?, element.saturating_mul(4).saturating_add(column), word)?;
            }
        }
        Ok(done())
    }
}
