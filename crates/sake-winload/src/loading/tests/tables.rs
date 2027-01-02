//! 表の DLL の読み込みと解放、データファイル、扱わない使い方。

use proptest::prelude::*;
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::args::{Flags, Handle, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::super::calls::{FreeLibrary, LoadLibraryA, LoadLibraryExA, LoadLibraryExW};
use super::library::{Content, Home, Library};
use super::world::{EXE, World};

fn refused(case: Kernel32Case) -> Result<Answer, Halt> {
    Err(Halt::Refused(case.into()))
}

proptest! {
    /// 表の DLL は、読み込んだ数だけ放すと読み込んでいないものになり、その時に一度だけ状態を捨てる。
    #[test]
    fn a_table_library_lives_while_it_is_counted(acts in proptest::collection::vec(proptest::bool::weighted(0.6), 0..24), full: bool) {
        let mut world = World::new(Vec::new());
        let (mut loads, mut gone) = (0u32, 0usize);
        let mut page = Hinstance(0);
        for load in acts {
            if load {
                let name = if full { "C:\\Windows\\System32\\version.dll" } else { "Version" };
                page = Hinstance(world.load::<LoadLibraryA>(name, |name| (name,))?.value);
                loads = loads.saturating_add(1);
            } else {
                let answer = world.run::<FreeLibrary>((page,))?;
                prop_assert_eq!(answer.value, u32::from(loads != 0));
                prop_assert_eq!(answer.error == Some(WinError::MOD_NOT_FOUND), loads == 0);
                gone = gone.saturating_add(usize::from(loads == 1));
                loads = loads.saturating_sub(1);
            }
            prop_assert_eq!(world.ledger.loaded("version"), loads != 0);
            prop_assert_eq!(world.unloaded.len(), gone);
            prop_assert_eq!(world.depth, 0);
        }
    }

    /// データファイルは置いて印つきの基底で答え、放すのは一度だけ。無いファイルと、イメージでないファイルは置かない。
    #[test]
    fn a_data_file_is_held_until_freed(content in prop_oneof![3 => Just(Content::Image), 1 => Just(Content::Absent), 1 => Just(Content::Empty), 1 => Just(Content::Damaged)], way in 0u8..3, flags in 3u32..8) {
        let mut world = World::new(vec![Library { home: Home::Path, content, needs: Vec::new(), entry: false, agrees: true }]);
        let call = |world: &mut World, name: &str| match way {
            0 => world.load::<LoadLibraryExA>(name, |name| (name, Handle(0), Flags(2))),
            1 => world.load_wide::<LoadLibraryExW>(name, |name| (name, Handle(0), Flags(2))),
            _ => world.load_wide::<LoadLibraryExW>(name, |name| (name, Handle(0), Flags(0x40))),
        };
        let answer = call(&mut world, "C:\\path\\dll0.dll");
        match content {
            Content::Image => {
                let answer = answer?;
                prop_assert_eq!(answer.error, Some(WinError::SUCCESS));
                prop_assert_eq!(sake_kernel32_core::datafile::base(answer.value).and_then(|base| world.data.get(&base)), Some(&(way == 2)));
                prop_assert_eq!(world.run::<FreeLibrary>((Hinstance(answer.value),))?, Answer::new(1));
                prop_assert_eq!(world.run::<FreeLibrary>((Hinstance(answer.value),))?, Answer::fail(WinError::BAD_EXE_FORMAT, 0));
            }
            Content::Absent => prop_assert_eq!(answer, Ok(Answer::fail(WinError::FILE_NOT_FOUND, 0))),
            Content::Empty | Content::Damaged => prop_assert_eq!(answer, refused(Kernel32Case::DatafileNotImage)),
        }
        prop_assert!(world.data.is_empty());
        if way == 0 {
            prop_assert_eq!(call(&mut world, "dll0.dll"), refused(Kernel32Case::DatafileWithoutPath));
        }
        prop_assert_eq!(world.load::<LoadLibraryExA>("C:\\path\\dll0.dll", |name| (name, Handle(0), Flags(flags))), refused(Kernel32Case::OtherLoadFlags));
        prop_assert_eq!(world.load::<LoadLibraryExA>("C:\\path\\dll0.dll", |name| (name, Handle(flags), Flags(0))), refused(Kernel32Case::NonzeroReservedArg));
    }
}

#[test]
fn the_program_itself_is_not_counted() -> Result<(), Halt> {
    let mut world = World::new(Vec::new());
    assert_eq!(world.load::<LoadLibraryA>("GAME.EXE", |name| (name,))?, Answer::new(EXE.0));
    assert_eq!(world.run::<FreeLibrary>((EXE,))?, Answer::new(1));
    assert_eq!(world.run::<LoadLibraryA>((Va::new(0),)), refused(Kernel32Case::NullName));
    assert_eq!(world.load::<LoadLibraryA>("nowhere0.dll", |name| (name,))?, Answer::fail(WinError::MOD_NOT_FOUND, 0));
    Ok(())
}
