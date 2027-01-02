//! 行列と行列の配列の読み書き。呼び出し側の行列は 4 行 4 列で、引数の行と列の分だけ使う。

use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, Handle, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Elements, Reading, Target, assign, done, invalid, kind, pointed, read, stored, target, word_at, write};
use crate::effect::operation::{Begun, Function, Screen};
use crate::effect::values::{Kind, convert};

/// 呼び出し側の行列の向き。
pub trait Way {
    /// 行と列を入れ替えるか。
    const TRANSPOSED: bool;
}

/// そのまま。
#[derive(Debug)]
pub struct Straight;

impl Way for Straight {
    const TRANSPOSED: bool = false;
}

/// 行と列を入れ替える。
#[derive(Debug)]
pub struct Transposed;

impl Way for Transposed {
    const TRANSPOSED: bool = true;
}

/// 引数の行列の語ごとの (引数の中の場所, 呼び出し側の 16 語の中の場所)。
fn places(rows: u32, columns: u32, transposed: bool) -> impl Iterator<Item = (u32, u32)> {
    (0..rows.min(4)).flat_map(move |row| {
        (0..columns.min(4)).map(move |column| {
            let outer = if transposed { column.saturating_mul(4).saturating_add(row) } else { row.saturating_mul(4).saturating_add(column) };
            (row.saturating_mul(columns).saturating_add(column), outer)
        })
    })
}

/// 呼び出し側の行列の場所。
enum Source {
    /// 並べた行列。
    Array(Va),
    /// 行列の番地の並び。
    Pointers(Va),
}

impl Source {
    /// `element` 番目の行列の番地。
    fn matrix(&self, screen: &mut Screen<'_>, element: u32) -> Result<Va, Halt> {
        match *self {
            Self::Array(base) => word_at(pointed(base)?, element.saturating_mul(16)),
            Self::Pointers(base) => pointed(Va::new(read(screen, pointed(base)?, element)?)),
        }
    }
}

/// 行列の引数。`count` が `None` なら配列でないもの、`Some` なら要素がそれ以上ある配列。
fn matrices(found: Option<Target>, count: Option<u32>) -> Option<(Target, Kind)> {
    let found = found.filter(|found| {
        found.shape.matrix()
            && match count {
                Some(count) => found.shape.elements != 0 && count <= found.shape.elements,
                None => found.shape.elements == 0,
            }
    })?;
    kind(&found)
}

/// 行列の書き込み。`count` が `None` なら配列でない行列。
fn set(screen: &mut Screen<'_>, this: ComObject, handle: u32, source: &Source, count: Option<u32>, transposed: bool) -> Result<Begun, Halt> {
    let at = screen.addressed(this, handle)?;
    let this = at.on();
    let Some((found, to)) = matrices(target(screen, at)?, count) else { return Ok(invalid()) };
    let size = found.shape.rows.saturating_mul(found.shape.columns);
    let elements = count.absent(Absent::Omitted, 1);
    let mut given = Vec::new();
    for element in 0..elements {
        let from = source.matrix(screen, element)?;
        for (inner, outer) in places(found.shape.rows, found.shape.columns, transposed) {
            given.push((element.saturating_mul(size).saturating_add(inner), read(screen, from, outer)?));
        }
    }
    assign(screen, this, (&found, to), given, Kind::Float)
}

/// 行列の読み出し。16 語の残りは 0。
fn get(screen: &mut Screen<'_>, this: ComObject, (found, from): (Target, Kind), source: &Source, count: u32, transposed: bool) -> Result<Begun, Halt> {
    let size = found.shape.rows.saturating_mul(found.shape.columns);
    let values = stored(screen.effect(this)?, &found)?.to_vec();
    for element in 0..count {
        let out = source.matrix(screen, element)?;
        let mut words = [0; 16];
        for (inner, outer) in places(found.shape.rows, found.shape.columns, transposed) {
            let at = element.saturating_mul(size).saturating_add(inner);
            if let (Some(value), Some(slot)) = (values.get(sake_num::host_len(at)), words.get_mut(sake_num::host_len(outer))) {
                *slot = convert(*value, from, Kind::Float);
            }
        }
        for (index, word) in (0..).zip(words) {
            write(screen, out, index, word)?;
        }
    }
    Ok(done())
}

/// ID3DXEffect::SetMatrix と SetMatrixTranspose。
#[derive(Debug)]
pub struct SetMatrix<W>(PhantomData<W>);

impl<W: Way> Function for SetMatrix<W> {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data): Self::Args) -> Result<Begun, Halt> {
        set(screen, this, handle, &Source::Array(data), None, W::TRANSPOSED)
    }
}

/// ID3DXEffect::SetMatrixArray と SetMatrixTransposeArray。
#[derive(Debug)]
pub struct SetMatrixArray<W>(PhantomData<W>);

impl<W: Way> Function for SetMatrixArray<W> {
    type Args = (ComObject, Handle, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, Number(count)): Self::Args) -> Result<Begun, Halt> {
        set(screen, this, handle, &Source::Array(data), Some(count), W::TRANSPOSED)
    }
}

/// ID3DXEffect::SetMatrixPointerArray と SetMatrixTransposePointerArray。
#[derive(Debug)]
pub struct SetMatrixPointerArray<W>(PhantomData<W>);

impl<W: Way> Function for SetMatrixPointerArray<W> {
    type Args = (ComObject, Handle, Va, Number);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, Number(count)): Self::Args) -> Result<Begun, Halt> {
        set(screen, this, handle, &Source::Pointers(data), Some(count), W::TRANSPOSED)
    }
}

/// ID3DXEffect::GetMatrix と GetMatrixTranspose。GetMatrixTranspose は一つの数とベクトルも、入れ替えずに 1 行目に返す。
#[derive(Debug)]
pub struct GetMatrix<W>(PhantomData<W>);

impl<W: Way> Function for GetMatrix<W> {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let found = target(screen, at)?;
        if let Some(found) = matrices(found, None) {
            return get(screen, this, found, &Source::Array(out), 1, W::TRANSPOSED);
        }
        let flat = found.filter(|found| W::TRANSPOSED && found.shape.elements == 0 && !found.shape.matrix());
        match flat.as_ref().and_then(kind) {
            Some(found) => get(screen, this, found, &Source::Array(out), 1, false),
            None => Ok(invalid()),
        }
    }
}

/// ID3DXEffect::GetMatrixArray と GetMatrixTransposeArray。
#[derive(Debug)]
pub struct GetMatrixArray<W>(PhantomData<W>);

impl<W: Way> Elements for GetMatrixArray<W> {
    fn read(screen: &mut Screen<'_>, (this, Handle(handle), out, Number(count)): Reading) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        match matrices(target(screen, at)?, Some(count)) {
            Some(found) => get(screen, this, found, &Source::Array(out), count, W::TRANSPOSED),
            None => Ok(invalid()),
        }
    }
}

/// ID3DXEffect::GetMatrixPointerArray と GetMatrixTransposePointerArray。
#[derive(Debug)]
pub struct GetMatrixPointerArray<W>(PhantomData<W>);

impl<W: Way> Elements for GetMatrixPointerArray<W> {
    fn read(screen: &mut Screen<'_>, (this, Handle(handle), out, Number(count)): Reading) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        match matrices(target(screen, at)?, Some(count)) {
            Some(found) => get(screen, this, found, &Source::Pointers(out), count, W::TRANSPOSED),
            None => Ok(invalid()),
        }
    }
}
