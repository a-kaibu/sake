//! 通知の関数の性質。合図は本物の kome。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};
use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::files::names::NamePage;
use sake_kernel32_core::handles::Handles;
use sake_winapi::args::{Bool32, Flags, Handle};
use sake_winapi::error::{INVALID_HANDLE_VALUE, WinError};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{Watching, find_close_change_notification, find_first_change_notification_a, find_first_change_notification_w, find_next_change_notification};
use crate::directories::Directories;
use crate::path::Ending;
use crate::volume::tests::{NAME, World};
use crate::volume::{Kind, Volumes};
use crate::watches::Watches;

struct Watched {
    world: World,
    watches: Watches,
    handles: Handles,
    kernel: Kernel,
    process: ProcessId,
}

impl Watched {
    fn new(found: Result<Kind, WinError>) -> Result<Watched, TestCaseError> {
        let fail = |error: kome::Error| TestCaseError::fail(format!("{error:?}"));
        let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).map_err(fail)?;
        let page = PageSize::new(4096).ok_or_else(|| TestCaseError::fail("ページの大きさ"))?;
        let process = kernel.create_process(AddrWidth::Bits32, page).map_err(fail)?.0;
        Ok(Watched { world: World::new("C:\\dir", found), watches: Watches::default(), handles: Handles::default(), kernel, process })
    }
}

impl Directories for Watched {
    fn guest(&mut self) -> Guest<'_> {
        self.world.guest()
    }

    fn code_page(&self) -> CodePage {
        self.world.code_page()
    }

    fn current_dir(&self) -> &HostPath {
        self.world.current_dir()
    }

    fn name_page(&self) -> NamePage {
        self.world.name_page()
    }

    fn environment(&self) -> &Environment {
        self.world.environment()
    }
}

impl Volumes for Watched {
    fn kind_of(&mut self, path: &HostPath, ending: Ending) -> Result<Result<Kind, WinError>, Halt> {
        self.world.kind_of(path, ending)
    }
}

impl Watching for Watched {
    fn watches(&mut self) -> &mut Watches {
        &mut self.watches
    }

    fn handles(&mut self) -> &mut Handles {
        &mut self.handles
    }

    fn kernel(&mut self) -> (&mut Kernel, ProcessId) {
        (&mut self.kernel, self.process)
    }
}

fn ran<T>(result: Result<T, Halt>) -> Result<T, TestCaseError> {
    result.map_err(|halt| TestCaseError::fail(format!("{halt:?}")))
}

proptest! {
    #[test]
    fn a_watch_is_made_asked_and_closed(filter in 1_u32..0x20, subtree in any::<bool>(), wide in any::<bool>()) {
        let mut state = Watched::new(Ok(Kind::Directory))?;
        let make = if wide { find_first_change_notification_w } else { find_first_change_notification_a };
        if !wide {
            for (at, byte) in (NAME..).zip(*b"C:\\dir\0") {
                state.world.memory.insert(at, byte);
            }
        }
        let answer = ran(make(&mut state, (Va::new(NAME), Bool32(u32::from(subtree)), Flags(filter))))?;
        let handle = Handle(answer.value);
        prop_assert_ne!(answer.value, INVALID_HANDLE_VALUE);
        prop_assert_eq!(ran(find_next_change_notification(&mut state, (handle,)))?.value, 1);
        prop_assert_eq!(ran(find_close_change_notification(&mut state, (handle,)))?.value, 1);
        prop_assert!(state.watches.is_empty());
        let closed = ran(find_close_change_notification(&mut state, (handle,)))?;
        prop_assert_eq!((closed.value, closed.error), (0, Some(WinError::INVALID_HANDLE)));
    }

    #[test]
    fn a_file_is_not_watched(wide_filter in 1_u32..0x20) {
        let mut state = Watched::new(Ok(Kind::File))?;
        let answer = ran(find_first_change_notification_w(&mut state, (Va::new(NAME), Bool32(0), Flags(wide_filter))))?;
        prop_assert_eq!((answer.value, answer.error), (INVALID_HANDLE_VALUE, Some(WinError::DIRECTORY)));
        prop_assert!(state.watches.is_empty());
    }
}
