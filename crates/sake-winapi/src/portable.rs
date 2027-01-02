//! 32 ビットと 64 ビットのどちらの呼び出しからも、同じ処理の関数で受け取れる引数。
//!
//! 処理の関数は引数の組を一つ持ち、どの引数も [`Portable`] で表す。一つの引数は、呼び出し規約がどこから持って来ても、一つの 64 ビットの値
//! (スロット) になる。32 ビットの呼び出しではスタックの語を 0 で伸ばし、64 ビットの呼び出しではレジスタかスタックの値をそのまま使う。
//! 型はスロットから自分の値を作るので、幅を知らない。
//!
//! 表の行は `api!(Dll, "名前", portable 処理)` と書く。[`Portable`] でない引数を持つ処理はこの形で書けず、x64 から直に呼ばれることも無い。
//!
//! ```compile_fail,E0277
//! fn argument<T: sake_winapi::portable::Portable>() {}
//! argument::<u32>();
//! ```
//!
//! 32 ビットの番地の型 [`sake_mem::guest::Va`] で受ける引数は、4 GiB から先の番地を切り詰めずに断る。そういう番地にも答える関数は
//! [`sake_mem::guest::Ptr`] で受ける。
//!
//! ```
//! use sake_winapi::portable::Portable;
//! let width = sake_winapi::word::Word::Wide;
//! assert!(sake_mem::guest::Va::from_slot(0xffff_ffff, width).is_ok());
//! assert!(sake_mem::guest::Va::from_slot(1 << 32, width).is_err());
//! ```
//!
//! 引数の型は、x64 の値の何を読むか ([`Class`]) を持つ。32 ビットの値 (DWORD・int・ハンドル) は下の 32 ビットだけを読み、番地は 4 GiB より
//! 下でなければ呼び出しを名前を付けて止める。どの型がどれかは、型情報の表の引数の種類と合うことを試験 (`sake-windows` の shelf) が確かめる。
//! 型を足すときは [`crate::portable_low`] か [`crate::portable_address`] を書く。
//!
//! 小数と、32 ビットで二語になる整数には [`Portable`] を実装していない。それらは x64 では別のレジスタか一つのスロットに、32 ビットでは
//! 二語になるので、呼び出し規約が引数ごとの形を知る必要がある。

mod outs;
mod shapes;
mod sizes;
mod tuples;
mod words;
#[cfg(test)]
mod tests;

use sake_mem::guest::{Ptr, Va};
use sake_win64::types::{Kind, narrow_word};
pub use sake_win64::types::Lost;

use crate::args::*;
use crate::word::Word;

pub use outs::{Encoded, HandleOut, PointerList, WordOut};
pub use shapes::{InterfaceAt, BrowseInfoAt, TouchInputsAt, GestureInfoAt, GdiplusInputAt, GdiplusOutputAt, BufferListAt, PaddingAt, PropertyAt, CredentialAt, MemoryCountersOut, ExplicitAccessAt, TrusteeAt, TargetInformationAt, CodeAt, FlashInfoIn, HandlesIn, IconInfoIn, IconInfoOut, IoStatusAt, MediaTypeAt, IeProxyOut, AddrInfoAt, FileInfoAt, FileOpAt, WaveHeaderAt, StreamHeaderAt, PropVariantAt, AuthServicesAt, SafeArrayAt, DsBufferDescAt, DsNotifiesAt, StatStgAt, SuggestedAt, DriverDetailsAt, MixerLineAt, MixerControlsAt, MixerDetailsAt, MciParamsAt, MmioInfoAt, ImageInfoAt, DrawParamsAt, ShellExecuteAt, FdSetAt, FdsaAt, PaintParamsAt, WsaDataOut, UrlComponentsAt, TabDefAt, StringListAt, DnsRecordAt, MsgAt, OverlappedAt, PaintStructAt, ProcessorInfoAt, SectionAt, SecurityIn, ProcessInformationOut, StartupInfoIn, StartupInfoOut, SystemInfoOut, VariantAt, WndClassIn};
pub use sizes::{AffinityMask, ArrayIndex, ByteSize, GuidValue, LargeInteger, LongPtr, PointerId, PtrDiff, SizeT, TraceHandle};
pub use tuples::PortableArgs;
pub use words::{MessageLparam, MessageWparam, ProcedureLparam};

/// x64 の値の何を読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// 下の 32 ビット (DWORD・int・ハンドル)。上は呼び出し規約が決めないか、下の符号を広げたもの。
    Low,
    /// 番地。4 GiB より下でなければ呼び出しを止める。
    Address,
    /// 64 ビットの全部 (処理の関数が幅を知る)。
    Full,
    /// 単精度の小数のビット列。x64 の呼び出しの初めの四つは同じ番の XMM レジスタで渡り、下の 32 ビットだけを読む。
    Single,
    /// 倍精度の小数のビット列。x64 の呼び出しの初めの四つは同じ番の XMM レジスタで渡り、32 ビットの呼び出しは下の語が先の二語。
    Double,
    /// x64 の呼び出しの可変長引数の列の番地。呼び出しの口が、レジスタの値を呼び出し元の置き場に書き戻して番地を作る。
    VaList,
}

impl Class {
    /// スロット `slot` を、32 ビットの引数の語にする。
    ///
    /// # Errors
    ///
    /// 番地かポインタの幅の値が 32 ビットに収まらない。
    pub fn word(self, slot: u64) -> Result<u32, Lost> {
        if self == Self::Single {
            let [low_0, low_1, low_2, low_3, ..] = slot.to_le_bytes();
            return Ok(u32::from_le_bytes([low_0, low_1, low_2, low_3]));
        }
        narrow_word(match self {
            Self::Low => Kind::Handle,
            Self::Address | Self::Full | Self::Single | Self::Double | Self::VaList => Kind::Pointer,
        }, slot)
    }
}

