//! `-[NSSavePanel runModal]`: パネルを出し、決めるか取り消すまで、操作とタイマーを回す。

use sake_files::Links;
use kome::Instant;
use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{Kind, Path};
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::Class;
use sake_mac_core::appkit::views::{Asking, BrowserParts, Entry, Purpose, Request};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver, send};
use crate::calls::{Messaging, Service, Stop};
use crate::end;
use crate::flags;

/// 一度に読むディレクトリの大きさ。
const ROOM: usize = 1 << 16;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// パネル `this` を出し始める。
    pub(super) fn begin_modal(&mut self, messaging: &mut Messaging, this: u64) -> Result<(), Stop> {
        let mut filing = self.filing(messaging, this)?.clone();
        // (パネルを走らせている間に、もう一つ走らせる形は扱わない)
        if app(messaging)?.screen.browser.is_some() {
            return Err(argument());
        }
        filing.chosen.clear();
        self.filing(messaging, this)?.chosen.clear();
        let directory = match &filing.directory {
            Some(path) if self.files.stat(Path::here(path), Links::Follow).is_ok_and(|found| matches!(found.kind, Kind::Directory)) => path.clone(),
            // (指定が無いか、無い道なら、Documents)
            Some(_) | None => self.user_directory("Documents")?,
        };
        let naming = match filing.purpose {
            Purpose::Save => Some([self.owned(messaging, Class::TextField)?, self.owned(messaging, Class::TextField)?]),
            Purpose::Open => None,
        };
        let content = self.owned(messaging, Class::View)?;
        let buttons = [self.owned(messaging, Class::Button)?, self.owned(messaging, Class::Button)?, self.owned(messaging, Class::Button)?];
        app(messaging)?.screen.open_browser(BrowserParts { window: this, content, naming, buttons }, filing);
        self.enter(messaging, directory)
    }

    /// パネルの一覧を、ディレクトリ `directory` にする。
    fn enter(&mut self, messaging: &mut Messaging, directory: Vec<u8>) -> Result<(), Stop> {
        let how = flags::opening(0, 0).map_err(|_| argument())?;
        let fd = self.files.open(Path::here(&directory), how)?;
        let mut entries = Vec::new();
        loop {
            let listed = self.files.read_directory(fd, ROOM)?;
            if listed.entries.is_empty() {
                break;
            }
            for found in listed.entries {
                if matches!(&*found.name, b"." | b"..") {
                    continue;
                }
                let folder = match found.kind {
                    Kind::Directory => true,
                    Kind::Link => {
                        let full = [directory.as_slice(), b"/", &found.name].concat();
                        self.files.stat(Path::here(&full), Links::Follow).is_ok_and(|target| matches!(target.kind, Kind::Directory))
                    }
                    Kind::File | Kind::Device(_) | Kind::Fifo | Kind::Socket => false,
                };
                entries.push(Entry { name: found.name.into_vec(), directory: folder });
            }
        }
        self.files.close(fd)?;
        app(messaging)?.screen.list(directory, entries);
        Ok(())
    }

    /// 走っているパネルが次に送るものを決める。パネルが閉じれば、答えは RDX で RAX は 0。
    pub(super) fn next_modal(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        if self.returned(messaging, cpu, false)? {
            return Ok(());
        }
        loop {
            match app(messaging)?.screen.take_request() {
                Some(Request::Enter(directory)) => self.enter(messaging, directory)?,
                Some(Request::Ask) => {
                    let asking = Asking([self.owned(messaging, Class::TextField)?, self.owned(messaging, Class::Button)?, self.owned(messaging, Class::Button)?]);
                    app(messaging)?.screen.ask_replace(asking);
                }
                Some(Request::Done { response, chosen }) => {
                    let state = app(messaging)?;
                    let browser = state.screen.browser.as_ref().ok_or_else(receiver)?;
                    let this = browser.parts.window;
                    let name = state.screen.typed_name();
                    let removed = state.screen.dismiss_browser();
                    if let Some(filing) = state.filings.panels.get_mut(&this) {
                        (filing.name, filing.chosen) = (name, chosen);
                    }
                    for at in removed {
                        // (パネルの窓の番地は部品に含まれない)
                        messaging.objects.autorelease(at);
                    }
                    send(cpu, None);
                    cpu.set_reg(Reg::Rdx, response);
                    return Ok(());
                }
                None => {
                    if self.ring(messaging, cpu, true)? {
                        return Ok(());
                    }
                    let state = app(messaging)?;
                    if state.interactive {
                        return Err(Stop::Wait);
                    }
                    // (操作する呼ぶ側がいなければ、次に起きるのは共通のモードのタイマーだけ)
                    let until = state.timers.deadline_modal().ok_or_else(|| super::unhandled(end::Messaging::Events))?;
                    self.host.sleep_until(Instant::from_nanos(until));
                }
            }
        }
    }
}
