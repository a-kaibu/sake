//! 実装している Win32 の関数の表と、表の行の型。
//!
//! 一つの関数は、DLL のモジュール (`kernel32/`・`user32/`…) の表 `APIS` の一行と、引数を固定長の配列で
//! 受け取る処理の関数からなる。表は [`TABLES`] に並べる。
//! 引数の数は処理の関数の型 (crate::win::ctx の Handle) から決まるので、表の数と処理が食い違うことはない。各関数の契約
//! (扱う使い方、返す値とエラー、扱わない使い方) は `docs/apis.toml` の台帳が持ち、sake-lint が
//! 表と台帳の一致を確かめる。


use crate::win::cases::CoreCase;
use kome::{ProcessId, ThreadId};

use super::abi::{self, Guest};
use super::{Env, Reply, Windows};
use crate::end::{End, Unsupported};
use crate::win::cases::Case;
use crate::guest::Va;

/// 引数の数の上限 (CreateFontA の 14)。[`api!`] は表の行ごとに、引数の数がこれを超えないことをコンパイルで確かめる。
pub const MAX_ARGS: usize = 14;
// 表の行の引数の数 (crate::win::ctx の arg_byte) は数の下位のバイトを数とする。
const _: () = assert!(MAX_ARGS <= 0xFF, "MAX_ARGS が u8 に収まらない");

/// 一つの呼び出し。
#[derive(Debug)]
pub struct Call<'a> {
    /// 呼び出したスレッド。
    pub thread: ThreadId,
    /// 呼び出された入口のアドレス (例外の発生位置に使う)。
    pub eip: u32,
    /// スタックから読んだ引数。
    pub args: &'a [u32],
}

/// 処理の関数。生の関数の型 (`for<'a> fn(..)`) を欄に持つと、表の一行の名前を読むだけで Flux が
/// 止まるので、名前のある型に包む。
#[derive(Clone, Copy, Debug)]
pub struct Handler(pub fn(&mut Windows, &mut Env<'_>, &Call<'_>) -> Result<Reply, End>);

/// 互換層が関数を実装する DLL。名前の比べ方 (大文字と小文字・拡張子) を一か所に置き、表の行は列挙子で書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dll {
    /// レジストリ。
    Advapi32,
    /// DirectDraw と Direct3D 7。
    Ddraw,
    /// DirectSound。
    Dsound,
    /// GDI。
    Gdi32,
    /// プロセス・スレッド・メモリ・ファイル。
    Kernel32,
    /// ネットワークの資源。
    Mpr,
    /// COM の初期化とストリーム。
    Ole32,
    /// OLE の画像。
    Oleaut32,
    /// sake の C のランタイム (sake-crt) が呼ぶ sake 自身の口。
    Sake,
    /// 特別なフォルダ。
    Shell32,
    /// ウィンドウ・メッセージ・入力・資源。
    User32,
    /// ファイルの版の情報。
    Version,
    /// 音・時計・ジョイスティック・MCI。
    Winmm,
}

impl Dll {
    /// 全ての DLL。
    pub const ALL: [Dll; 13] = [Dll::Advapi32, Dll::Ddraw, Dll::Dsound, Dll::Gdi32, Dll::Kernel32, Dll::Mpr, Dll::Ole32, Dll::Oleaut32, Dll::Sake, Dll::Shell32, Dll::User32, Dll::Version, Dll::Winmm];

