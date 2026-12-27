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
//! argument::<u32>();
//! ```
//!
//! 32 ビットの番地の型 [`crate::guest::Va`] で受ける引数は、4 GiB から先の番地を切り詰めずに断る。そういう番地にも答える関数は
//! [`crate::guest::Ptr`] で受ける。
//!
//! ```
//! use sake::win::portable::Portable;
//! assert!(sake::guest::Va::from_slot(0xffff_ffff).is_ok());
//! assert!(sake::guest::Va::from_slot(1 << 32).is_err());
//! ```
//!
//! 引数の型は、x64 の値の何を読むか ([`Class`]) を持つ。32 ビットの値 (DWORD・int・ハンドル) は下の 32 ビットだけを読み、番地は 4 GiB より
//! 下でなければ呼び出しを名前を付けて止める。どの型がどれかは、型情報の表の引数の種類と合うことを試験 (`sake-windows` の shelf) が確かめる。
//! 型を足すときは [`crate::portable_low`] か [`crate::portable_address`] を書く。
//!
//! 小数と、32 ビットで二語になる整数には [`Portable`] を実装していない。それらは x64 では別のレジスタか一つのスロットに、32 ビットでは
//! 二語になるので、呼び出し規約が引数ごとの形を知る必要がある。

use sake_ordered::BTreeSet;
use sake_win64::types::{Kind, narrow_word};
pub use sake_win64::types::Lost;

use super::api::{Call, MAX_ARGS};
use super::args::{
    AccessMask, Bool32, Capacity, ClipboardFormat, CodePageNumber, Color, Coord, Csidl, DataLength, EnumNumber, ExitNumber, Extent, Flags, FromArg,
    Haccel, Hbitmap, Hbrush, Hdc, HeapHandle, Hglobal, Hicon, Himc, Hinstance, Hkey, Hmenu, Hmonitor, Hrgn, Htheme, Hwnd, ImageList, Index,
    LocaleNumber, MenuItem, Millis, Number, Offset, Param, Passed, ProcessNumber, RasterOp, RecordableDc, Reserved, ScanCode, ScrollBar, SeekOrigin,
    ShowCommand, TextIn, TextOut, ThreadNumber, ValueType, VirtualKey, WindowWord, WordInOut,
};
use super::handles::Handle;
use super::ctx::{Ctx, DllState, arg_byte};
use super::leaf::Loans;
use super::{Env, Reply, Windows, state};
use crate::end::{End, Unsupported};
use crate::guest::{Ptr, Va};

/// x64 の値の何を読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// 下の 32 ビット (DWORD・int・ハンドル)。上は呼び出し規約が決めないか、下の符号を広げたもの。
    Low,
    /// 番地。4 GiB より下でなければ呼び出しを止める。
    Address,
    /// 64 ビットの全部 (処理の関数が幅を知る)。
    Full,
}

impl Class {
    /// スロット `slot` を、32 ビットの引数の語にする。
    ///
    /// # Errors
    ///
    /// 番地かポインタの幅の値が 32 ビットに収まらない。
    ///
    /// 篩型で絞らない: 値はどれでも (収まらなければ断る)
    pub fn word(self, slot: u64) -> Result<u32, Lost> {
        narrow_word(match self {
            Self::Low => Kind::Handle,
            Self::Address | Self::Full => Kind::Pointer,
        }, slot)
    }
}

/// 一つのスロットから作れる引数。
pub trait Portable: Sized {
    /// スロットの何を読むか。
    const CLASS: Class;

    /// スロット `slot` を型にする。
    ///
    /// # Errors
    ///
    /// 番地が 32 ビットに収まらない。
    fn from_slot(slot: u64) -> Result<Self, Lost>;

    /// 描く先の DC のハンドルなら、その値 ([`FromArg::drawing_dc`])。
    fn drawing_dc(&self) -> Option<u32> {
        None
    }
}

/// 32 ビットの語から作る型 ([`FromArg`]) に、x64 の読み方 `$class` で [`Portable`] を実装する。
#[doc(hidden)]
#[macro_export]
macro_rules! portable_as {
    ($class:ident; $($name:ty),+ $(,)?) => {$(
        impl $crate::win::portable::Portable for $name {
            const CLASS: $crate::win::portable::Class = $crate::win::portable::Class::$class;

            ///
            /// 篩型で絞らない: 値はどれでも (収まらなければ断る)
            fn from_slot(slot: u64) -> Result<Self, $crate::win::portable::Lost> {
                $crate::win::portable::Class::$class.word(slot).map(<$name as $crate::win::args::FromArg>::from_arg)
            }

            fn drawing_dc(&self) -> Option<u32> {
                $crate::win::args::FromArg::drawing_dc(self)
            }
        }
    )+};
}

/// 64 ビットでも下の 32 ビットだけを読む引数 (DWORD・int・ハンドル) の型。
#[macro_export]
macro_rules! portable_low {
    ($($name:ty),+ $(,)?) => {
        $crate::portable_as!(Low; $($name),+);
    };
}

/// 番地を持つ引数の型。
#[macro_export]
macro_rules! portable_address {
    ($($name:ty),+ $(,)?) => {
        $crate::portable_as!(Address; $($name),+);
    };
}

