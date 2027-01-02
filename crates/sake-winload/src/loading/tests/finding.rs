//! 読み込んだ後に引く関数の試験: どの関数から見ても、同じ名前のモジュールは同じ基底と数になる。

use proptest::prelude::*;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::present::STAYS;
use sake_num::{Absent, OrAbsent as _};
use sake_pe::Symbol;
use sake_winapi::args::{ExitNumber, Flags, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::super::calls::{FreeLibrary, FreeLibraryAndExitThread, LoadLibraryA};
use super::super::refused;
use super::exports::{GATES, INSIDE, at};
use super::library::{Content, Home, Library};
use super::name;
use super::world::{EXE, OUT, World, base};
use crate::finding::ex::GetModuleHandleExW;
use crate::finding::procs::GetProcAddress;
use crate::finding::{disable_thread_library_calls, get_module_handle_a, get_module_handle_w, module_named, set_default_dll_directories};

/// ERROR_PROC_NOT_FOUND。
const NO_NAME: WinError = WinError::code::<127>();
/// ERROR_INVALID_ORDINAL。
const NO_ORDINAL: WinError = WinError::code::<182>();

/// DLL 0 を読み込んだプロセス。
fn world() -> Result<World, Halt> {
    let library = |home| Library { home, content: Content::Image, needs: Vec::new(), entry: true, agrees: true };
    let mut world = World::new(vec![library(Home::Beside), library(Home::Root)]);
    assert_eq!(world.load::<LoadLibraryA>(&name(0), |name| (name,))?, Answer::new(base(0)));
    Ok(world)
}

/// 引く名前と、読み込んだプロセスでのその基底。
fn any_sought() -> impl Strategy<Value = (&'static str, Option<u32>)> {
    let first = Some(base(0));
    prop_oneof![
        Just(("dll0", first)),
        Just(("DLL0.DLL", first)),
        Just(("C:\\dll0.dll", first)),
        Just(("game.exe", Some(EXE.0))),
        Just(("C:\\GAME.exe", Some(EXE.0))),
        Just(("dll0.", None)),
        Just(("dll1.dll", None)),
        Just(("C:\\dll1", None)),
    ]
}

fn found(base: Option<u32>) -> Answer {
    base.map_or(Answer::fail(WinError::MOD_NOT_FOUND, 0), Answer::new)
}

proptest! {
    /// A・W・ExW は同じ名前に同じ基底を答え、ExW だけが旗のとおりに数える。
    #[test]
    fn every_way_to_ask_finds_the_same_module((text, expected) in any_sought(), flags in 0u32..3) {
        let mut world = world()?;
        prop_assert_eq!(world.ask(text, |world, name| get_module_handle_a(world, (name,)))?, found(expected));
        prop_assert_eq!(world.ask_wide(text, |world, name| get_module_handle_w(world, (name,)))?, found(expected));
        let usage = |world: &World| world.modules.named(&name(0)).map(crate::modules::Module::usage);
        prop_assert_eq!(module_named(&mut world, text)?, expected.map(Hinstance));
        let before = usage(&world);
        let answer = world.load_wide::<GetModuleHandleExW>(text, |name| (Flags(flags), name, HandleOut::narrow(Va::new(OUT))))?;
        prop_assert_eq!(answer, expected.map_or(Answer::fail(WinError::MOD_NOT_FOUND, 0), |_| Answer::new(1)));
        prop_assert_eq!(world.written(), expected.absent(Absent::Empty, 0).to_le_bytes());
        let counted = match (expected == Some(base(0)), flags) {
            (true, 0) => Some(2),
            (true, 1) => Some(STAYS),
            _ => before,
        };
        prop_assert_eq!(usage(&world), counted);
        // 留めた DLL は、放しても外れない。
        let pinned = expected == Some(base(0)) && flags == 1;
        for _ in 0..3 {
            world.run::<FreeLibrary>((Hinstance(base(0)),))?;
        }
        prop_assert_eq!(usage(&world).is_some(), pinned);
        prop_assert_eq!(world.depth, 0);
    }

    /// 番地で引くと、その像の基底になる。
    #[test]
    fn an_address_belongs_to_its_image(offset in 0u32..0x1_0000, inside in any::<bool>()) {
        let mut world = world()?;
        let at = if inside { base(0) } else { 0x2000_0000 }.saturating_add(offset);
        let answer = world.run::<GetModuleHandleExW>((Flags(6), Va::new(at), HandleOut::narrow(Va::new(OUT))))?;
        prop_assert_eq!(answer, if inside { Answer::new(1) } else { Answer::fail(WinError::MOD_NOT_FOUND, 0) });
        prop_assert_eq!(world.written(), if inside { base(0) } else { 0 }.to_le_bytes());
    }

    /// 像の export の表を引く。NULL は実行ファイル。
    #[test]
    fn an_image_answers_its_own_exports(number in 0u16..7, named in any::<bool>(), which in 0usize..3) {
        let mut world = world()?;
        let (handle, from) = [(0, EXE.0), (EXE.0, EXE.0), (base(0), base(0))][which];
        let text = format!("F{number}");
        let answer = if named {
            world.load::<GetProcAddress>(&text, |name| (Hinstance(handle), name))?
        } else {
            world.run::<GetProcAddress>((Hinstance(handle), Va::new(u32::from(number))))?
        };
        let error = if named { NO_NAME } else { NO_ORDINAL };
        prop_assert_eq!(answer, at(from, &Symbol::Ordinal(number)).map_or(Answer::fail(error, 0), Answer::new));
    }

    /// スレッドの知らせを止められるのは読み込んだモジュールだけ。TLS の関数を持つ実行ファイルは測っていない。
    #[test]
    fn only_a_loaded_module_can_be_silenced(which in 0usize..5, notices in any::<bool>()) {
        let mut world = world()?;
        world.notices = notices;
        let version = world.load::<LoadLibraryA>("version", |name| (name,))?.value;
        let (handle, there) = [(EXE.0, true), (base(0), true), (version, true), (0, false), (base(1), false)][which];
        let expected = match (handle == EXE.0 && notices, there) {
            (true, _) => Err(refused(Kernel32Case::ExeWithTlsCallbacks)),
            (false, true) => Ok(Answer::new(1)),
            (false, false) => Ok(Answer::fail(WinError::MOD_NOT_FOUND, 0)),
        };
        prop_assert_eq!(disable_thread_library_calls(&mut world, (Hinstance(handle),)), expected);
    }

    /// 探す所の旗の組だけを受け付け、実行ファイルと同じ所は APPLICATION_DIR か DEFAULT_DIRS が足す。
    #[test]
    fn the_default_directories_accept_only_search_flags(flags in prop_oneof![0..=0x3FFF_u32, any::<u32>(), (0..32u32).prop_map(|bit| (bit & 31) << 9)]) {
        let mut world = world()?;
        let accepted = flags != 0 && flags & !0x3E00 == 0;
        let answer = set_default_dll_directories(&mut world, (Flags(flags),))?;
        prop_assert_eq!(answer, if accepted { Answer::new(1) } else { Answer::fail(WinError::INVALID_PARAMETER, 0) });
        prop_assert_eq!(world.unsearched, accepted && flags & 0x1200 == 0);
    }
}

/// 表の DLL は、Windows の export する名前と序数だけに入口がある。
#[test]
fn a_table_dll_answers_what_windows_exports() -> Result<(), Halt> {
    let mut world = world()?;
    let version = Hinstance(world.load::<LoadLibraryA>("version", |name| (name,))?.value);
    for (text, expected) in [("F1", Answer::new(GATES + 0x10)), ("F3", Answer::fail(NO_NAME, 0)), ("F4", Answer::new(INSIDE))] {
        assert_eq!(world.load::<GetProcAddress>(text, |name| (version, name))?, expected, "{text}");
    }
    let absent = Answer::fail(NO_ORDINAL, 0);
    for (number, expected) in [(1, Answer::new(GATES + 0x10)), (2, Answer::new(GATES + 0x20)), (3, Answer::new(GATES + 0x30)), (4, absent)] {
        assert_eq!(world.run::<GetProcAddress>((version, Va::new(number)))?, expected, "{number}");
    }
    // 版 6 の comctl32 の、版 5.82 に無い名前は測っていない。
    let controls = Hinstance(world.load::<LoadLibraryA>("comctl32", |name| (name,))?.value);
    assert_eq!(world.load::<GetProcAddress>("F3", |name| (controls, name)), Err(refused(Kernel32Case::ExportsUnmeasured)));
    assert_eq!(world.load::<GetProcAddress>("F1", |name| (Hinstance(0x1234_0000), name))?, Answer::fail(WinError::MOD_NOT_FOUND, 0));
    Ok(())
}

/// スレッドを終える前に一つ放す。終わりの知らせの要る放し方は測っていない。
#[test]
fn an_ending_thread_lets_go_of_one_load() -> Result<(), Halt> {
    let mut world = world()?;
    let version = world.load::<LoadLibraryA>("version", |name| (name,))?.value;
    world.load::<LoadLibraryA>(&name(0), |name| (name,))?;
    for handle in [0, base(0), version] {
        world.exited = None;
        assert!(world.run::<FreeLibraryAndExitThread>((Hinstance(handle), ExitNumber(7))).is_err());
        assert_eq!((world.exited, world.depth), (Some(7), 0), "{handle:#x}");
    }
    assert_eq!(world.unloaded, ["version"]);
    assert_eq!(world.modules.named(&name(0)).map(crate::modules::Module::usage), Some(1));
    assert_eq!(world.run::<FreeLibraryAndExitThread>((Hinstance(base(0)), ExitNumber(7))), Err(refused(Kernel32Case::GuestDllUnloadedByExit)));
    Ok(())
}