    /// モジュールの名前 (小文字、拡張子なし)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 小文字で拡張子の無い名前 @test(every_dll_is_named_back)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Dll::Advapi32 => "advapi32",
            Dll::Ddraw => "ddraw",
            Dll::Dsound => "dsound",
            Dll::Gdi32 => "gdi32",
            Dll::Kernel32 => "kernel32",
            Dll::Mpr => "mpr",
            Dll::Ole32 => "ole32",
            Dll::Oleaut32 => "oleaut32",
            Dll::Sake => "sake",
            Dll::Shell32 => "shell32",
            Dll::User32 => "user32",
            Dll::Version => "version",
            Dll::Winmm => "winmm",
        }
    }

    /// import の名前 (大文字と小文字を区別しない、`.dll` は有っても無くても良い) の DLL。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 互換層が実装しない DLL なら `None`
    /// - 後: 名前の一致する DLL @test(every_dll_is_named_back)
    #[must_use]
    pub fn named(module: &str) -> Option<Dll> {
        let bare = match module.len().checked_sub(4).and_then(|at| module.split_at_checked(at)) {
            Some((stem, extension)) if extension.eq_ignore_ascii_case(".dll") => stem,
            _ => module,
        };
        Dll::ALL.into_iter().find(|dll| dll.name().eq_ignore_ascii_case(bare))
    }
}

/// 表の一行。
#[derive(Clone, Copy, Debug)]
pub struct Api {
    /// モジュール。
    pub module: Dll,
    /// 関数の名前。
    pub name: &'static str,
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの数)。
    pub args: u8,
    /// 処理。
    pub call: Handler,
    /// プロセスで一度だけの user32 の準備 (GetSystemMetrics の最初の呼び出しなど) との関わり。
    pub first_use: FirstUse,
}

/// user32 の関数を前に呼んだことが、プロセスで一度だけの準備 ([`crate::win::user32::frame::MetricsOnce`]) の
/// 観測をどう変えるか。表の行が持ち、関数の名前を比べない。user32 でない行は [`FirstUse::Outside`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstUse {
    /// user32 の関数ではない (準備に関わらない)。
    Outside,
    /// GetSystemMetrics: 準備そのもの (呼んだ後の状態は自分で決める)。
    Metrics,
    /// SystemParametersInfoA: GetSystemMetrics と準備を共にする (guest/spifirst.c)。
    SharesMetrics,
    /// LoadStringW: GetSystemMetrics だけで使える観測 (guest/metricwide)。
    WideString,
    /// 他の user32 の関数。前に呼んでも最初の GetSystemMetrics (`called`) と最初の SM_CXSIZE (`sized`) が
    /// 最後のエラーを 0 にすることを測ったかどうか。
    Prefix {
        /// 最初の GetSystemMetrics の前置きとして測った (guest/metricfirst.c など)。
        called: Measured,
        /// 最初の SM_CXSIZE・SPI_GETNONCLIENTMETRICS の前置きとして測った (guest/spi.c・spikrkr.c)。
        sized: Measured,
    },
}

/// 前置きとして Windows 実機で測ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measured {
    /// 測った。
    Yes,
    /// 測っていない (先に呼ぶと準備の状態が分からなくなる)。
    No,
}

impl FirstUse {
    /// 測っていない user32 の関数 (表の行の既定)。
    pub const UNMEASURED: FirstUse = FirstUse::Prefix { called: Measured::No, sized: Measured::No };
    /// 最初の GetSystemMetrics の前置きとしてだけ測った。
    pub const CALLED: FirstUse = FirstUse::Prefix { called: Measured::Yes, sized: Measured::No };
    /// 最初の SM_CXSIZE の前置きとしてだけ測った。
    pub const SIZED: FirstUse = FirstUse::Prefix { called: Measured::No, sized: Measured::Yes };
    /// 両方の前置きとして測った。
    pub const BOTH: FirstUse = FirstUse::Prefix { called: Measured::Yes, sized: Measured::Yes };
}

/// 呼び出したスレッドと位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct At {
    /// 呼び出したスレッド。
    pub(crate) thread: ThreadId,
    /// 呼び出された入口のアドレス。
    pub(crate) eip: u32,
}