/// 一つのスロットから作れる引数。
pub trait Portable: Sized {
    /// スロットの何を読むか。
    const CLASS: Class;

    /// 32 ビットの呼び出しで使うスタックの語の数。x64 ではどの引数も一つのスロット。
    const WORDS: usize = 1;

    /// スロット `slot` を型にする。`width` は呼んだプログラムの番地の幅 (書き戻し先の型だけが持つ)。
    ///
    /// # Errors
    ///
    /// 番地が 32 ビットに収まらない。
    fn from_slot(slot: u64, width: Word) -> Result<Self, Lost>;

    /// 呼び出しのスタックの語 (32 ビットの呼び出しでは [`Portable::WORDS`] 個、x64 では一つ) を型にする。二語は下の語が先の 64 ビット。
    ///
    /// # Errors
    ///
    /// [`Portable::from_slot`] と同じ。
    fn from_words(words: &[u64], width: Word) -> Result<Self, Lost> {
        let slot = match *words {
            [low, high, ..] => tuples::joined(low, high),
            [slot] => slot,
            [] => 0,
        };
        Self::from_slot(slot, width)
    }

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
        impl $crate::portable::Portable for $name {
            const CLASS: $crate::portable::Class = $crate::portable::Class::$class;

            fn from_slot(slot: u64, _: $crate::word::Word) -> Result<Self, $crate::portable::Lost> {
                $crate::portable::Class::$class.word(slot).map(<$name as $crate::args::FromArg>::from_arg)
            }

            fn drawing_dc(&self) -> Option<u32> {
                $crate::args::FromArg::drawing_dc(self)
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

crate::portable_as!(Single; SingleBits, sake_vector::real::Real);

/// 倍精度の小数の引数のビット列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoubleBits(pub u64);

impl Portable for DoubleBits {
    const CLASS: Class = Class::Double;
    const WORDS: usize = 2;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(Self(slot))
    }
}

/// x64 の可変長引数の列の番地 (一つの引数は 8 バイト)。処理の関数の引数の終わりに置く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaList(pub Va);

impl Portable for VaList {
    const CLASS: Class = Class::VaList;

    fn from_slot(slot: u64, _: crate::word::Word) -> Result<Self, Lost> {
        Class::VaList.word(slot).map(|address| Self(Va::new(address)))
    }
}


crate::portable_low! {
    Hdc, Hwnd, Index, WindowWord, Handle, AccessMask, Bool32, Capacity,
    CodePageNumber, DataLength, ExceptionCode, ExitNumber, Flags, WorkOrder, HeapHandle, Hglobal, Hinstance,
    Hfile, Hrsrc, Psid, Psd, WideUnit, LocaleNumber, Millis, Number, Offset, Passed,
    ErrorCode, HostLong, HostShort, InAddr, WsaVersion,
    AddressFamily, SocketKind, Protocol, SocketHandle, SockOptLevel, SockOptName, IoctlCode,
    ProcessNumber, SeekOrigin, Hkey, ValueType, Reserved, Options, Protection, AlgorithmId,
    InfoClass, ProviderType, CharByte, Coord, Hbitmap, Hrgn, RasterOp, RecordableDc, Color, Pixel,
    Extent, Blend, ClipboardFormat, D3dFormat, D3dPool, ShaderNumber, StateBlockNumber, Haccel, Hbrush, Hicon, Hmenu, Hmonitor, ScanCode,
    ShowCommand, ThreadNumber, MenuItem, ScrollBar, VirtualKey, ImageList, EnumNumber, Htheme,
    Himc, Csidl, Span, Factor, MessageNumber, FileAttributes, SidParts, SubAuthority, Alpha, BufferFormat, PropertyPage, FloodKind,
    GlEnum, GlInt, TimerNumber, DeviceNumber, Mixer, WaveOut, MmioHandle, Fourcc, FeatureLevel, Revision, SidKind, Hcolorspace, Hpalette, Hkl, TaskHandle,
    GlBits, HookHandle, Shade, DxgiFormat, DeviceNotify, AcmHandle, VariantBool, MovieNumber, PriorityNumber, Period,
}
// HDRAWDIB と HPAINTBUFFER は型の表でポインタの幅の符号付きの整数なので、64 ビットの全部を読み、下の 32 ビットの符号を広げた値だけを受ける。
macro_rules! signed_handles {
    ($($name:ident),+) => {$(
        impl Portable for $name {
            const CLASS: Class = Class::Full;

            fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
                narrow_word(Kind::Signed, slot).map(Self::from_arg)
            }
        }
    )+};
}
signed_handles!(DrawDib, PaintBuffer);

// GDI+ の物は中身の見えない構造体を指す番地で、x64 でも 64 ビットの全部が値。sake の渡す番地は 4 GiB より下なので、超える値は呼び出しを止める。
macro_rules! object_pointers {
    ($($name:ident),+) => {$(
        impl Portable for $name {
            const CLASS: Class = Class::Full;

            fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
                Class::Address.word(slot).map(Self::from_arg)
            }
        }
    )+};
}
object_pointers!(GpAttributes, GpBrush, GpCap, GpCollection, GpEffect, GpFamily, GpFont, GpFormat, GpGraphics, GpImage, GpMatrix, GpPath, GpPen, GpRegion);

// オブジェクトの関数の表は呼ぶ側 (ole32 の object) が呼んだプログラムの幅で読む。
crate::portable_address!(ComObject, Param, WordInOut, Va);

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

/// 32 ビットのスタックに `words` 語の引数があるときの、そのバイト数。
#[must_use]
pub fn stacked_bytes(words: u8) -> usize {
    usize::from(words).saturating_mul(4)
}
