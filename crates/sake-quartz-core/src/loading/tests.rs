use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{BROKEN_FILE, E_POINTER, Loading, Open, Opened, RenderFile, UNKNOWN_FILE, VFW_E_NOT_FOUND, loaded};
use crate::cases::QuartzCase;
use crate::controls::S_OK;
use crate::controls::tests::World;

/// グラフのポインタ。
const THIS: ComObject = ComObject(0x100);
/// 4 分音符一つ分の MIDI。
const MIDI: &[u8] = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c\0\x90\x3c\x40\x60\x80\x3c\x40\0\xff\x2f\0";

/// 開く頼みの答え `opened` の後の答え。
fn after(opened: Opened) -> Result<Step<Open, Loading>, Halt> {
    let mut world = World::new(false);
    RenderFile::resume(world.view(), Loading, opened)
}

#[test]
fn a_file_is_opened_or_refused() {
    let mut world = World::new(false);
    let name = Va::new(0x10);
    let started = RenderFile::start(world.view(), (THIS, name, Va::new(0)));
    assert_eq!(started, Ok(Step::Ask(Open { graph: THIS, name }, Loading)));
    let none = RenderFile::start(world.view(), (THIS, Va::new(0), Va::new(0)));
    assert_eq!(none, Ok(Step::Done(Answer::new(E_POINTER))));
    let listed = RenderFile::start(world.view(), (THIS, name, Va::new(4)));
    assert_eq!(listed, Err(Halt::Refused(QuartzCase::PlayList.into())));
    let mut full = World::new(true);
    let again = RenderFile::start(full.view(), (THIS, name, Va::new(0)));
    assert_eq!(again, Err(Halt::Refused(QuartzCase::SecondRender.into())));
    assert_eq!(after(Opened::Missing), Ok(Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, VFW_E_NOT_FOUND))));
    assert_eq!(after(Opened::NoDirectory), Ok(Step::Done(Answer::fail(WinError::PATH_NOT_FOUND, VFW_E_NOT_FOUND))));
    assert_eq!(after(Opened::Unnamed(WinError::INVALID_NAME)), Ok(Step::Done(Answer::fail(WinError::INVALID_NAME, VFW_E_NOT_FOUND))));
    assert_eq!(after(Opened::Empty), Ok(Step::Done(Answer::fail(WinError::SUCCESS, UNKNOWN_FILE))));
    assert_eq!(after(Opened::Unopenable), Err(Halt::Refused(QuartzCase::UnopenableFile.into())));
}

#[test]
fn contents_become_a_song_or_an_answer() {
    let mut world = World::new(false);
    assert_eq!(loaded(world.view(), THIS, MIDI), Ok(S_OK));
    assert!(world.graphs.kind(THIS.0).unwrap().song.is_some());
    let mut empty = World::new(false);
    assert_eq!(loaded(empty.view(), THIS, b""), Ok(UNKNOWN_FILE));
    assert_eq!(loaded(empty.view(), THIS, b"MThd\0\0"), Ok(BROKEN_FILE));
    assert_eq!(loaded(empty.view(), THIS, b"RIFF"), Err(Halt::Refused(QuartzCase::NotMidi.into())));
}

proptest! {
    #[test]
    fn cut_files_never_become_songs(kept in 0_usize..22) {
        let mut world = World::new(false);
        let answer = loaded(world.view(), THIS, MIDI.get(..kept).unwrap());
        prop_assert!(answer != Ok(S_OK));
        prop_assert!(world.graphs.kind(THIS.0).unwrap().song.is_none());
    }
}