/// 表の一行を作る。引数の数は処理の関数の引数の配列の長さから決める (表に数を書かない)。user32 の行は
/// 一度だけの準備との関わり ([`FirstUse`]) を四つ目に書ける (書かなければ測っていない関数)。他の DLL の行は関わらない。
macro_rules! api {
    (User32, $name:literal, $handler:ident) => {
        $crate::win::api::api!(@row User32, $name, $handler, $crate::win::api::FirstUse::UNMEASURED)
    };
    (User32, $name:literal, $handler:ident, $first:expr) => {
        $crate::win::api::api!(@row User32, $name, $handler, $first)
    };
    ($dll:ident, $name:literal, $handler:ident) => {
        $crate::win::api::api!(@row $dll, $name, $handler, $crate::win::api::FirstUse::Outside)
    };
    (@row $dll:ident, $name:literal, $handler:ident, $first:expr) => {
        Api {
            module: $crate::win::api::Dll::$dll,
            name: $name,
            args: $crate::win::ctx::args_of(&$handler),
            call: $crate::win::api::Handler(|win, env, call| $crate::win::ctx::dispatch($handler, win, env, call)),
            first_use: $first,
        }
    };
}
pub(crate) use api;

/// 関数の表 (kernel32・user32・gdi32・winmm・ddraw)。境界の入口は (表の番号、表の中の位置) で関数を指す。
pub static TABLES: [&[Api]; 91] = [&super::kernel32::file::APIS, &super::kernel32::memory::APIS, &super::kernel32::event::APIS, &super::kernel32::wait::APIS, &super::kernel32::thread::APIS, &super::kernel32::lasterror::APIS, &super::kernel32::sync::APIS, &super::dsound::api::APIS, &super::user32::api::APIS, &super::gdi32::api::APIS, &super::winmm::api::APIS, &super::ddraw::api::APIS, &super::kernel32::slots::APIS, &super::kernel32::process::APIS, &super::kernel32::environ::APIS, &super::crt::APIS, &super::kernel32::seek::APIS, &super::kernel32::threading::APIS, &super::kernel32::codepage::APIS, &super::kernel32::console::APIS, &super::kernel32::library::APIS, &super::kernel32::exception::APIS, &super::kernel32::mutex::APIS, &super::kernel32::clock::APIS, &super::kernel32::dynamic::APIS, &super::winmm::timer::APIS, &super::user32::resource::APIS, &super::user32::input::keyboard::APIS, &super::kernel32::nls::APIS, &super::kernel32::version::APIS, &super::user32::frame::APIS, &super::user32::place::APIS, &super::gdi32::device::APIS, &super::gdi32::palette::APIS, &super::gdi32::pen::APIS, &super::gdi32::object::APIS, &super::user32::display::APIS, &super::user32::cursor::APIS, &super::user32::icons::APIS, &super::winmm::joystick::APIS, &super::kernel32::heap::APIS, &super::kernel32::global::APIS, &super::advapi32::registry::APIS, &super::kernel32::semaphore::APIS, &super::kernel32::priority::APIS, &super::user32::input::track::APIS, &super::user32::input::capture::APIS, &super::kernel32::folders::APIS, &super::winmm::errortext::APIS, &super::kernel32::seh::APIS, &super::kernel32::close::APIS, &super::kernel32::lstr::APIS, &super::kernel32::muldiv::APIS, &super::kernel32::atoms::APIS, &super::user32::spi::APIS, &super::user32::atoms::APIS, &super::user32::monitors::APIS, &super::kernel32::ctype::APIS, &super::gdi32::text::font::APIS, &super::user32::accel::APIS, &super::user32::menu::APIS, &super::ole32::coinit::APIS, &super::user32::bytemap::APIS, &super::user32::menu::system::APIS, &super::kernel32::affinity::APIS, &super::kernel32::interlocked::APIS, &super::kernel32::memstatus::APIS, &super::kernel32::compare::APIS, &super::winmm::mixer::APIS, &super::winmm::mci::APIS, &super::version::fileversion::APIS, &super::shell32::special::APIS, &super::mpr::network::APIS, &super::user32::enumerate::APIS, &super::kernel32::find::APIS, &super::kernel32::open::APIS, &super::kernel32::dostime::APIS, &super::user32::wintext::APIS, &super::kernel32::findres::APIS, &super::gdi32::attrs::APIS, &super::user32::syscolor::APIS, &super::user32::menu::state::APIS, &super::user32::menu::set::APIS, &super::oleaut32::picture::APIS, &super::ole32::stream::APIS, &super::user32::menu::insert::APIS, &super::gdi32::text::fontlist::APIS, &super::user32::rects::APIS, &super::gdi32::regions::APIS, &super::gdi32::text::APIS, &super::gdi32::text::draw::APIS];

