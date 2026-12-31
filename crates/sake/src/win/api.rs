//! 実装している Win32 の関数の表と、表の行の型。
//!
//! 一つの関数は、DLL のモジュール (`kernel32/`・`user32/`…) の表 `APIS` の一行と、引数を固定長の配列で
//! 受け取る処理の関数からなる。表は DLL ごとに `win/<DLL>/mod.rs` の `TABLES` に並べ、[`crate::win::leaf::Shelf`] で引く。
//! 引数の数は処理の関数の型 (crate::win::ctx の Handle) から決まるので、表の数と処理が食い違うことはない。扱わない使い方は、処理の
//! 関数が DLL ごとの `cases.rs` の列挙で返し、返す値とエラーは Windows の記録 (guest/*.golden) と比べる試験が確かめる。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::win::companions::Deeds;
use crate::win::cases::CoreCase;
use kome::{ProcessId, ThreadId};

use super::abi::{self, Guest};
pub use super::args::MAX_ARGS;
pub use super::dlls::Dll;
pub use sake_win64::call::Form;
use super::{Env, Reply, Windows};
use crate::end::{End, Unsupported};
use super::portable::Class;
use super::step::Resumer;
use crate::win::cases::Case;
use crate::win::leaf::Loans;
use crate::guest::Va;

/// 一つの呼び出し。
#[derive(Debug)]
pub struct Call<'a> {
    /// 呼び出したスレッド。
    pub thread: ThreadId,
    /// 呼び出された入口のアドレス (例外の発生位置に使う)。
    pub eip: u32,
    /// スタックから読んだ引数。
    pub args: &'a [u32],
    /// 呼んだ関数の行 (断るときに名前を言い、続きに行を覚える)。
    pub api: &'static Api,
    /// `args` の語の並べ方。
    pub form: Form,
}

impl Call<'_> {
    /// x64 のプログラムの呼び出しか (引数が二語ごとのスロット)。
    #[must_use]
    pub const fn is_slots(&self) -> bool {
        matches!(self.form, Form::Slots)
    }
}

/// 処理の関数。生の関数の型 (`for<'a> fn(..)`) を欄に持つと、表の一行の名前を読むだけで Flux が
/// 止まるので、名前のある型に包む。
#[derive(Clone, Copy, Debug)]
pub struct Handler(pub fn(&mut Loans<'_>, &mut Windows, &mut Env<'_>, &Call<'_>) -> Result<Reply, End>);

impl Dll {
    /// import の名前 (大文字と小文字を区別しない、`.dll` は有っても無くても良い) の DLL。
    ///
    /// # 契約
    /// - 拒む: 互換層が実装しない DLL なら `None`
    /// - 後: 名前の一致する DLL @test(every_dll_is_named_back)
    #[must_use]
    pub fn named(module: &str) -> Option<Dll> {
        let bare = match module.len().checked_sub(4).and_then(|at| module.split_at_checked(at)) {
            Some((stem, extension)) if extension.eq_ignore_ascii_case(".dll") => stem,
            _ => module,
        };
        Dll::ALL.iter().copied().find(|dll| dll.name().eq_ignore_ascii_case(bare))
    }

    /// Windows に無く、sake のゲストの DLL だけが呼ぶ DLL か。
    #[must_use]
    pub const fn is_hosted(self) -> bool {
        matches!(self, Dll::Sake | Dll::Sakecomctl32 | Dll::Sakequartz | Dll::Sakeshell32 | Dll::Sakeuser32 | Dll::Sakenet)
    }
}

/// 表の一行。同じ DLL の中で名前は一意 (試験 names_are_unique_within_a_module) なので、DLL と名前で同じ行とみなす。
#[derive(Clone, Copy, Debug)]
pub struct Api {
    /// モジュール。
    pub module: Dll,
    /// 関数の名前。
    pub name: &'static str,
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの数)。
    pub args: u8,
    /// x64 の呼び出しのスロットの数。64 ビットの整数の引数があると `args` より少ない。
    pub wide_args: u8,
    /// 処理。
    pub call: Handler,
    /// 呼ぶと Windows が DLL を読み込む動作。
    pub deeds: Deeds,
    /// どの幅のプログラムの関数か。
    pub widths: Widths,
    /// x64 の呼び出しの引数を一つずつどう読むか ([`crate::win::portable::Class`])。幅を広げる表を通して呼ぶ行は空。
    pub classes: &'static [Class],
    /// 途中で止まる関数の続きの進め方。
    pub resume: Resumer,
}

/// 表の行の関数を、どの幅のプログラムが呼ぶか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widths {
    /// 32 ビットのプログラムだけが呼ぶ関数。
    Narrow,
    /// 同じ処理を、32 ビットからも x64 からも呼ぶ ([`crate::win::portable`])。
    Both,
    /// [`Widths::Both`] のうち番地の幅の値を返す関数。x64 の答えは処理の関数が返した 64 ビット。
    BothAddressAnswer,
    /// x64 の DLL だけが export する関数。32 ビットのプログラムの import と GetProcAddress には無い。
    Wide,
}

