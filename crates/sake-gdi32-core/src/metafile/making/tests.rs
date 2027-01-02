use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::FileKey;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{Hdc, RecordableDc, Ansi, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::*;
use crate::metafile::MEASURED;
use crate::palette::model::{Bytes, process, put};

const NAME: u32 = 0x1000;

#[derive(Default)]
struct Table {
    next: u32,
    dcs: BTreeMap<Hgdi, Recording>,
    metafiles: BTreeMap<Hgdi, Metafile>,
    files: BTreeMap<Hgdi, FileKey>,
}

impl Table {
    fn handle(&mut self) -> Hgdi {
        self.next = self.next.saturating_add(1);
        Hgdi(self.next)
    }
}

impl Files for Table {
    fn is_object(&self, handle: Hgdi) -> bool {
        self.dcs.contains_key(&handle) || self.metafiles.contains_key(&handle)
    }

    fn surface(&self, handle: Hgdi) -> Option<Surface> {
        (handle == Hgdi(0x100)).then_some(Surface::Screen)
    }

    fn add_dc(&mut self, recording: Recording) -> Option<Hgdi> {
        let handle = self.handle();
        self.dcs.insert(handle, recording);
        Some(handle)
    }

    fn take_dc(&mut self, dc: Hgdi, format: Format) -> Option<Vec<u8>> {
        if self.dcs.get(&dc).is_none_or(|held| held.format() != format) {
            return None;
        }
        self.dcs.remove(&dc).map(|recording| recording.bytes())
    }

    fn add_metafile(&mut self, metafile: Metafile) -> Option<Hgdi> {
        let handle = self.handle();
        self.metafiles.insert(handle, metafile);
        Some(handle)
    }

    fn remove_metafile(&mut self, handle: Hgdi, format: Format) -> bool {
        if self.metafiles.get(&handle).is_none_or(|held| held.format != format) {
            return false;
        }
        self.metafiles.remove(&handle).is_some()
    }

    fn hold(&mut self, owner: Hgdi, file: FileKey) {
        self.files.insert(owner, file);
    }

    fn release(&mut self, owner: Hgdi) -> Option<FileKey> {
        self.files.remove(&owner)
    }
}

#[derive(Default)]
struct World {
    table: Table,
    recording: BTreeSet<u32>,
    memory: Bytes,
}

impl World {
    fn making(&mut self) -> Making<'_> {
        Making { files: &mut self.table, recording: &mut self.recording, screen: MEASURED.pixels, code_page: CodePage::Western, guest: Guest::new(&mut self.memory, process()) }
    }
}

const fn file() -> FileKey {
    FileKey::new(7)
}

fn done(step: Result<Step<Wanted, Next>, Halt>) -> Answer {
    let Ok(Step::Done(answer)) = step else { panic!("答えない: {step:?}") };
    answer
}

#[test]
fn a_metafile_without_a_name_is_kept_in_memory() {
    let mut world = World::default();
    let dc = done(CreateMetaFile::<Ansi>::start(world.making(), (Va::new(0),))).value;
    assert!(world.recording.contains(&dc));
    let metafile = done(Close::<Windows>::start(world.making(), (RecordableDc(dc),))).value;
    assert!(world.recording.is_empty());
    assert_eq!(done(Delete::<Enhanced>::start(world.making(), (Hgdi(metafile),))), Answer::fail(WinError::INVALID_HANDLE, 0));
    assert_eq!(done(Delete::<Windows>::start(world.making(), (Hgdi(metafile),))), Answer::new(1));
    assert_eq!(done(Delete::<Windows>::start(world.making(), (Hgdi(metafile),))), Answer::fail(WinError::INVALID_HANDLE, 0));
}

#[test]
fn a_named_metafile_is_written_when_closed_and_released_when_deleted() {
    let mut world = World::default();
    put(&mut world.memory, NAME, b"a.wmf\0");
    let Ok(Step::Ask(Wanted::Open { .. }, next)) = CreateMetaFile::<Ansi>::start(world.making(), (Va::new(NAME),)) else { panic!("開かない") };
    let dc = done(CreateMetaFile::<Ansi>::resume(world.making(), next, Got::Opened(file()))).value;
    let Ok(Step::Ask(Wanted::Write { file: written, bytes }, next)) = Close::<Windows>::start(world.making(), (RecordableDc(dc),)) else { panic!("書かない") };
    assert_eq!((written, bytes.is_empty()), (file(), false));
    let answer = done(Close::<Windows>::resume(world.making(), next, Got::Written(file())));
    assert_eq!(answer, Answer::fail(WinError::SUCCESS, answer.value));
    let Ok(Step::Ask(Wanted::Release(released), next)) = Delete::<Windows>::start(world.making(), (Hgdi(answer.value),)) else { panic!("閉じない") };
    assert_eq!(released, file());
    assert_eq!(done(Delete::<Windows>::resume(world.making(), next, Got::Released)), Answer::new(1));
}

#[test]
fn an_empty_name_and_a_file_that_cannot_be_made_give_no_dc() {
    let mut world = World::default();
    put(&mut world.memory, NAME, &[0, 0]);
    assert_eq!(done(CreateMetaFile::<Wide>::start(world.making(), (Va::new(NAME),))), Answer::fail(WinError::INVALID_NAME, 0));
    put(&mut world.memory, NAME, b"a\0");
    let Ok(Step::Ask(_, next)) = CreateMetaFile::<Ansi>::start(world.making(), (Va::new(NAME),)) else { panic!("開かない") };
    assert_eq!(done(CreateMetaFile::<Ansi>::resume(world.making(), next, Got::Failed)), Answer::new(0));
    assert!(world.table.dcs.is_empty());
}

#[test]
fn a_reference_that_is_no_dc_gives_no_enhanced_dc() {
    let mut world = World::default();
    let args = (Hdc(0x55), Va::new(0), Va::new(0), Va::new(0));
    assert_eq!(done(CreateEnhMetaFile::<Ansi>::start(world.making(), args)), Answer::new(0));
}

proptest! {
    /// 参照の DC が画面なら、逆向きでない枠の拡張メタファイルは作れて、逆向きの枠は ERROR_INVALID_PARAMETER。
    #[test]
    fn a_frame_is_accepted_unless_it_is_inverted(edges in proptest::array::uniform4(-20_i32..20)) {
        let mut world = World::default();
        let bytes: Vec<u8> = edges.iter().flat_map(|edge| edge.to_le_bytes()).collect();
        put(&mut world.memory, NAME, &bytes);
        let answer = done(CreateEnhMetaFile::<Wide>::start(world.making(), (Hdc(0x100), Va::new(0), Va::new(NAME), Va::new(0))));
        let [left, top, right, bottom] = edges;
        if crate::metafile::accepts(sake_geom::Rect { left, top, right, bottom }) {
            prop_assert!(world.recording.contains(&answer.value));
        } else {
            prop_assert_eq!(answer, Answer::fail(WinError::INVALID_PARAMETER, 0));
        }
    }
}
