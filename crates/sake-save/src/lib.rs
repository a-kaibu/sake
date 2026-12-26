//! どこでも保存の形式。
//!
//! 状態の型に `#[derive(Save)]` を付けると、バイト列にして読み戻せる。バイト列は、ホストの OS・CPU・ポインタの幅・バイトの順に依らず、
//! 後の版の sake で読める。並べ方と、欄を増やすときの決まりは `docs/save.md` にある。
//!
//! ```
//! use sake_save::{Save, read, write};
//!
//! #[derive(Save, Debug, PartialEq)]
//! #[save(transparent)]
//! struct Hwnd(u32);
//!
//! #[derive(Save, Debug, PartialEq)]
//! enum Step {
//!     #[save(1)]
//!     Destroy {
//!         #[save(1)]
//!         hwnd: Hwnd,
//!     },
//!     #[save(2)]
//!     Finished(#[save(1)] u32),
//! }
//!
//! let step = Step::Destroy { hwnd: Hwnd(0x10002) };
//! assert_eq!(read::<Step>(&write(&step)), Ok(step));
//! ```
//!
//! 番地 (参照、生のポインタ、関数のポインタ) とホストの物は [`Save`] を持たないので、保存する状態に入れるとコンパイルできない。
//!
//! ```compile_fail,E0277
//! #[derive(sake_save::Save)]
//! struct State {
//!     #[save(1)]
//!     proceed: fn(u32) -> u32,
//! }
//! ```
//!
//! 番号を付け忘れた欄と、重なった番号も、コンパイルできない。
//!
//! ```compile_fail
//! #[derive(sake_save::Save)]
//! struct State {
//!     #[save(1)]
//!     first: u32,
//!     second: u32,
//! }
//! ```
//!
//! ```compile_fail
//! #[derive(sake_save::Save)]
//! #[save(retired(2))]
//! struct State {
//!     #[save(1)]
//!     first: u32,
//!     #[save(2)]
//!     second: u32,
//! }
//! ```
#![no_std]

extern crate alloc;

#[cfg(flux)]
extern crate flux_core;

#[cfg(feature = "kome")]
mod kernel;
mod nested;
pub mod shape;
mod values;

use alloc::vec::Vec;
use core::any::Any;

use sake_num::len64;

use shape::{Shape, Shapes};

pub use nested::Nested;
pub use sake_save_macros::Save;

/// 保存の先頭の印。
const MAGIC: &[u8] = b"sake";
/// 並べ方の版。欄の足し引きでは変えない。
const FORMAT: u64 = 1;

/// 読み込みを拒んだ理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// 保存の形をしていない。
    Malformed,
    /// この版が知らない並べ方、欄、種類がある (後の版が書いた保存)。
    Newer,
    /// 値が名前で指すもの (静的な表、機械のフォント) を、読み手が渡していない ([`read_with`])。
    Unlinked,
}

/// 一つの値の、保存の中の区切り。値が指しうる静的な表 (関数の表など、状態ではないもの) を読み手から受けて運ぶ。
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    bytes: &'a [u8],
    tables: &'a [&'a dyn Any],
}

impl<'a> Input<'a> {
    /// 区切りの全体。
    #[must_use]
    pub const fn bytes(self) -> &'a [u8] {
        self.bytes
    }

    /// 読み手が渡した静的な表。
    ///
    /// # Errors
    ///
    /// 読み手が `T` を渡していなければ `Unlinked`。
    pub fn tables<T: 'static>(self) -> Result<&'a T, LoadError> {
        self.tables.iter().find_map(|table| table.downcast_ref()).ok_or(LoadError::Unlinked)
    }

    /// 同じ表を持つ、別の区切り。
    const fn part(self, bytes: &'a [u8]) -> Input<'a> {
        Input { bytes, tables: self.tables }
    }

    /// 前から順の、長さを前に置いた区切り ([`Writer::chunk`])。残りが無ければ `None`。
    ///
    /// # Errors
    ///
    /// 区切りの形をしていなければ `Malformed`。
    pub fn take(&mut self) -> Result<Option<Input<'a>>, LoadError> {
        if self.bytes.is_empty() {
            return Ok(None);
        }
        let (item, rest) = chunk(self.bytes)?;
        self.bytes = rest;
        Ok(Some(self.part(item)))
    }
}

