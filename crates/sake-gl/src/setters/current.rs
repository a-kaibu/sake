//! 今の値 (色・法線・色の番号・辺の旗) を置く関数。型の違う形は、引数の語の読み方と成分の倍率 ([`Component`]) だけが違う。

use sake_mem::guest::Va;
use sake_winapi::args::{CharByte, GlInt, Shade, SingleBits};
use sake_winapi::portable::{DoubleBits, Portable};
use sake_winapi::step::{Answer, Halt};

use super::{byte, double, set, single};
use crate::command::Command;
use crate::component::{Component, Stored};
use crate::number::index;
use crate::view::View;

/// 値で渡る成分の型。
pub trait Passed: Component {
    /// 呼び出しの引数の型。
    type Word: Portable + Copy;

    /// 引数の成分の値 (型の幅より上の位は読まない)。
    fn passed(word: Self::Word) -> Self;
}

/// 整数の語の下の位を読む成分の型。
macro_rules! low_parts {
    ($($part:ty),+) => {$(
        impl Passed for $part {
            type Word = GlInt;

            fn passed(GlInt(word): GlInt) -> Self {
                let mut low = [0; size_of::<$part>()];
                for (to, from) in low.iter_mut().zip(word.to_le_bytes()) {
                    *to = from;
                }
                <$part>::from_le_bytes(low)
            }
        }
    )+};
}

low_parts!(i8, u8, i16, u16, i32);

impl Passed for u32 {
    type Word = Shade;

    fn passed(Shade(word): Shade) -> u32 {
        word
    }
}

impl Passed for f32 {
    type Word = SingleBits;

    fn passed(word: SingleBits) -> f32 {
        single(word)
    }
}

impl Passed for f64 {
    type Word = DoubleBits;

    fn passed(word: DoubleBits) -> f64 {
        double(word)
    }
}

/// 番地 `at` の `N` 個の成分を読み、`command` の作る呼び出しを行う。文脈が無ければ何も読まない。
pub(super) fn behind<T: Stored + Default, const N: usize>(mut state: View<'_>, at: Va, command: impl FnOnce([T; N]) -> Command) -> Result<Answer, Halt> {
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let mut bytes = vec![0; index(T::SIZE).saturating_mul(N)];
    state.guest.read_into(at, &mut bytes)?;
    let mut parts = [T::default(); N];
    for (to, from) in parts.iter_mut().zip(T::list(&bytes)) {
        *to = from;
    }
    set(state, command(parts))
}

/// 不透明な色の呼び出し。
fn opaque<T: Component>(color: [T; 3]) -> Command {
    let [red, green, blue] = color.map(Component::color);
    Command::Color([red, green, blue, 1.0])
}

/// 色の呼び出し。
fn colored<T: Component>(color: [T; 4]) -> Command {
    Command::Color(color.map(Component::color))
}

/// 法線の呼び出し。
fn facing<T: Component>(normal: [T; 3]) -> Command {
    Command::Normal(normal.map(Component::normal))
}

/// 色の番号の呼び出し。
fn numbered<T: Component>([value]: [T; 1]) -> Command {
    Command::Index(value.number())
}

/// 辺の旗の呼び出し。
const fn flagged([edge]: [u8; 1]) -> Command {
    Command::Edge(edge)
}

/// `glColor3{b,d,f,i,s,ub,ui,us}(red, green, blue)`。
///
/// # Errors
///
/// 無い。
pub fn color3<T: Passed>(state: View<'_>, (red, green, blue): (T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, opaque([red, green, blue].map(T::passed)))
}

/// `glColor3{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn color3_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 3>(state, at, opaque)
}

/// `glColor4{b,d,f,i,s,ub,ui,us}(red, green, blue, alpha)`。
///
/// # Errors
///
/// 無い。
pub fn color4<T: Passed>(state: View<'_>, (red, green, blue, alpha): (T::Word, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, colored([red, green, blue, alpha].map(T::passed)))
}

/// `glColor4{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn color4_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 4>(state, at, colored)
}

/// `glNormal3{b,d,f,i,s}(nx, ny, nz)`。
///
/// # Errors
///
/// 無い。
pub fn normal3<T: Passed>(state: View<'_>, (x, y, z): (T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, facing([x, y, z].map(T::passed)))
}

/// `glNormal3{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn normal3_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 3>(state, at, facing)
}

/// `glIndex{d,f,i,s,ub}(c)`。
///
/// # Errors
///
/// 無い。
pub fn color_index<T: Passed>(state: View<'_>, (value,): (T::Word,)) -> Result<Answer, Halt> {
    set(state, numbered([T::passed(value)]))
}

/// `glIndex{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn color_index_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 1>(state, at, numbered)
}

/// `glEdgeFlag(flag)`。
///
/// # Errors
///
/// 無い。
pub fn edge_flag(state: View<'_>, (edge,): (CharByte,)) -> Result<Answer, Halt> {
    set(state, Command::Edge(byte(edge)))
}

/// `glEdgeFlagv(flag)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn edge_flag_at(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<u8, 1>(state, at, flagged)
}
