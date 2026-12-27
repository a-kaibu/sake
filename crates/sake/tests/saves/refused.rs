//! 開くのを拒む保存。

use sake::host::StorageError;
use sake::run::{MachineFont, Program, Reference, Slice, Wait};
use sake::session::{Advanced, Flow, Unopened};
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::HEADLESS;

use super::{Run, headless, open, start};
use crate::machine_fonts::with_machine_fonts;

/// 保存は、書いたビルドの識別 (長さと文字) から始まる。別のビルドの保存は、中を読まずに拒む。
#[test]
fn a_save_of_another_build_is_refused() {
    let mut saved = start(Program::exe(HEADLESS), headless(Behavior::default())).save().unwrap();
    *saved.get_mut(1).unwrap() = b'-';
    let refused = open(headless(Behavior::default()), &saved);
    assert!(matches!(&refused, Err(Unopened::Build(build)) if build.starts_with('-')), "{refused:?}");
}

#[test]
fn a_missing_file_or_font_refuses_the_save() {
    // ファイルを開いている間に保存する。
    let mut session = start(Program::exe(HEADLESS), headless(Behavior::default()));
    while session.host().open_files() == 0 {
        session = match session.advance(Slice { steps: 100, wait: Wait::Sleep }) {
            Advanced::Paused(paused, _) => paused,
            Advanced::Ended(ended) => panic!("開かずに終わった: {:?}", ended.outcome),
        };
    }
    let saved = session.save().unwrap();
    let refused = open(FakeHost::new(Behavior::default()), &saved);
    assert!(matches!(refused, Err(Unopened::File(_, StorageError::NotFound))), "{refused:?}");
    let cut = saved.get(..saved.len() / 2).unwrap();
    assert!(matches!(open(headless(Behavior::default()), cut), Err(Unopened::State(_))));
    assert!(open(headless(Behavior::default()), &saved).is_ok());

    with_machine_fonts(|fonts| {
        let program = Program { fonts, ..Program::exe(HEADLESS) };
        let saved = start(program, headless(Behavior::default())).save().unwrap();
        let refused = open(headless(Behavior::default()), &saved);
        assert!(matches!(refused, Err(Unopened::Font(_))), "{refused:?}");
        // 名前が同じでも、中身の違うフォントでは開かない。
        let outlines: Vec<MachineFont<'_>> = fonts.iter().filter(|font| !font.name.to_ascii_lowercase().ends_with(".fon")).copied().collect();
        let swapped: Vec<MachineFont<'_>> = outlines.iter().zip(outlines.iter().cycle().skip(1)).map(|(font, other)| MachineFont { name: font.name, bytes: other.bytes }).collect();
        let refused = Run::open(headless(Behavior::default()), Reference, &saved, &swapped, Flow::default()).map_err(|(error, _)| error);
        assert!(matches!(refused, Err(Unopened::Font(_))), "{refused:?}");
        assert!(Run::open(headless(Behavior::default()), Reference, &saved, fonts, Flow::default()).is_ok());
        Ok(())
    })
    .unwrap();
}