/// 保存できる値。
pub trait Save: Sized {
    /// 値を `out` の末尾に書く。
    fn save(&self, out: &mut Writer);

    /// `input` の全体を一つの値として読む。
    ///
    /// # Errors
    ///
    /// 形が違えば `Malformed`、知らない欄や種類があれば `Newer`。
    fn load(input: Input<'_>) -> Result<Self, LoadError>;

    /// 続けて置かれた並び。書く形は [`Save::save_all`] と同じ。バイトの列はまとめて写す (一つずつ書くと、大きな状態を
    /// 呼び返しのたびに保存する所で、時間のほとんどがここになる)。
    fn save_slice(items: &[Self], out: &mut Writer) {
        Self::save_all(items.iter(), out);
    }

    /// 並び。一つずつ区切って書く。幅の決まった数は、区切らずにその幅で並べる。
    fn save_all<'a>(items: impl Iterator<Item = &'a Self>, out: &mut Writer)
    where
        Self: 'a,
    {
        for item in items {
            let start = out.bytes.len();
            item.save(out);
            out.seal(start);
        }
    }

    /// [`Save::save_all`] が書いた並び。
    ///
    /// # Errors
    ///
    /// [`Save::load`] と同じ。
    fn load_all(mut input: Input<'_>) -> Result<Vec<Self>, LoadError> {
        let mut items = Vec::new();
        while let Some(item) = input.take()? {
            items.push(Self::load(item)?);
        }
        Ok(items)
    }

    /// [`Save::save`] の書く形。欄を足し引きした型で前の保存を読めるかを、台帳 ([`shape::Ledger`]) と比べるために使う。
    fn shape(shapes: &Shapes) -> Shape;

    /// [`Save::save_all`] の書く形。
    fn shape_all(shapes: &Shapes) -> Shape {
        Shape::list(Self::shape(shapes))
    }
}

/// 保存を書き足す先。
#[derive(Debug, Default)]
pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// バイト列をそのまま足す。
    fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// 数を、下位から 7 ビットずつ、最も短い形で足す。
    fn number(&mut self, mut value: u64) {
        loop {
            let [low, ..] = value.to_le_bytes();
            value >>= 7;
            if value == 0 {
                return self.bytes.push(low & 0x7f);
            }
            self.bytes.push(low | 0x80);
        }
    }

    /// 長さを前に置いた一区切りを足す。中身は `write` が書く。
    pub fn chunk(&mut self, write: impl FnOnce(&mut Writer)) {
        let start = self.bytes.len();
        write(self);
        self.seal(start);
    }

    /// `start` から後ろに書いた中身の前へ、その長さを置く。書き方ごとに複製されないように、総称にしない。
    fn seal(&mut self, start: usize) {
        let end = self.bytes.len();
        self.number(len64(end.saturating_sub(start)));
        // 長さは中身を書くまで決まらないので、後ろに書いてから中身の前へ回す。
        let len = self.bytes.len().saturating_sub(end);
        if let Some(body) = self.bytes.get_mut(start..) {
            body.rotate_right(len);
        }
    }

    /// 番号の付いた欄を足す。
    pub fn field(&mut self, number: u64, value: &impl Save) {
        self.number(number);
        let start = self.bytes.len();
        value.save(self);
        self.seal(start);
    }

    /// 列挙の種類の番号と中身を足す。
    pub fn variant(&mut self, tag: u64, body: impl FnOnce(&mut Writer)) {
        self.number(tag);
        self.chunk(body);
    }
}

/// 先頭の数と、残り。最も短い形だけを読む。
fn number(input: &[u8]) -> Result<(u64, &[u8]), LoadError> {
    let mut value = 0u64;
    let mut rest = input;
    for shift in (0..u64::BITS).step_by(7) {
        let (&byte, after) = rest.split_first().ok_or(LoadError::Malformed)?;
        rest = after;
        let part = u64::from(byte & 0x7f);
        let placed = part.checked_shl(shift).ok_or(LoadError::Malformed)?;
        if placed.checked_shr(shift) != Some(part) {
            return Err(LoadError::Malformed);
        }
        value |= placed;
        if byte & 0x80 == 0 {
            return if byte == 0 && shift != 0 { Err(LoadError::Malformed) } else { Ok((value, rest)) };
        }
    }
    Err(LoadError::Malformed)
}