/// 表の中の関数を探す。
///
/// # 契約
/// - 前: なし
/// - 拒む: どの表にも無ければ `None`
/// - 後: 表の順で最初に見つかる、その名前の関数の表の番号と位置 @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn find(module: Dll, name: &str) -> Option<(usize, usize)> {
    TABLES.iter().enumerate().find_map(|(table, apis)| {
        apis.iter().position(|spec| spec.module == module && spec.name == name).map(|index| (table, index))
    })
}

/// 序数で import される関数 (モジュール、序数、名前)。序数は Windows の DLL の export の序数と同じ
/// (NScripter は oleaut32 を序数だけで import する)。
pub static ORDINALS: [(Dll, u16, &str); 1] = [(Dll::Oleaut32, 418, "OleLoadPicture")];

/// import の記号 (名前か序数) の関数。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 名前なら [`find`]、序数なら [`ORDINALS`] の名前の [`find`]。無ければ `None` @test(every_ordinal_names_an_api) @test(sake::guests olepicture::the_default_host_matches_windows)
#[must_use]
pub fn find_symbol(module: Dll, symbol: &crate::pe::Symbol) -> Option<(usize, usize)> {
    match symbol {
        crate::pe::Symbol::Name(name) => find(module, name),
        crate::pe::Symbol::Ordinal(ordinal) => {
            let (_, _, name) = ORDINALS.iter().find(|(owner, number, _)| *owner == module && number == ordinal)?;
            find(module, name)
        }
    }
}

/// `module` の関数 (全ての表から、表の順に)。
///
/// # 契約
/// - 前: なし
/// - 後: `module` の関数を、全ての表から表の順に @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn module(module: Dll) -> Vec<&'static Api> {
    // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、集めてから `retain` で残す。
    let mut found: Vec<&'static Api> = TABLES.into_iter().flatten().collect();
    found.retain(|spec| spec.module == module);
    found
}

/// 表の番号と位置の関数。
///
/// # 契約
/// - 前: なし
/// - 拒む: 表か位置が範囲の外なら `None`
/// - 後: その表のその位置の関数 @test(every_api_is_found_where_the_tables_put_it)
#[must_use]
pub fn get(table: usize, index: usize) -> Option<&'static Api> {
    TABLES.get(table).and_then(|apis| apis.get(index))
}

/// # 契約
/// - 前: なし
/// - 後: その API の、扱わない使い方 `case` での終わり
pub(crate) fn unsupported(api: &'static str, case: impl Into<Case>) -> End {
    End::Unsupported(Unsupported::Api { api, case: case.into() })
}

/// バイト列の `index` 番目の little-endian の i32。範囲が無ければ 0。
///
/// # 契約
/// - 前: なし
/// - 後: `index * 4` からの 4 バイトの i32。4 バイト無ければ 0 @test(sake::guests gdirect::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::guests gdirect::the_default_host_matches_windows)
pub(crate) fn le_i32_at(bytes: &[u8], index: usize) -> i32 {
    let at = index.saturating_mul(4);
    bytes.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, i32::from_le_bytes)
}

