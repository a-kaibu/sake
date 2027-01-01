//! 結ぶ関数の性質。Windows との照合は guest/iocp.golden と guest/asyncio.golden の縦断試験。

use kome::{ObjectId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::step::{Answer, Halt};

use super::{AsyncFile, Attaching, create_io_completion_port, file_of, quieter, set_file_completion_notification_modes};
use crate::error::{INVALID_HANDLE_VALUE, WinError};
use crate::handles::{EndKey, FileKey, Object};
use crate::pipe::table::types::{Open, Quiet};
use crate::ports::PortKey;

const FILE: u32 = 4;
const NOTHING: u32 = 8;

/// ハンドル 4 に重なった入出力のファイルが一つある世界。
struct World {
    objects: BTreeMap<u32, Object>,
    files: BTreeMap<FileKey, AsyncFile>,
    limits: Vec<u32>,
}

fn world() -> World {
    let (mut kernel, process) = crate::testing::process();
    let signal: ObjectId = kernel.create_object(process, kome::SignalSpec::new(kome::SignalMode::Keep, 1)).unwrap();
    let file = FileKey::new(1);
    let mut world = World { objects: BTreeMap::new(), files: BTreeMap::new(), limits: Vec::new() };
    world.objects.insert(FILE, Object::File(file));
    world.files.insert(file, AsyncFile { signal, port: None, quiet: Quiet::default() });
    world
}

impl Attaching for World {
    fn object(&self, handle: Handle) -> Option<Object> {
        self.objects.get(&handle.0).copied()
    }

    fn process(&self) -> ProcessId {
        crate::testing::process().1
    }

    fn async_file(&mut self, file: FileKey) -> Option<&mut AsyncFile> {
        self.files.get_mut(&file)
    }

    fn pipe_end(&mut self, _: EndKey) -> Option<&mut Open> {
        None
    }

    fn new_port(&mut self, limit: u32) -> Result<(Handle, PortKey), Halt> {
        let signal = self.files.values().next().unwrap().signal;
        let number = u32::try_from(self.limits.len()).unwrap();
        self.limits.push(limit);
        let (handle, port) = (number.wrapping_add(0x100), PortKey::new(number, signal));
        self.objects.insert(handle, Object::Port(port));
        Ok((Handle(handle), port))
    }
}

proptest! {
    #[test]
    fn a_file_binds_once(threads in 0_u32..9, key in any::<u32>()) {
        let mut world = world();
        let made = create_io_completion_port(&mut world, (Handle(FILE), Handle(0), Number(key), Number(threads)));
        prop_assert_eq!(made, Ok(Answer::new(0x100)));
        prop_assert_eq!(world.limits.first().copied(), Some(if threads == 0 { 4 } else { threads }));
        let again = create_io_completion_port(&mut world, (Handle(FILE), Handle(0x100), Number(key), Number(0)));
        prop_assert_eq!(again, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        let with_port = create_io_completion_port(&mut world, (Handle(INVALID_HANDLE_VALUE), Handle(0x100), Number(key), Number(0)));
        prop_assert_eq!(with_port, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        let nothing = create_io_completion_port(&mut world, (Handle(NOTHING), Handle(0), Number(key), Number(0)));
        prop_assert_eq!(nothing, Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
    }

    #[test]
    fn modes_only_add_up(flags in any::<u32>()) {
        let mut world = world();
        let answer = set_file_completion_notification_modes(&mut world, (Handle(FILE), Flags(flags)));
        let expected = quieter(Some(Quiet::default()), flags & 0xFF);
        prop_assert_eq!(answer, Ok(if expected.is_some() { Answer::new(1) } else { Answer::fail(WinError::INVALID_PARAMETER, 0) }));
        let kept = match expected {
            Some(quiet) => quiet,
            None => Quiet::default(),
        };
        prop_assert_eq!(world.files.values().next().map(|file| file.quiet), Some(kept));
        let nothing = set_file_completion_notification_modes(&mut world, (Handle(NOTHING), Flags(0)));
        prop_assert_eq!(nothing, Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
        prop_assert_eq!(file_of(Some(Object::Desktop)).is_err(), true);
    }
}
