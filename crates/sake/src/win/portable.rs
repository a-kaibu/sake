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
//! let width = sake::win::word::Word::Wide;
//! assert!(sake::guest::Va::from_slot(0xffff_ffff, width).is_ok());
//! assert!(sake::guest::Va::from_slot(1 << 32, width).is_err());
//! ```
//!
//! 引数の型は、x64 の値の何を読むか ([`Class`]) を持つ。32 ビットの値 (DWORD・int・ハンドル) は下の 32 ビットだけを読み、番地は 4 GiB より
//! 下でなければ呼び出しを名前を付けて止める。どの型がどれかは、型情報の表の引数の種類と合うことを試験 (`sake-windows` の shelf) が確かめる。
//! 型を足すときは [`crate::portable_low`] か [`crate::portable_address`] を書く。
//!
//! 小数と、32 ビットで二語になる整数には [`Portable`] を実装していない。それらは x64 では別のレジスタか一つのスロットに、32 ビットでは
//! 二語になるので、呼び出し規約が引数ごとの形を知る必要がある。

use std::marker::PhantomData;

use sake_ordered::BTreeSet;
use sake_win64::types::{Kind, narrow_word, widen_word};
pub use sake_win64::types::Lost;

use super::api::{Call, Form, MAX_ARGS};
use super::args::{
    AccessMask, Bool32, Capacity, ClipboardFormat, CodePageNumber, Color, Coord, Csidl, DataLength, EnumNumber, ExceptionCode, ExitNumber, Extent, Flags, FromArg,
    Haccel, Hbitmap, Hbrush, Hcrypt, Hdc, HeapHandle, Hglobal, Hicon, Himc, Hinstance, Hrsrc, Psid, WideUnit, Hkey, Hmenu, Hmonitor, Hrgn, Htheme, Hwnd, ImageList, Index,
    AlgorithmId, ComObject, InfoClass, ProviderType, LocaleNumber, MenuItem, Millis, Number, Offset, Options, Protection, Param, Passed, ProcessNumber, RasterOp, RecordableDc, Reserved, ScanCode, ScrollBar, SeekOrigin,
    ShowCommand, TextIn, TextOut, ThreadNumber, ValueType, VirtualKey, WindowWord, WordInOut,
};
use super::handles::Handle;
use super::ctx::{Ctx, DllState, Within, alone, arg_byte, requesting};
use super::leaf::{Loans, Requests};
use super::word::Word;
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

    /// スロット `slot` を型にする。`width` は呼んだプログラムの番地の幅 (書き戻し先の型だけが持つ)。
    ///
    /// # Errors
    ///
    /// 番地が 32 ビットに収まらない。
    fn from_slot(slot: u64, width: Word) -> Result<Self, Lost>;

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

            fn from_slot(slot: u64, _: $crate::win::word::Word) -> Result<Self, $crate::win::portable::Lost> {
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
crate::portable_low!(AccessMask, Bool32, Capacity, CodePageNumber, DataLength, ExceptionCode, ExitNumber, Flags, HeapHandle, Hglobal, Hinstance, Hrsrc, Psid, WideUnit, LocaleNumber, Millis, Number, Offset, Passed, ProcessNumber, SeekOrigin);
crate::portable_low!(Hkey);
crate::portable_low!(ValueType);
crate::portable_low!(Reserved);
crate::portable_low!(Options);
crate::portable_low!(Protection);
crate::portable_low!(AlgorithmId, InfoClass, ProviderType);
crate::portable_low!(Coord);
crate::portable_low!(Hbitmap);
// オブジェクトの関数の表は呼ぶ側 (ole32 の object) が呼んだプログラムの幅で読む。
crate::portable_address!(ComObject);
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

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(Self::from_arg)
    }
}

impl<E> Portable for TextOut<E> {
    const CLASS: Class = Class::Address;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(Self::from_arg)
    }
}

impl Portable for Ptr {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(Ptr::new(slot))
    }
}

/// SIZE_T。ポインタの幅の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeT(pub u64);

impl Portable for SizeT {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(SizeT(slot))
    }
}

/// SIZE_T の大きさのうち、ゲストの 4 GiB の番地の空間で数えられるもの。x64 の呼び出しがそれより大きい値を渡せば、
/// 関数を呼ばずに理由を言って止まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteSize(pub u32);

impl Portable for ByteSize {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(ByteSize)
    }
}

/// DWORD_PTR の CPU のマスク。x64 は 64 個の CPU のビットを持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AffinityMask(pub u64);

impl Portable for AffinityMask {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(AffinityMask(slot))
    }
}

/// HCRYPTPROV・HCRYPTKEY・HCRYPTHASH は ULONG_PTR。sake が作るハンドルは 32 ビットに収まる。
impl Portable for Hcrypt {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(Self::from_arg)
    }
}

