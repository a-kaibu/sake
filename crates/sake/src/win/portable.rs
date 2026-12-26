//! 32 ビットと 64 ビットのどちらの呼び出しからも、同じ処理の関数で受け取れる引数。
//!
//! 処理の関数は引数の組を一つ持ち、どの引数も [`Portable`] で表す。一つの引数は、呼び出し規約がどこから持って来ても、一つの 64 ビットの値
//! (スロット) になる。32 ビットの呼び出しではスタックの語を 0 で伸ばし、64 ビットの呼び出しではレジスタかスタックの値をそのまま使う。
//! 型はスロットから自分の値を作るので、幅を知らない。
//!
//! 表の行は `api!(Dll, "名前", portable 処理)` と書く。[`Portable`] でない引数を持つ処理はこの形で書けず、x64 から直に呼ばれることも無い。
//!
//! ```compile_fail,E0277
//! fn argument<T: sake::win::portable::Portable>() {}
//! argument::<sake::guest::Va>();
//! ```
//!
//! 小数と、32 ビットで二語になる整数には [`Portable`] を実装していない。それらは x64 では別のレジスタか一つのスロットに、32 ビットでは
//! 二語になるので、呼び出し規約が引数ごとの形を知る必要がある。

use sake_win64::call::word_slots;

use super::api::{Call, Form};
use super::args::{FromArg, Hwnd, Index, WindowWord};
use super::ctx::{Ctx, DllState, arg_byte};
use super::leaf::Loans;
use super::{Env, Reply, Windows, state};
use crate::end::End;
use crate::guest::Ptr;

/// 一つのスロットから作れる引数。
pub trait Portable: Sized {
    /// スロット `slot` を型にする。
    fn from_slot(slot: u64) -> Self;
}

impl Portable for Ptr {
    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    fn from_slot(slot: u64) -> Self {
        Ptr::new(slot)
    }
}

/// SIZE_T。ポインタの幅の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeT(pub u64);

impl Portable for SizeT {
    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    fn from_slot(slot: u64) -> Self {
        SizeT(slot)
    }
}

/// LONG_PTR。ポインタの幅の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongPtr(pub u64);

impl Portable for LongPtr {
    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    fn from_slot(slot: u64) -> Self {
        LongPtr(slot)
    }
}

/// 32 ビットの引数は、x64 でもスロットの下の 32 ビットだけを読む (上の語は呼び出し規約が決めない)。
macro_rules! words {
    ($($name:ident),+) => {$(
        impl Portable for $name {
            ///
            /// 篩型で絞らない: 値はどれでも (写すだけ)
            fn from_slot(slot: u64) -> Self {
                let [a, b, c, d, ..] = slot.to_le_bytes();
                <$name as FromArg>::from_arg(u32::from_le_bytes([a, b, c, d]))
            }
        }
    )+};
}

// ハンドル (HWND) は、64 ビットの Windows でも下の 32 ビットだけが意味を持つ。
words!(Hwnd, Index, WindowWord);

/// 引数の組。
pub trait PortableArgs: Sized {
    /// 引数の数。
    const COUNT: usize;

    /// 表の行に書く引数の数。
    const ARGS: u8;

    /// スロットの並びを組にする。数が違えば `None`。
    fn from_slots(slots: &[u64]) -> Option<Self>;
}

/// 長さ `$count` の組の [`PortableArgs`]。
macro_rules! tuples {
    ($($count:literal; $($name:ident $slot:ident),+;)+) => {$(
        impl<$($name: Portable),+> PortableArgs for ($($name,)+) {
            const COUNT: usize = $count;
            const ARGS: u8 = arg_byte($count);

            ///
            /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
            fn from_slots(slots: &[u64]) -> Option<Self> {
                let [$($slot),+]: [u64; $count] = slots.try_into().ok()?;
                Some(($($name::from_slot($slot),)+))
            }
        }
    )+};
}

tuples! {
    1; A1 s1;
    2; A1 s1, A2 s2;
    3; A1 s1, A2 s2, A3 s3;
    4; A1 s1, A2 s2, A3 s3, A4 s4;
    5; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5;
    6; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6;
    7; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7;
    8; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8;
    9; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9;
}

/// 両方の幅の処理の関数の引数の数 (32 ビットの呼び出しで捨てる語の数)。
#[must_use]
pub const fn args_of<D: DllState, A: PortableArgs, F>(_: &F) -> u8
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    A::ARGS
}

/// 表の行の、両方の幅の処理を呼ぶ。
///
/// # Errors
///
/// 引数の数が表と違うか、DLL の状態を借りられないか、処理の関数の失敗。
pub fn dispatch<D: DllState, A: PortableArgs, F>(handler: F, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End>
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    let slots = match call.form {
        Form::Stdcall => Some(call.args.iter().copied().map(u64::from).collect()),
        Form::Slots => word_slots(call.args),
    };
    let args = slots.and_then(|slots: Vec<u64>| A::from_slots(&slots)).ok_or(state("引数の数が表と違う"))?;
    let mut ctx = super::leaf::enter(loans, process, super::api::At { thread: call.thread, eip: call.eip })?;
    let reply = handler(&mut ctx, args)?;
    match D::SETTLE {
        Some(settle) => settle(&mut ctx, reply),
        None => Ok(reply),
    }
}