/// ゲストの RECT `addr` から 4 つの語 [左, 上, 右, 下] を読む。読めなければ、呼び出し元のスレッドの
/// アクセス違反の例外 (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests gdirect::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(crate) fn read_rect_16(process: ProcessId, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<[i32; 4], Reply>, End> {
    let bytes = match abi::read_value::<[u8; 16]>(process, env, Va::new(addr)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok([le_i32_at(&bytes, 0), le_i32_at(&bytes, 1), le_i32_at(&bytes, 2), le_i32_at(&bytes, 3)]))
}

pub(crate) const TRUE: u32 = 1;
pub(crate) const FALSE: u32 = 0;
/// 現在のプロセスと現在のスレッドを表す疑似ハンドル。
pub(super) const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
pub(super) const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

/// 疑似ハンドルを通常のハンドルの代わりに渡された。
///
/// # 契約
/// - 前: なし
/// - 拒む: 現在のプロセスかスレッドの疑似ハンドルなら `End`
/// - 後: 疑似ハンドルでない
/// - 失敗: 何も変えない
pub(super) fn pseudo(api: &'static str, value: u32) -> Result<(), End> {
    if value == CURRENT_PROCESS || value == CURRENT_THREAD {
        return Err(unsupported(api, CoreCase::PseudoHandle));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_within_a_module() {
        let all: Vec<&Api> = TABLES.iter().flat_map(|apis| apis.iter()).collect();
        for (index, api) in all.iter().enumerate() {
            let later = all.iter().skip(index.saturating_add(1));
            assert!(later.clone().all(|other| other.module != api.module || other.name != api.name), "{}", api.name);
            assert!(usize::from(api.args) <= MAX_ARGS, "{}", api.name);
        }
    }

    #[test]
    fn every_api_is_found_where_the_tables_put_it() {
        let all: Vec<(usize, usize, &Api)> = TABLES.iter().enumerate().flat_map(|(table, apis)| apis.iter().enumerate().map(move |(index, api)| (table, index, api))).collect();
        for &(table, index, api) in &all {
            assert!(get(table, index).is_some_and(|got| core::ptr::eq(got, api)), "{}", api.name);
            let first = all.iter().find(|(_, _, other)| other.module == api.module && other.name == api.name).map(|(table, index, _)| (*table, *index));
            assert_eq!(find(api.module, api.name), first, "{}", api.name);
            let listed: Vec<*const Api> = module(api.module).into_iter().map(core::ptr::from_ref).collect();
            let expected: Vec<*const Api> = all.iter().filter(|(_, _, other)| other.module == api.module).map(|(_, _, other)| core::ptr::from_ref(*other)).collect();
            assert_eq!(listed, expected, "{:?}", api.module);
        }
        assert!(get(TABLES.len(), 0).is_none());
        assert!(find(Dll::Kernel32, "NoSuchFunction").is_none());
    }

    #[test]
    fn every_ordinal_names_an_api() {
        for (module, ordinal, name) in ORDINALS {
            assert_eq!(find_symbol(module, &crate::pe::Symbol::Ordinal(ordinal)), find(module, name), "{module:?} #{ordinal}");
            assert!(find(module, name).is_some(), "{module:?}!{name}");
        }
        assert!(find_symbol(Dll::Oleaut32, &crate::pe::Symbol::Ordinal(1)).is_none());
    }

    #[test]
    fn every_dll_is_named_back() {
        for dll in Dll::ALL {
            let name = dll.name();
            assert_eq!(name, name.to_ascii_lowercase());
            for spelled in [name.to_owned(), name.to_ascii_uppercase(), format!("{name}.dll"), format!("{}.DLL", name.to_ascii_uppercase())] {
                assert_eq!(Dll::named(&spelled), Some(dll), "{spelled}");
            }
            assert!(TABLES.iter().flat_map(|apis| apis.iter()).any(|api| api.module == dll), "{name} の関数が表に無い");
        }
        for other in ["", ".dll", "msvcrt", "kernel32.ocx", "kernel32.dl", "kernel32.dll.dll"] {
            assert_eq!(Dll::named(other), None, "{other}");
        }
    }

}