impl HandlesIn {
    /// 一つの要素のバイト数。
    #[must_use]
    pub const fn stride(self) -> usize {
        match self.width {
            Word::Narrow => 4,
            Word::Wide => 8,
        }
    }

    /// 読んだバイト `bytes` のハンドルの並び。32 ビットのハンドルの符号を広げた形でない要素があれば `None`。
    #[must_use]
    pub fn handles(self, bytes: &[u8]) -> Option<Vec<u32>> {
        match self.width {
            Word::Narrow => Some(bytes.as_chunks().0.iter().copied().map(u32::from_le_bytes).collect()),
            Word::Wide => bytes.as_chunks().0.iter().map(|element| narrow_word(Kind::Handle, u64::from_le_bytes(*element)).ok()).collect(),
        }
    }
}

/// LONG_PTR。ポインタの幅の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongPtr(pub u64);

impl Portable for LongPtr {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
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
    fn from_slots(slots: &[u64], width: Word) -> Option<Result<Self, Lost>>;

    /// 組の中の描く先の DC に、`recording` に入るものがあるか。
    fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool;

    /// 引数ごとの読み方 (型情報の表と突き合わせる)。
    fn classes() -> Vec<Class>;
}

impl PortableArgs for () {
    const COUNT: usize = 0;
    const ARGS: u8 = 0;

    fn from_slots(slots: &[u64], _: Word) -> Option<Result<Self, Lost>> {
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

            fn from_slots(slots: &[u64], width: Word) -> Option<Result<Self, Lost>> {
                let [$($slot),+]: [u64; $count] = slots.try_into().ok()?;
                Some((|| Ok(($($name::from_slot($slot, width)?,)+)))())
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

/// 書き戻し先に書くバイト (プログラムの番地の幅)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoded {
    /// 32 ビットのプログラムの 4 バイト。
    Narrow([u8; 4]),
    /// x64 のプログラムの 8 バイト。
    Wide([u8; 8]),
}

impl std::ops::Deref for Encoded {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Narrow(bytes) => bytes,
            Self::Wide(bytes) => bytes,
        }
    }
}

/// ハンドル・番地・大きさを書き戻す引数の型を作る。書くバイトは [`Encoded`] でしか作れないので、処理の関数は幅を取り違えない。
/// `$kind` は x64 へ広げるときの型情報の表の種類 (ハンドルは符号を、番地と大きさは 0 を広げる)。
macro_rules! out_types {
    ($($(#[$doc:meta])* $name:ident: $kind:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            at: Va,
            width: Word,
        }

        impl $name {
            /// 4 バイトの書き戻し先。`apis.tsv` で幅を変えて呼ぶ 32 ビットの行が、写しの番地を渡すのに使う。
            #[must_use]
            pub const fn narrow(at: Va) -> Self {
                Self { at, width: Word::Narrow }
            }

            /// 書き戻し先の番地。
            #[must_use]
            pub const fn at(self) -> Va {
                self.at
            }

            /// 32 ビットの形の書き戻し先か。
            #[must_use]
            pub const fn is_narrow(self) -> bool {
                matches!(self.width, Word::Narrow)
            }

            /// 32 ビットの値 `value` を書くときのバイト。
            #[must_use]
            pub fn encoded(self, value: u32) -> Encoded {
                match self.width {
                    Word::Narrow => Encoded::Narrow(value.to_le_bytes()),
                    Word::Wide => Encoded::Wide(widen_word(Kind::$kind, value).to_le_bytes()),
                }
            }
        }

        impl FromArg for $name {
            fn from_arg(word: u32) -> Self {
                Self::narrow(Va::new(word))
            }
        }

        impl Portable for $name {
            const CLASS: Class = Class::Full;

            fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
                Class::Address.word(slot).map(|at| Self { at: Va::new(at), width })
            }
        }
    )+};
}

out_types! {
    /// ハンドルの書き戻し先。
    HandleOut: Handle,
    /// 番地か大きさ (ポインタの幅の符号の無い値) の書き戻し先。
    WordOut: Unsigned,
}

/// 指す先の形が番地の幅で違う引数の型を作る。番地と幅を持ち、32 ビットの呼び出しは `narrow` で作る。
macro_rules! width_shaped {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            at: Va,
            width: Word,
        }

        impl $name {
            /// 32 ビットの形のもの。
            #[must_use]
            pub const fn narrow(at: Va) -> Self {
                Self { at, width: Word::Narrow }
            }

            /// 指す先の番地。
            #[must_use]
            pub const fn at(self) -> Va {
                self.at
            }

            /// プログラムの番地の幅。
            #[must_use]
            pub const fn width(self) -> Word {
                self.width
            }
        }

        impl FromArg for $name {
            fn from_arg(word: u32) -> Self {
                Self::narrow(Va::new(word))
            }
        }

        impl Portable for $name {
            const CLASS: Class = Class::Full;

            fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
                Class::Address.word(slot).map(|at| Self { at: Va::new(at), width })
            }
        }
    )+};
}

