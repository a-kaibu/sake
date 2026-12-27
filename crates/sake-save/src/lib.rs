//! どこでも保存の形式。
//!
//! 状態の型に `#[derive(Save)]` を付けると、バイト列にして読み戻せる。バイト列は、ホストの OS・CPU・ポインタの幅・バイトの順に依らずに
//! 読める。並べ方と、型の書き方は `docs/save.md` にある。
//!
//! ```
//! use sake_save::{Save, read, write};
//!
//! #[derive(Save, Debug, PartialEq)]
//! struct Hwnd(u32);
//!
//! #[derive(Save, Debug, PartialEq)]
//! enum Step {
//!     Destroy {
//!         hwnd: Hwnd,
//!     },
//!     Finished(u32),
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
//!     proceed: fn(u32) -> u32,
//! }
//! ```
//!
//! 書いたのと同じソースのビルドだけが読める。欄と種類は並びの順だけで書くので、足し引きも並べ替えも自由で、別のビルドの保存は実行の全体を
//! 開くときに断る。
#![no_std]

extern crate alloc;

#[cfg(flux)]
extern crate flux_core;

mod containers;
#[cfg(feature = "kome")]
mod kernel;
mod nested;
mod values;

use alloc::vec::Vec;
use core::any::Any;

use sake_num::len64;

pub use nested::Nested;
pub use sake_save_macros::Save;

/// 読み込みを拒んだ理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// 保存の形をしていないか、型の約束を守らない。
    Malformed,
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
    /// 形が違えば `Malformed`、値の指す表を渡していなければ `Unlinked`。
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

    /// 欄を一つ、区切って足す。
    pub fn field(&mut self, value: &impl Save) {
        self.chunk(|out| value.save(out));
    }

    /// 列挙の種類の番号を足す。中身は、続けて書く。
    pub fn tag(&mut self, tag: u64) {
        self.number(tag);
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

/// 欄の集まりの、書いた順の中身。
///
/// # Errors
///
/// 欄がちょうど `N` 個でなければ `Malformed`。
pub fn fields<const N: usize>(mut input: Input<'_>) -> Result<[Input<'_>; N], LoadError> {
    let mut found = [input; N];
    for slot in &mut found {
        *slot = input.take()?.ok_or(LoadError::Malformed)?;
    }
    if input.bytes.is_empty() { Ok(found) } else { Err(LoadError::Malformed) }
}

/// 列挙の種類の番号と、中身。
///
/// # Errors
///
/// 番号が無ければ `Malformed`。
pub fn variant(input: Input<'_>) -> Result<(u64, Input<'_>), LoadError> {
    let (tag, rest) = number(input.bytes)?;
    Ok((tag, input.part(rest)))
}

/// 状態の全体を保存にする。
#[must_use]
pub fn write(state: &impl Save) -> Vec<u8> {
    let mut out = Writer::default();
    state.save(&mut out);
    out.bytes
}

/// [`write`] の保存から状態を作り直す。
///
/// # Errors
///
/// 保存の形をしていなければ `Malformed`。
pub fn read<T: Save>(input: &[u8]) -> Result<T, LoadError> {
    read_with(input, &[])
}

/// 静的な表 `tables` を指しうる状態を、[`write`] の保存から作り直す ([`Input::tables`])。
///
/// # Errors
///
/// [`read`] と同じ。`tables` に無いものを指していれば、その値の読み方が決めた理由。
pub fn read_with<T: Save>(input: &[u8], tables: &[&dyn Any]) -> Result<T, LoadError> {
    T::load(Input { bytes: input, tables })
}