impl PartialEq for Api {
    fn eq(&self, other: &Self) -> bool {
        self.module == other.module && self.name == other.name
    }
}
impl Eq for Api {}

/// 呼び出したスレッドと位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct At {
    /// 呼び出したスレッド。
    pub thread: ThreadId,
    /// 呼び出された入口のアドレス。
    pub eip: u32,
}

/// 表の一行を作る。
///
/// 引数の数は処理の関数の引数の配列の長さから決める (表に数を書かない)。呼ぶと Windows が DLL を読み込む関数の行は、終わりに `loads <動作>`
/// を書く ([`crate::win::companions::Deed`]。docs/measured/psapi.md)。32bit からしか呼べない DLL の切り出した処理は `narrow pure(..)` と `narrow step(..)`。葉の DLL にも頼む処理は
/// `step(ビュー, via 運び手)` ([`crate::win::step::Port`])。user32 の行は、user32 の crate の `row` で作る。
#[macro_export]
macro_rules! api {
    ($dll:ident, $name:literal, pure($view:expr) $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::step::args_of($handler),
            wide_args: $crate::win::step::wide_args_of($handler),
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::plain(|ctx, args| $handler($view(ctx), args), loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: $crate::win::step::classes_of($handler),
            resume: $crate::win::step::Resumer::NONE,
        }
    };
    ($dll:ident, $name:literal, step($view:expr) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::ARGS,
            wide_args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::WIDE_ARGS,
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin::<_, $operation>($view, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::CLASSES,
            resume: $crate::win::step::Resumer::new(|loans, process, at, resume, arrived| $crate::win::step::proceed::<_, $operation>($view, loans, process, at, resume, arrived), $crate::win::step::Kept::read::<<$operation as $crate::win::step::Operation>::Next>),
        }
    };
    ($dll:ident, $name:literal, step($view:expr, via $port:ty) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::ARGS,
            wide_args: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::WIDE_ARGS,
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin_ported::<_, $operation, $port>($view, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: <<$operation as $crate::win::step::Operation>::Args as $crate::win::portable::PortableArgs>::CLASSES,
            resume: $crate::win::step::Resumer::new(|loans, process, at, resume, arrived| $crate::win::step::proceed_ported::<_, $operation, $port>($view, loans, process, at, resume, arrived), $crate::win::step::Kept::read::<<$operation as $crate::win::step::Operation>::Next>),
        }
    };
    ($dll:ident, $name:literal, narrow step($view:expr, via $port:ty) $operation:ty $(, loads $deed:ident)?) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::Narrow, classes: &[], ..$crate::win::api::api!($dll, $name, step($view, via $port) $operation $(, loads $deed)?) }
    };
    ($dll:ident, $name:literal, cdecl step($view:expr) $operation:ty) => {
        $crate::win::api::Api {
            args: 0,
            wide_args: 0,
            widths: $crate::win::api::Widths::Narrow,
            classes: &[],
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin_stacked::<_, $operation>($view, loans, (win, env), call)),
            ..$crate::win::api::api!($dll, $name, step($view) $operation)
        }
    };
    ($dll:ident, $name:literal, cdecl portable step($view:expr) $operation:ty) => {
        $crate::win::api::Api {
            args: 0,
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::step::begin_stacked::<_, $operation>($view, loans, (win, env), call)),
            ..$crate::win::api::api!($dll, $name, step($view) $operation)
        }
    };
    ($dll:ident, $name:literal, portable $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::portable::args_of(&$handler),
            wide_args: $crate::win::portable::wide_args_of(&$handler),
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::portable::dispatch($handler, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Both,
            classes: $crate::win::portable::classes_of(&$handler),
            resume: $crate::win::step::Resumer::NONE,
        }
    };
    ($dll:ident, $name:literal, address_answer pure($view:expr) $handler:expr) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::BothAddressAnswer, ..$crate::win::api::api!($dll, $name, pure($view) $handler) }
    };
    ($dll:ident, $name:literal, address_answer $handler:expr $(, loads $deed:ident)?) => { $crate::win::api::Api { widths: $crate::win::api::Widths::BothAddressAnswer, ..$crate::win::api::api!($dll, $name, portable $handler $(, loads $deed)?) } };
    ($dll:ident, $name:literal, wide pure($view:expr) $handler:expr) => { $crate::win::api::Api { widths: $crate::win::api::Widths::Wide, ..$crate::win::api::api!($dll, $name, pure($view) $handler) } };
    ($dll:ident, $name:literal, wide $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::Wide, ..$crate::win::api::api!($dll, $name, portable $handler $(, loads $deed)?) }
    };
    ($dll:ident, $name:literal, narrow $form:ident($view:expr) $($handler:tt)+) => {
        $crate::win::api::Api { widths: $crate::win::api::Widths::Narrow, classes: &[], ..$crate::win::api::api!($dll, $name, $form($view) $($handler)+) }
    };
    ($dll:ident, $name:literal, $handler:expr $(, loads $deed:ident)?) => {
        $crate::win::api::Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::ctx::args_of(&$handler),
            wide_args: $crate::win::ctx::args_of(&$handler),
            call: $crate::win::api::Handler(|loans, win, env, call| $crate::win::ctx::dispatch($handler, loans, (win, env), call)),
            deeds: $crate::win::companions::deeds!($($deed)?),
            widths: $crate::win::api::Widths::Narrow,
            classes: &[],
            resume: $crate::win::step::Resumer::NONE,
        }
    };
}
pub use api;