crate::portable_low!(Hdc, Hwnd, Index, WindowWord, Handle);
crate::portable_low!(AccessMask, Bool32, Capacity, CodePageNumber, DataLength, ExitNumber, Flags, HeapHandle, Hglobal, Hinstance, LocaleNumber, Millis, Number, Offset, Passed, ProcessNumber, SeekOrigin);
crate::portable_low!(Hkey);
crate::portable_low!(ValueType);
crate::portable_low!(Reserved);
crate::portable_low!(Coord);
crate::portable_low!(Hbitmap);
crate::portable_low!(Hrgn);
crate::portable_low!(RasterOp);
crate::portable_low!(RecordableDc);
crate::portable_low!(Color);
crate::portable_low!(Extent);
crate::portable_low!(ClipboardFormat);
crate::portable_low!(Haccel);
crate::portable_low!(Hbrush);
crate::portable_low!(Hicon);
crate::portable_low!(Hmenu);
crate::portable_low!(Hmonitor);
crate::portable_low!(ScanCode);
crate::portable_low!(ShowCommand);
crate::portable_low!(ThreadNumber);
crate::portable_low!(MenuItem);
crate::portable_low!(ScrollBar);
crate::portable_low!(VirtualKey);
crate::portable_low!(ImageList, EnumNumber, Htheme, Himc, Csidl);
crate::portable_address!(Param, WordInOut, Va);

impl<E> Portable for TextIn<E> {
    const CLASS: Class = Class::Address;

    ///
    /// 篩型で絞らない: 値はどれでも (収まらなければ断る)
    fn from_slot(slot: u64) -> Result<Self, Lost> {
        Class::Address.word(slot).map(Self::from_arg)
    }
}

impl<E> Portable for TextOut<E> {
    const CLASS: Class = Class::Address;

    ///
    /// 篩型で絞らない: 値はどれでも (収まらなければ断る)
    fn from_slot(slot: u64) -> Result<Self, Lost> {
        Class::Address.word(slot).map(Self::from_arg)
    }
}

impl Portable for Ptr {
    const CLASS: Class = Class::Full;

    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    fn from_slot(slot: u64) -> Result<Self, Lost> {
        Ok(Ptr::new(slot))
    }
}

/// SIZE_T。ポインタの幅の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeT(pub u64);

impl Portable for SizeT {
    const CLASS: Class = Class::Full;

    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    fn from_slot(slot: u64) -> Result<Self, Lost> {
        Ok(SizeT(slot))
    }
}

/// LONG_PTR。ポインタの幅の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongPtr(pub u64);

impl Portable for LongPtr {
    const CLASS: Class = Class::Full;

    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    fn from_slot(slot: u64) -> Result<Self, Lost> {
        Ok(LongPtr(slot))
    }
}

/// 引数の組。
pub trait PortableArgs: Sized {
    /// 引数の数。
    const COUNT: usize;

    /// 表の行に書く引数の数。
    const ARGS: u8;

    /// スロットの並びを組にする。数が違えば `None`、値が型に収まらなければその理由。
    fn from_slots(slots: &[u64]) -> Option<Result<Self, Lost>>;

    /// 組の中の描く先の DC に、`recording` に入るものがあるか。
    fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool;

    /// 引数ごとの読み方 (型情報の表と突き合わせる)。
    fn classes() -> Vec<Class>;
}

impl PortableArgs for () {
    const COUNT: usize = 0;
    const ARGS: u8 = 0;

    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    fn from_slots(slots: &[u64]) -> Option<Result<Self, Lost>> {
        slots.is_empty().then_some(Ok(()))
    }

    fn any_drawing_dc(&self, _recording: &BTreeSet<u32>) -> bool {
        false
    }

    fn classes() -> Vec<Class> {
        Vec::new()
    }
}

/// 長さ `$count` の組の [`PortableArgs`]。
macro_rules! tuples {
    ($($count:literal; $($name:ident $slot:ident),+;)+) => {$(
        impl<$($name: Portable),+> PortableArgs for ($($name,)+) {
            const COUNT: usize = $count;
            const ARGS: u8 = arg_byte($count);

            ///
            /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
            fn from_slots(slots: &[u64]) -> Option<Result<Self, Lost>> {
                let [$($slot),+]: [u64; $count] = slots.try_into().ok()?;
                Some((|| Ok(($($name::from_slot($slot)?,)+)))())
            }

            fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool {
                let ($($slot,)+) = self;
                $(
                    if let Some(dc) = $slot.drawing_dc()
                        && recording.contains(&dc)
                    {
                        return true;
                    }
                )+
                false
            }

            fn classes() -> Vec<Class> {
                vec![$($name::CLASS),+]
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
    10; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10;
    11; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11;
    12; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12;
    13; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12, A13 s13;
    14; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12, A13 s13, A14 s14;
}

/// 両方の幅の処理の関数の引数の数 (32 ビットの呼び出しで捨てる語の数)。
#[must_use]
pub const fn args_of<D: DllState, A: PortableArgs, F>(_: &F) -> u8
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    A::ARGS
}

/// 両方の幅の処理の関数の、引数の読み方。
#[must_use]
pub const fn classes_of<D: DllState, A: PortableArgs, F>(_: &F) -> fn() -> Vec<Class>
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    A::classes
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
    let mut slots = [0; MAX_ARGS];
    let args = call.form.slots(call.args, &mut slots).and_then(A::from_slots).ok_or(state("引数の数が表と違う"))?;
    let args = args.map_err(|lost| End::Unsupported(Unsupported::Wide { api: call.name, lost }))?;
    let mut ctx = super::leaf::enter(loans, process, super::api::At { thread: call.thread, eip: call.eip })?;
    super::ctx::refuse_recording(args.any_drawing_dc(&ctx.core().recording_dcs), call.name)?;
    let reply = handler(&mut ctx, args)?;
    match D::SETTLE {
        Some(settle) => settle(&mut ctx, reply),
        None => Ok(reply),
    }
}
