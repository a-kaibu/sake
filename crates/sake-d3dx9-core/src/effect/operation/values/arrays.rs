//! 数の配列とベクトルの配列の読み書き。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, Handle, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::scalars::Typed;
use super::{Target, assign, done, invalid, kind, pointed, read, stored, target, write};
use crate::effect::operation::{Begun, Function, Screen};
use crate::effect::values::{Kind, convert};

/// ID3DXEffect::SetBoolArray、SetIntArray、SetFloatArray。`count` は語の数で、多い分は使わない。
#[derive(Debug)]
pub struct SetArray<T>(PhantomData<T>);

impl<T: Typed> Function for SetArray<T> {
    type Args = (ComObject, Handle, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, Number(count)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some((found, to)) = target(screen, at)?.as_ref().and_then(kind) else { return Ok(invalid()) };
        let mut given = Vec::new();
        for index in found.shape.visited(count) {
            given.push((index, read(screen, pointed(data)?, index)?));
        }
        assign(screen, this, (&found, to), given, T::GIVEN)
    }
}

/// 配列の読み出しの中身。`count` は 0 でない。
pub trait Elements {
    /// `handle` の値を `out` に `count` だけ書く。
    ///
    /// # Errors
    ///
    /// 呼び出し側の場所か効果が、測っていない形。
    fn read(screen: &mut Screen<'_>, args: Reading) -> Result<Begun, Halt>;
}

/// 配列の読み出しの引数。効果、ハンドル、書き先、数。
pub type Reading = (ComObject, Handle, Va, Number);

/// ID3DXEffect の Get*Array。数が 0 なら、ハンドルが指すものを見ずに成功する (guest/d3dxfxset.c の edges)。
#[derive(Debug)]
pub struct ReadArray<E>(PhantomData<E>);

impl<E: Elements> Function for ReadArray<E> {
    type Args = Reading;

    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Result<Begun, Halt> {
        let (this, _, _, Number(count)) = args;
        if count == 0 {
            screen.effect(this)?;
            return Ok(done());
        }
        E::read(screen, args)
    }
}

/// ID3DXEffect::GetBoolArray、GetIntArray、GetFloatArray。
#[derive(Debug)]
pub struct GetArray<T>(PhantomData<T>);

impl<T: Typed> Elements for GetArray<T> {
    fn read(screen: &mut Screen<'_>, (this, Handle(handle), out, Number(count)): Reading) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some((found, from)) = target(screen, at)?.as_ref().and_then(kind) else { return Ok(invalid()) };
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
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some((found, to)) = vectors(target(screen, at)?, count) else { return Ok(invalid()) };
        let columns = found.shape.columns.min(4);
        let mut given = Vec::new();
        for element in 0..count {
            for column in 0..columns {
                let from = element.saturating_mul(4).saturating_add(column);
                let to_index = element.saturating_mul(columns).saturating_add(column);
                given.push((to_index, read(screen, pointed(data)?, from)?));
            }
        }
        assign(screen, this, (&found, to), given, Kind::Float)
    }
}

/// ID3DXEffect::GetVectorArray。
#[derive(Debug)]
pub struct GetVectorArray;

impl Elements for GetVectorArray {
    fn read(screen: &mut Screen<'_>, (this, Handle(handle), out, Number(count)): Reading) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some((found, from)) = vectors(target(screen, at)?, count) else { return Ok(invalid()) };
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
