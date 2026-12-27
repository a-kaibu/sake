//! 画面と入力の状態の全て: user32 の状態と、その下の gdi32 の状態。土台は [`Gui`] としてだけ知る。

use sake_num::{Absent, OrAbsent};
use core::any::Any;
use sake_ordered::BTreeMap;

use kome::{Instant, ProcessId, ThreadId};
use sake_font::sysface::FontFile;
use sake_save::Save;
use sake_scene::Scene;

use super::User;
use sake::end::End;
use sake::host::{InputEvent, Shown};
use sake::run::{FontList, MachineFont, Options};
use sake::win::api::Dll;
use sake::win::args::Hwnd;
use sake::win::ctx::{Borrowed, DllState, Holds, Within};
use sake_gdi32::Gdi;
use sake::win::gui::{Beneath, Gui};
use sake::win::leaf::Loans;
use sake::win::{Core, Env, Windows};

/// user32 と gdi32 の状態。
#[derive(Debug, Default, Save)]
pub struct Desk {
    /// user32 の状態。
    #[save(1)]
    pub user: User,
    /// gdi32 の状態。
    #[save(2)]
    pub gdi: Gdi,
    /// プロセスごとの状態 ([`Locals`]) を今表に出しているプロセス。
    #[save(3)]
    current: Option<ProcessId>,
    /// 他のプロセスの、プロセスごとの状態。
    #[save(4)]
    rested: BTreeMap<ProcessId, Locals>,
}

/// 二つの DLL の状態のうち、プロセスごとのもの。
#[derive(Debug, Default, Save)]
struct Locals {
    #[save(1)]
    user: super::Local,
    #[save(2)]
    gdi: sake_gdi32::Local,
}

impl Desk {
    /// プロセス `process` の、プロセスごとの状態を表に出す (初めてなら初めの状態)。
    ///
    /// # 契約
    /// - 後: 二つの DLL の `local` は `process` のもので、前に出していたプロセスのものはしまってある @test(sake::guests childproc::the_default_host_matches_windows)
    fn turn(&mut self, process: ProcessId) {
        if self.current == Some(process) {
            return;
        }
        let mut locals = self.rested.remove(&process).absent_default(Absent::NotFound);
        core::mem::swap(&mut self.user.local, &mut locals.user);
        core::mem::swap(&mut self.gdi.local, &mut locals.gdi);
        if let Some(previous) = self.current.replace(process) {
            self.rested.insert(previous, locals);
        }
    }

    /// ウィンドウ `hwnd` のクライアントの面を `face` にしてホストへ見せる ([`sake_gdi32::windowed::WindowSurfaces::hang_over`])。
    ///
    /// # 契約
    /// - 前: `face` はクライアントの大きさで、四つ目のバイトは 0 @caller
    /// - 拒む: ウィンドウが無ければ内部の不変条件の違反
    /// - 後: 面を `face` にし、ホストへの出力に足した @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Hwnd, Shown) -> Result<(), End>)]
    pub fn show_face(&mut self, env: &mut Env<'_>, hwnd: Hwnd, face: Shown) -> Result<(), End> {
        self.gdi.windows.hang_over(&mut env.viewer(), hwnd, face).ok_or(unseated())
    }

    /// ウィンドウ `hwnd` のクライアントの面を `draw` で書き換えてホストへ見せる ([`sake_gdi32::windowed::WindowSurfaces::draw_over`])。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ内部の不変条件の違反、`draw` が拒めばその誤り
    /// - 後: `draw` が書いた面をホストへの出力に足した @test(sake::guests ddclip::the_default_host_matches_windows)
    #[flux_rs::spec(fn<F>(&mut Self, &mut Env, Hwnd, F) -> Result<(), End>)]
    pub fn draw_face<F: FnOnce(&mut Vec<u8>) -> Result<(), End>>(&mut self, env: &mut Env<'_>, hwnd: Hwnd, draw: F) -> Result<(), End> {
        self.gdi.windows.draw_over(&mut env.viewer(), hwnd, draw).ok_or(unseated())?
    }

    /// 動いているプロセス `process` の状態を `gui` から借りる。
    fn of(gui: &mut dyn Gui, process: ProcessId) -> Option<&mut Desk> {
        gui.lend(process, Dll::User32)?.downcast_mut()
    }
}