mod ordinals;
pub use ordinals::{ORDINALS, nameless_or_number};

/// その API の、扱わない使い方 `case` での終わり。
pub fn unsupported(api: &'static str, case: impl Into<Case>) -> End {
    End::Unsupported(Unsupported::Api { api, case: case.into() })
}

/// バイト列の `index` 番目の little-endian の i32。範囲が無ければ 0。
///
/// # 契約
/// - 後: `index * 4` からの 4 バイトの i32。4 バイト無ければ 0 @test(sake::guests gdirect::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests gdirect::the_default_host_matches_windows)
pub fn le_i32_at(bytes: &[u8], index: usize) -> i32 {
    bytes.as_chunks::<4>().0.get(index).copied().map(i32::from_le_bytes).absent(Absent::PastEnd, 0)
}

/// ゲストの RECT `addr` から 4 つの語 [左, 上, 右, 下] を読む。読めなければ、呼び出し元のスレッドの
/// アクセス違反の例外 (`Err` の返事)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests gdirect::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(ProcessId, &mut Env, At, u32) -> Result<Result<[i32; 4], Reply>, End>)]
pub fn read_rect_16(process: ProcessId, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<[i32; 4], Reply>, End> {
    let bytes = match abi::read_value::<[u8; 16]>(process, env, Va::new(addr)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok([le_i32_at(&bytes, 0), le_i32_at(&bytes, 1), le_i32_at(&bytes, 2), le_i32_at(&bytes, 3)]))
}

pub use sake_kernel32_core::word::{FALSE, TRUE};

/// 現在のプロセスを表す疑似ハンドル。
pub const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
/// 現在のスレッドを表す疑似ハンドル。
pub const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

/// 疑似ハンドルを通常のハンドルの代わりに渡された。
pub fn pseudo(api: &'static str, value: u32) -> Result<(), End> {
    if value == CURRENT_PROCESS || value == CURRENT_THREAD {
        return Err(unsupported(api, CoreCase::PseudoHandle));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_dll_is_named_back() {
        for &dll in Dll::ALL {
            let name = dll.name();
            assert_eq!(name, name.to_ascii_lowercase());
            for spelled in [name.to_owned(), name.to_ascii_uppercase(), format!("{name}.dll"), format!("{}.DLL", name.to_ascii_uppercase())] {
                assert_eq!(Dll::named(&spelled), Some(dll), "{spelled}");
            }
        }
        for other in ["", ".dll", "msvcrt", "kernel32.ocx", "kernel32.dl", "kernel32.dll.dll"] {
            assert_eq!(Dll::named(other), None, "{other}");
        }
    }

}