width_shaped! {
    /// SECURITY_ATTRIBUTES を指す引数。構造体の形は番地の幅で違う (記述子の欄が 4 バイトか 8 バイト) ので、欄の場所はこの型が持つ。
    SecurityIn,
    /// HANDLE の並びを指す引数。要素の大きさは番地の幅で違う。
    HandlesIn,
    /// SYSTEM_INFO の書き戻し先。番地とマスクの欄は幅で違う。
    SystemInfoOut,
    /// STARTUPINFO の書き戻し先。番地とハンドルの欄は幅で違う。
    StartupInfoOut,
    /// VARIANT の番地。全体の長さは幅で違うが、種類と値の欄の位置は同じ。
    VariantAt,
    /// IO_STATUS_BLOCK の番地。欄の幅が違う。
    IoStatusAt,
    /// SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX の書き戻し先。中の番地の幅の欄がある。
    ProcessorInfoAt,
    /// CRITICAL_SECTION の番地。
    SectionAt,
    /// OVERLAPPED の番地。欄の位置は幅で違う。
    OverlappedAt,
    /// プログラムの関数の番地。呼ぶ形は幅で違う。
    CodeAt,
    /// FLASHWINFO を指す引数。HWND の欄の大きさと場所が番地の幅で違う。
    FlashInfoIn,
}

impl SecurityIn {
    /// NULL か。
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.at.get() == 0
    }
}

/// 両方の幅の処理の関数。`M` は関数の形の印 ([`Alone`]、[`Requesting`])。
pub trait PortableHandler<M>: Copy {
    /// 表の行に書く引数の数。
    const ARGS: u8;

    /// 引数ごとの読み方。
    const CLASSES: fn() -> Vec<Class>;

    /// 表の行の処理を呼ぶ。
    ///
    /// # Errors
    ///
    /// 引数の数が表と違うか、DLL の状態を借りられないか、処理の関数の失敗。
    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End>;
}

/// 自分の DLL だけで済む処理の関数 (`fn(&mut Ctx<D>, A)`) の印。
pub struct Alone<D, A>(PhantomData<fn() -> (D, A)>);

/// 葉の DLL にも頼む処理の関数 (`fn(&mut Ctx<D>, Requests, A)`、`D` は本体の DLL) の印。
pub struct Requesting<D, A>(PhantomData<fn() -> (D, A)>);

/// 呼び出しのスロットを、引数の組 `A` にする。
fn read<A: PortableArgs>(call: &Call<'_>) -> Result<A, End> {
    let mut slots = [0; MAX_ARGS];
    let args = call.form.slots(call.args, &mut slots).and_then(|slots| A::from_slots(slots, match call.form {
        Form::Stdcall => Word::Narrow,
        Form::Slots => Word::Wide,
    })).ok_or(state("引数の数が表と違う"))?;
    args.map_err(|lost| End::Unsupported(Unsupported::Wide { api: call.name, lost }))
}

impl<F, D: DllState, A: PortableArgs> PortableHandler<Alone<D, A>> for F
where
    F: Copy + for<'w, 'e> Fn(&mut Ctx<'w, 'e, D>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = A::ARGS;
    const CLASSES: fn() -> Vec<Class> = A::classes;

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        alone(self, (loans, process), call, read::<A>(call), A::any_drawing_dc)
    }
}

impl<F, D: DllState<Lent = Within, Side = Within, Under = Within>, A: PortableArgs> PortableHandler<Requesting<D, A>> for F
where
    F: Copy + for<'w, 'e, 'a, 'l> Fn(&mut Ctx<'w, 'e, D>, Requests<'a, 'l>, A) -> Result<Reply, End>,
{
    const ARGS: u8 = A::ARGS;
    const CLASSES: fn() -> Vec<Class> = A::classes;

    fn handle(self, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
        requesting(self, (loans, process), call, read::<A>(call), A::any_drawing_dc)
    }
}

/// 両方の幅の処理の関数の引数の数 (32 ビットの呼び出しで捨てる語の数)。
#[must_use]
pub const fn args_of<M, H: PortableHandler<M>>(_: &H) -> u8 {
    H::ARGS
}

/// 両方の幅の処理の関数の、引数の読み方。
#[must_use]
pub const fn classes_of<M, H: PortableHandler<M>>(_: &H) -> fn() -> Vec<Class> {
    H::CLASSES
}

/// 表の行の、両方の幅の処理を呼ぶ。
///
/// # Errors
///
/// [`PortableHandler::handle`] のもの。
pub fn dispatch<M, H: PortableHandler<M>>(handler: H, loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), call: &Call<'_>) -> Result<Reply, End> {
    handler.handle(loans, process, call)
}
