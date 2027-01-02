//! 型つきの API の引数。ゲストの語を、使い方が型で決まる値にする。
//!
//! 生の `u32` は [`FromArg`] でないので、`api!` の表の行の処理の引数にできない。
//!
//! ```compile_fail,E0277
//! fn argument<T: sake_winapi::args::FromArg>() {}
//! argument::<u32>();
//! ```
//!
//! A 版と W 版の文字列は別の型で、取り違えると通らない。
//!
//! ```compile_fail,E0308
//! use sake_winapi::args::{Ansi, TextIn, Wide};
//! fn wide(_: TextIn<Wide>) {}
//! fn mixed(text: TextIn<Ansi>) {
//!     wide(text);
//! }
//! ```
//!
//! 読む文字列は書き先にできない。
//!
//! ```compile_fail,E0308
//! use sake_winapi::args::{Ansi, TextIn, TextOut};
//! fn write(_: TextOut<Ansi>) {}
//! fn swapped(source: TextIn<Ansi>) {
//!     write(source);
//! }
//! ```

mod names;

use core::marker::PhantomData;

use sake_mem::guest::Va;

pub use names::*;

/// 引数の数の上限 (IDWriteTextAnalyzer::GetGlyphPlacements の this を含めた 19)。表は表の行ごとに、引数の数がこれを超えないことをコンパイルで確かめる。
pub const MAX_ARGS: usize = 19;
// 表の行の引数の数 ([`arg_byte`]) は数の下位のバイトを数とする。
const _: () = assert!(MAX_ARGS <= 0xFF, "MAX_ARGS が u8 に収まらない");

/// 引数の数を表の行の 1 バイトにする。[`MAX_ARGS`] を超える数はコンパイルで拒む。
///
/// # Panics
///
/// `count` が [`MAX_ARGS`] を超える (定数で呼ぶので、コンパイルが止まる)。
#[flux_rs::spec(fn(usize{v: v <= 15}) -> u8)]
#[must_use]
pub const fn arg_byte(count: usize) -> u8 {
    assert!(count <= MAX_ARGS, "引数の数が MAX_ARGS を超える");
    let [low, ..] = count.to_le_bytes();
    low
}

/// 表の行の処理が引数に取れる型。スタックの 4 バイトの語一つから作る。整数そのもの (`u32` など) には実装しない。
pub trait FromArg: Sized {
    /// 語 `raw` を型にする。
    fn from_arg(raw: u32) -> Self;

    /// 描く先の DC のハンドル ([`Hdc`]) なら、その値。メタファイルの DC には描けないので、処理を呼ぶ前にこれで断る。
    fn drawing_dc(&self) -> Option<u32> {
        None
    }
}

/// ゲストが渡した入れ物の大きさ (バイトか要素の数)。数としての意味は処理の関数が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity(pub u32);

impl Capacity {
    /// ゲストの渡した数。
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// ANSI のコードページのバイトの文字列。
#[derive(Clone, Copy, Debug)]
pub struct Ansi;

/// UTF-16 の文字列。
#[derive(Clone, Copy, Debug)]
pub struct Wide;

/// 読む文字列の番地 (`LPCSTR`・`LPCWSTR`)。渡した時点では読まない。
#[derive(Clone, Copy, Debug)]
pub struct TextIn<E>(Va, PhantomData<E>);

/// 書く文字列の置き場の番地 (`LPSTR`・`LPWSTR`)。
#[derive(Clone, Copy, Debug)]
pub struct TextOut<E>(Va, PhantomData<E>);

/// 読んでから書く 32 ビットの値の置き場の番地。
#[derive(Clone, Copy, Debug)]
pub struct WordInOut(Va);

/// AvSetMmThreadCharacteristics が渡したハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskHandle(u32);

impl<E> TextIn<E> {
    /// 番地。
    ///
    /// # 契約
    /// - 後: 受け取った語の番地 @test(sake::guests lstr::the_default_host_matches_windows)
    #[must_use]
    pub const fn va(self) -> Va {
        self.0
    }
}

impl<E> TextOut<E> {
    /// 番地。
    ///
    /// # 契約
    /// - 後: 受け取った語の番地 @test(sake::guests lstr::the_default_host_matches_windows)
    #[must_use]
    pub const fn va(self) -> Va {
        self.0
    }
}

impl WordInOut {
    /// 番地。
    ///
    /// # 契約
    /// - 後: 受け取った語の番地 @test(sake::guests lstr::the_default_host_matches_windows)
    #[must_use]
    pub const fn va(self) -> Va {
        self.0
    }
}

impl TaskHandle {
    /// ハンドルの値。
    ///
    /// # 契約
    /// - 後: 受け取った語 @test(sake::guests avrtset::the_default_host_matches_windows)
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// 意味の違う語を、別の型にする。取り違えた引数はコンパイルが通らない。符号つきの値は `i32` で持ち、負の値を大きな正の数と読み違えない。
#[macro_export]
macro_rules! word_args {
    ($word:ident, $make:expr; $($(#[$doc:meta])+ $name:ident),+ $(,)?) => {$(
        $(#[$doc])+
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name(pub $word);

        impl $crate::args::FromArg for $name {
            fn from_arg(raw: u32) -> Self {
                $name($make(raw))
            }
        }
    )+};
}

/// デバイスコンテキストのハンドル (HDC)。これを受け取る関数はメタファイルの DC を扱わない ([`FromArg::drawing_dc`])。扱う関数は
/// [`RecordableDc`] を受け取る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hdc(pub u32);

impl FromArg for Hdc {
    fn from_arg(raw: u32) -> Self {
        Hdc(raw)
    }

    fn drawing_dc(&self) -> Option<u32> {
        Some(self.0)
    }
}

/// 領域のハンドル (HRGN)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Hrgn(pub u32);

impl FromArg for Hrgn {
    fn from_arg(raw: u32) -> Self {
        Hrgn(raw)
    }
}

/// ウィンドウのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, sake_save::Save)]
pub struct Hwnd(pub u32);

/// ゲストから見たハンドルの数値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Handle(pub u32);

/// 語をそのまま移す型の [`FromArg`]。
macro_rules! moved_words {
    ($($name:ty = $make:expr),+ $(,)?) => {$(
        impl FromArg for $name {
            fn from_arg(raw: u32) -> Self {
                $make(raw)
            }
        }
    )+};
}

moved_words! {
    f32 = f32::from_bits,
    sake_vector::real::Real = sake_vector::real::Real::from_bits,
    Va = Va::new,
    Capacity = Capacity,
    Hwnd = Hwnd,
    Handle = Handle,
}

impl<E> FromArg for TextIn<E> {
    fn from_arg(raw: u32) -> Self {
        TextIn(Va::new(raw), PhantomData)
    }
}

impl<E> FromArg for TextOut<E> {
    fn from_arg(raw: u32) -> Self {
        TextOut(Va::new(raw), PhantomData)
    }
}

impl FromArg for WordInOut {
    fn from_arg(raw: u32) -> Self {
        WordInOut(Va::new(raw))
    }
}

impl FromArg for TaskHandle {
    fn from_arg(raw: u32) -> Self {
        TaskHandle(raw)
    }
}
