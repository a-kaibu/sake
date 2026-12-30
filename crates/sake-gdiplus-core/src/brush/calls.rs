//! 筆の関数の借りる状態と、種類に共通の部分。どの関数も最後のエラーを変えない (guest/gdipbrush.golden)。
//!
//! Windows は筆の種類を確かめず、他の種類の筆を渡すと筆の外を読み書きして落ちるので、[`GdiplusCase::AnotherBrush`] で止める。

use sake_gdiplus_rules::brush::{Brush, Texture};
use sake_gdiplus_rules::line::Line;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::path::Path;
use sake_gdiplus_rules::path_gradient::PathGradient;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{answer, held};

pub mod blend;
pub mod gradient;
pub mod gradient_get;
pub mod gradient_set;
pub mod line;
pub mod line_set;
pub mod make;
pub mod sharing;
pub mod solid;
pub mod texture;
pub mod turning;
#[cfg(test)]
mod tests;

/// 筆の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 筆の表。
    pub brushes: &'a mut BTreeMap<u32, Brush>,
    /// 行列の表。
    pub matrices: &'a mut BTreeMap<u32, Matrix>,
    /// 道の表。
    pub paths: &'a BTreeMap<u32, Path>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 専用の関数を持つ筆の種類。
pub(crate) trait Kind: Clone {
    /// 筆 `brush` の、この種類の中身。
    fn part(brush: &Brush) -> Option<&Self>;
    /// この種類の中身の筆。
    fn brush(self) -> Brush;
}

/// 種類と、筆の中の名前。
macro_rules! kinds {
    ($($kind:ident),+ $(,)?) => {
        $(impl Kind for $kind {
            fn part(brush: &Brush) -> Option<&Self> {
                if let Brush::$kind(part) = brush { Some(part) } else { None }
            }

            fn brush(self) -> Brush {
                Brush::$kind(self)
            }
        })+
    };
}

kinds! {
    Line,
    PathGradient,
    Texture,
}

/// `value` が無ければ、他の種類の筆を渡した使い方として止める。
fn of_kind<T>(value: Option<T>) -> Result<T, Halt> {
    match value {
        Some(value) => Ok(value),
        None => Err(Halt::Refused(GdiplusCase::AnotherBrush.into())),
    }
}

/// ポインタ `handle` の `K` の筆。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: NULL なら InvalidParameter、他はその筆の中身
fn held_kind<K: Kind>(brushes: &BTreeMap<u32, Brush>, handle: u32) -> Result<Result<&K, Status>, Halt> {
    match held(brushes, handle)? {
        Ok(brush) => Ok(Ok(of_kind(K::part(brush))?)),
        Err(status) => Ok(Err(status)),
    }
}

/// ポインタ `handle` の `K` の筆を `change` で変える。写しを変えてから書き戻すので、`change` が途中で拒んでも筆には何も残らない。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの
/// - 後: NULL なら InvalidParameter、`change` が拒めばその状態で筆は元のまま、他は変えて Ok
fn change_kind<K: Kind>(brushes: &mut BTreeMap<u32, Brush>, handle: u32, change: impl FnOnce(&mut K) -> Result<(), Status>) -> Result<Answer, Halt> {
    let mut part = match held_kind::<K>(brushes, handle)? {
        Ok(part) => part.clone(),
        Err(status) => return Ok(answer(status)),
    };
    if let Err(status) = change(&mut part) {
        return Ok(answer(status));
    }
    brushes.insert(handle, part.brush());
    Ok(answer(Status::Ok))
}

/// ポインタ `handle` の `K` の筆についての `N` 個の 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation
fn tell_kind<K: Kind, const N: usize>(state: &mut State<'_>, handle: u32, out: Va, ask: impl FnOnce(&K) -> [u32; N]) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let words = match held_kind::<K>(state.brushes, handle)? {
        Ok(part) => ask(part).map(u32::to_le_bytes),
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, words.as_flattened())?;
    Ok(answer(Status::Ok))
}

/// ポインタ `handle` の筆についての 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、`ask` の拒むもの
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation
fn tell(state: &mut State<'_>, handle: u32, out: Va, ask: impl FnOnce(&Brush) -> Result<u32, Halt>) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let word = match held(state.brushes, handle)? {
        Ok(brush) => ask(brush)?,
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, &word.to_le_bytes())?;
    Ok(answer(Status::Ok))
}
