//! 一つの数とベクトルの読み書き。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, Handle, Number, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Target, done, invalid, kind, pointed, read, stored, storing, target, write};
use crate::effect::operation::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::values::{Kind, convert, packed, unpacked};

/// 読み書きする数の型。
pub trait Typed {
    /// 呼び出し側が渡す語の型。
    const GIVEN: Kind;
    /// 呼び出し側に返す語の型。
    const WANTED: Kind;
}

/// BOOL。渡す値は整数のまま配列に入り、返す値は 0 か 1。
#[derive(Debug)]
pub struct Boolean;

impl Typed for Boolean {
    const GIVEN: Kind = Kind::Int;
    const WANTED: Kind = Kind::Bool;
}

/// INT。
#[derive(Debug)]
pub struct Integer;

impl Typed for Integer {
    const GIVEN: Kind = Kind::Int;
    const WANTED: Kind = Kind::Int;
}

/// FLOAT。
#[derive(Debug)]
pub struct Real;

impl Typed for Real {
    const GIVEN: Kind = Kind::Float;
    const WANTED: Kind = Kind::Float;
}

/// 一つの数に `word` (`from` の型) を書く。
fn set_single(screen: &mut Screen<'_>, this: ComObject, handle: u32, word: u32, from: Kind) -> Result<Begun, Halt> {
    let at = screen.addressed(this, handle)?;
    let this = at.on();
    let Some((found, to)) = target(screen, at)?.as_ref().and_then(kind) else { return Ok(invalid()) };
    if !found.shape.single() {
        return Ok(invalid());
    }
    storing(screen.effect(this)?, &found, [(0, convert(word, from, to))])?;
    Ok(done())
}

/// ID3DXEffect::SetBool。
#[derive(Debug)]
pub struct SetBool;

impl Function for SetBool {
    type Args = (ComObject, Handle, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), Number(value)): Self::Args) -> Result<Begun, Halt> {
        set_single(screen, this, handle, u32::from(value != 0), Kind::Bool)
    }
}

/// ID3DXEffect::SetFloat。
#[derive(Debug)]
pub struct SetFloat;

impl Function for SetFloat {
    type Args = (ComObject, Handle, SingleBits);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), SingleBits(value)): Self::Args) -> Result<Begun, Halt> {
        set_single(screen, this, handle, value, Kind::Float)
    }
}

/// ID3DXEffect::SetInt。単精度の 3 個か 4 個のベクトルには D3DCOLOR の成分を書く。
#[derive(Debug)]
pub struct SetInt;

impl Function for SetInt {
    type Args = (ComObject, Handle, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), Number(value)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let found = target(screen, at)?;
        let Some(color) = found.filter(|found| found.shape.color()) else { return set_single(screen, this, handle, value, Kind::Int) };
        storing(screen.effect(this)?, &color, (0..).zip(unpacked(value)))?;
        Ok(done())
    }
}

/// ID3DXEffect::GetBool、GetInt、GetFloat。
#[derive(Debug)]
pub struct GetScalar<T>(PhantomData<T>);

impl<T: Typed> Function for GetScalar<T> {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some((found, from)) = target(screen, at)?.as_ref().and_then(kind) else { return Ok(invalid()) };
        let color = T::WANTED == Kind::Int && found.shape.color();
        if !found.shape.single() && !color {
            return Ok(invalid());
        }
        let out = pointed(out)?;
        let values = stored(screen.effect(this)?, &found)?;
        let word = if color {
            let mut parts = [0; 4];
            for (part, value) in parts.iter_mut().zip(values.iter()) {
                *part = *value;
            }
            packed(parts)
        } else {
            let Some(value) = values.first() else { return Ok(invalid()) };
            convert(*value, from, T::WANTED)
        };
        write(screen, out, 0, word)?;
        Ok(done())
    }
}

/// ベクトルとして扱える引数 (配列でない一つの数かベクトル)。
fn vector(found: Option<Target>) -> Option<(Target, Kind)> {
    let found = found.filter(|found| found.shape.elements == 0 && !found.shape.matrix())?;
    kind(&found)
}

/// ID3DXEffect::SetVector。整数一つには D3DCOLOR にまとめて書く。
#[derive(Debug)]
pub struct SetVector;

impl Function for SetVector {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some((found, to)) = vector(target(screen, at)?) else { return Ok(invalid()) };
        let data = pointed(data)?;
        let color = found.shape.packed_color();
        let mut given = [0; 4];
        let used = if color { 4 } else { found.shape.columns.min(4) };
        for (index, part) in (0..used).zip(&mut given) {
            *part = read(screen, data, index)?;
        }
        let words = if color { vec![packed(given)] } else { given.iter().map(|part| convert(*part, Kind::Float, to)).collect() };
        storing(screen.effect(this)?, &found, (0..).zip(words))?;
        Ok(done())
    }
}

/// ID3DXEffect::GetVector。足りない成分は 0。
#[derive(Debug)]
pub struct GetVector;

impl Function for GetVector {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some((found, from)) = vector(target(screen, at)?) else { return Ok(invalid()) };
        let out = pointed(out)?;
        let values = stored(screen.effect(this)?, &found)?;
        let mut parts = [0; 4];
        if found.shape.packed_color() {
            parts = unpacked(values.first().copied().ok_or(refused(EffectCase::BrokenEffect))?);
        } else {
            for (part, value) in parts.iter_mut().zip(values.iter()) {
                *part = convert(*value, from, Kind::Float);
            }
        }
        for (index, part) in (0..).zip(parts) {
            write(screen, out, index, part)?;
        }
        Ok(done())
    }
}