/// 面を写すウィンドウの無い誤り。
const fn unseated() -> End {
    sake::win::state("面を写すウィンドウが無い")
}

impl Gui for Desk {
    fn lend(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any> {
        self.turn(process);
        if dll == Dll::Gdi32 {
            Some(&mut self.gdi)
        } else if dll == Dll::User32 {
            Some(self)
        } else {
            None
        }
    }

    fn start(&mut self, fonts: &[MachineFont<'_>], list: FontList, options: &Options) -> Result<(), End> {
        *self = Desk { user: User::new(options.screen), gdi: Gdi::started(fonts, list, options)?, current: None, rested: BTreeMap::new() };
        self.user.popup_menus = options.popup_menus;
        self.user.code_page = options.code_page;
        Ok(())
    }

    fn scene(&mut self) -> Scene {
        let drawn = self.gdi.windows.legible();
        // 今の表にないプロセスのクラスは、しまった側にある。
        let classes = core::iter::once(&self.user.local).chain(self.rested.values().map(|locals| &locals.user));
        super::scene::scene(&self.user, &classes.collect::<Vec<_>>(), &drawn)
    }

    fn machine_fonts(&self) -> &[FontFile] {
        &self.gdi.system
    }

    fn entered(&mut self, win: &Windows, env: &mut Env<'_>) -> Result<(), End> {
        super::peek::quiet_ended(&mut self.user, win, env)
    }

    fn clock_reached(&mut self, win: &Windows, env: &mut Env<'_>) -> Result<(), End> {
        super::peek::clock_reached(&mut self.user, win, env)
    }

    fn input(&mut self, win: &Windows, env: &mut Env<'_>, event: InputEvent) -> Result<(), End> {
        self.entered(win, env)?;
        self.turn(win.process());
        super::input::inject(&mut self.user, env, event)
    }

    fn thread_exited(&mut self, win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, alive: bool) -> Result<(), End> {
        self.turn(win.process());
        super::thread_exited(self, win, env, thread, alive)
    }

    fn forget(&mut self, process: ProcessId) {
        self.user.raw_inputs.remove(&process);
        self.rested.remove(&process);
        if self.current == Some(process) {
            self.current = None;
            self.user.local = super::Local::default();
            self.gdi.local = sake_gdi32::Local::default();
        }
    }

    fn refresh(&mut self, env: &mut Env<'_>) {
        super::page::settled(&mut self.user, env);
        self.gdi.windows.refreshed(&mut env.viewer());
    }

    fn next_refresh(&self) -> Option<Instant> {
        self.gdi.windows.next_refresh()
    }

    fn show_again(&mut self, env: &mut Env<'_>) {
        self.gdi.windows.present_all(&mut env.viewer());
    }
}

impl Beneath for Desk {
    fn lend(gui: &mut dyn Gui, process: ProcessId) -> Option<&mut Desk> {
        Desk::of(gui, process)
    }
}

impl Holds<User> for Desk {
    fn part(&mut self) -> (&mut User, &mut Gdi) {
        (&mut self.user, &mut self.gdi)
    }
}

impl Holds<Gdi> for Desk {
    fn part(&mut self) -> (&mut Gdi, &mut Within) {
        (&mut self.gdi, &mut [])
    }
}

impl DllState for User {
    type Lent = User;

    type Side = Within;

    type Under = Gdi;

    fn lend<'l>(loans: &'l mut Loans<'_>, process: ProcessId) -> Option<Borrowed<'l, User>> {
        let desk = Desk::of(loans.gui(), process)?;
        Some((&mut desk.user, &mut [], &mut desk.gdi))
    }

    fn split<'a>(win: &'a mut Windows, lent: &'a mut User) -> (&'a mut User, &'a mut Core) {
        (lent, &mut win.core)
    }

    fn of<'a>(_: &'a Windows, lent: &'a User) -> &'a User {
        lent
    }
}

#[cfg(test)]
mod tests {
    use super::Desk;

    /// 実行を始める前の状態は、書いて読み、書き直すと同じバイト列になる。
    #[test]
    fn the_first_state_returns() {
        let bytes = sake_save::write(&Desk::default());
        let desk: Desk = sake_save::read(&bytes).unwrap();
        assert_eq!(sake_save::write(&desk), bytes);
    }
}