/// 先頭の一区切りの中身と、残り。
fn chunk(input: &[u8]) -> Result<(&[u8], &[u8]), LoadError> {
    let (len, rest) = number(input)?;
    let len = usize::try_from(len).map_err(|_| LoadError::Malformed)?;
    rest.split_at_checked(len).ok_or(LoadError::Malformed)
}

/// 欄の集まりを、`numbers` の順の中身にする。無い欄は `None`。やめた欄 `retired` は読み飛ばす。
///
/// # Errors
///
/// `numbers` にも `retired` にも無い欄があれば `Newer`、同じ欄が二つあるか形が違えば `Malformed`。
pub fn fields<'a, const N: usize>(input: Input<'a>, numbers: [u64; N], retired: &[u64]) -> Result<[Option<Input<'a>>; N], LoadError> {
    let mut found: [Option<Input<'_>>; N] = [None; N];
    place(input, &numbers, retired, &mut found)?;
    Ok(found)
}

/// [`fields`] の本体。欄の数ごとに複製されないように、長さを型に持たない。
fn place<'a>(input: Input<'a>, numbers: &[u64], retired: &[u64], found: &mut [Option<Input<'a>>]) -> Result<(), LoadError> {
    let mut rest = input.bytes;
    while !rest.is_empty() {
        let (field, after) = number(rest)?;
        let (part, after) = chunk(after)?;
        rest = after;
        match numbers.iter().zip(found.iter_mut()).find(|(known, _)| **known == field) {
            Some((_, slot)) if slot.is_none() => *slot = Some(input.part(part)),
            Some(_) => return Err(LoadError::Malformed),
            None if retired.contains(&field) => {}
            None => return Err(LoadError::Newer),
        }
    }
    Ok(())
}

/// 欄の中身を読む。無い欄は壊れた保存。欄を読む所ごとでなく、型ごとに一つだけ作る。
///
/// # Errors
///
/// 欄が無ければ `Malformed`、他は [`Save::load`] と同じ。
#[inline(never)]
pub fn required<T: Save>(part: Option<Input<'_>>) -> Result<T, LoadError> {
    match part {
        Some(part) => T::load(part),
        None => Err(LoadError::Malformed),
    }
}

/// 列挙の種類の番号と中身。
///
/// # Errors
///
/// ちょうど一つの種類でなければ `Malformed`。
pub fn variant(input: Input<'_>) -> Result<(u64, Input<'_>), LoadError> {
    let (tag, rest) = number(input.bytes)?;
    let (body, rest) = chunk(rest)?;
    if rest.is_empty() { Ok((tag, input.part(body))) } else { Err(LoadError::Malformed) }
}

/// 状態の全体を保存にする。
#[must_use]
pub fn write(state: &impl Save) -> Vec<u8> {
    let mut out = Writer::default();
    out.raw(MAGIC);
    out.number(FORMAT);
    state.save(&mut out);
    out.bytes
}

/// [`write`] の保存から状態を作り直す。
///
/// # Errors
///
/// 保存の形をしていなければ `Malformed`、後の版が書いたものなら `Newer`。
pub fn read<T: Save>(input: &[u8]) -> Result<T, LoadError> {
    read_with(input, &[])
}

/// 静的な表 `tables` を指しうる状態を、[`write`] の保存から作り直す ([`Input::tables`])。
///
/// # Errors
///
/// [`read`] と同じ。`tables` に無いものを指していれば、その値の読み方が決めた理由。
pub fn read_with<T: Save>(input: &[u8], tables: &[&dyn Any]) -> Result<T, LoadError> {
    T::load(Input { bytes: opened(input)?, tables })
}

/// 先頭の印と並べ方の版を確かめた、その後。
fn opened(input: &[u8]) -> Result<&[u8], LoadError> {
    let (format, body) = number(input.strip_prefix(MAGIC).ok_or(LoadError::Malformed)?)?;
    if format == FORMAT { Ok(body) } else { Err(LoadError::Newer) }
}
