//! 試験の user32 の状態とゲストのメモリの模型。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId, ThreadId};
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_user32_core::cases::User32Case;
use sake_user32_core::imedesk::Desk;
use sake_user32_core::send::Windows;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Memory, Va};
use sake_winapi::step::Halt;

use super::Imm;
use crate::context::Contexts;

/// 呼ぶスレッドと他のスレッド。
pub(crate) const OWN: ThreadId = ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
/// 他のスレッド。
pub(crate) const OTHER: ThreadId = ThreadId::saved(2, NonZeroU32::MIN, InstanceId::new(1));

/// ウィンドウの表とフォーカスの模型。
#[derive(Debug, Default)]
pub(crate) struct Screen {
    pub(crate) windows: BTreeMap<Hwnd, ThreadId>,
    pub(crate) focus: Option<Hwnd>,
    pub(crate) associations: BTreeMap<Hwnd, u32>,
}

impl Windows for Screen {
    fn thread_of(&self, hwnd: Hwnd) -> Option<ThreadId> {
        self.windows.get(&hwnd).copied()
    }
}

impl Desk for Screen {
    fn focus(&self, _: ThreadId) -> Option<Hwnd> {
        self.focus
    }

    fn association(&self, hwnd: Hwnd) -> Option<u32> {
        self.associations.get(&hwnd).copied()
    }

    fn associate(&mut self, hwnd: Hwnd, context: Option<u32>) {
        match context {
            Some(context) => self.associations.insert(hwnd, context),
            None => self.associations.remove(&hwnd),
        };
    }

    fn default_window(&mut self, _: ThreadId) -> Result<Option<Hwnd>, kome::Resource> {
        Ok((!self.windows.is_empty()).then_some(Hwnd(0x99)))
    }

    fn stray(&self, _: Hwnd) -> Result<WinError, User32Case> {
        Ok(WinError::INVALID_WINDOW_HANDLE)
    }
}

/// どこも読めるメモリ。
#[derive(Debug, Default)]
pub(crate) struct Words(pub(crate) Vec<(Va, Vec<u8>)>);

impl Memory for Words {
    fn load(&mut self, _: ProcessId, _: Va, into: &mut [u8]) -> Result<(), Halt> {
        into.fill(0);
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.0.push((at, bytes.to_vec()));
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}

/// 模型を借りた関数の状態。
#[derive(Debug, Default)]
pub(crate) struct World {
    pub(crate) contexts: Contexts,
    pub(crate) screen: Screen,
    pub(crate) memory: Words,
}

impl World {
    /// 呼ぶスレッドのウィンドウ 2・4 と、他のスレッドのウィンドウ 6。フォーカスは 2。
    pub(crate) fn new() -> World {
        let mut world = World::default();
        world.screen.windows.insert(Hwnd(2), OWN);
        world.screen.windows.insert(Hwnd(4), OWN);
        world.screen.windows.insert(Hwnd(6), OTHER);
        world.screen.focus = Some(Hwnd(2));
        world
    }

    /// スレッド `OWN` の呼び出しの状態。
    pub(crate) fn imm(&mut self, page: CodePage) -> Imm<'_> {
        Imm { contexts: &mut self.contexts, desk: &mut self.screen, thread: OWN, page, guest: Guest::new(&mut self.memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
    }
}
