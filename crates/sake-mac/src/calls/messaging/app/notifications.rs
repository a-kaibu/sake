//! `NSNotificationCenter` と `NSNotification`。配る先は `postNotificationName:object:` を受けた時に決め、順に送る。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::Notice;
use sake_mac_core::appkit::library::{CenterMethod, Class, NoteMethod};
use sake_mac_core::appkit::notifications::{Center, Posting, Registration, observable};
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::super::unhandled;
use super::{Message, app, argument, receiver, send};
use crate::end;
use crate::calls::{Messaging, Service, Stop};

/// 一つの `NSNotification` の持ち物。
#[derive(Clone, Copy, Debug)]
struct Note {
    name: u64,
    object: u64,
}

/// 通知の状態。
#[derive(Clone, Debug, Default)]
pub(super) struct Notifying {
    /// `defaultCenter` のオブジェクト。
    shared: Option<u64>,
    center: Center,
    notes: BTreeMap<u64, Note>,
    /// 配っている知らせごとの、まだ送っていないメッセージ。配る中でまた送れるので積む。
    posting: Vec<Vec<Message>>,
}

impl Notifying {
    /// 解放するオブジェクト `at` の登録と持ち物を捨てる (観察者は持たれないので、片付くと外れる)。
    pub(super) fn forget(&mut self, at: u64) {
        self.center.remove(at);
        self.notes.remove(&at);
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSNotificationCenter` のメソッド。
    pub(super) fn center_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: CenterMethod) -> Result<(), Stop> {
        let (this, value, fourth) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        if method == CenterMethod::Default {
            let shared = self.default_center(messaging, this)?;
            cpu.set_reg(Reg::Rax, shared);
            return Ok(());
        }
        if app(messaging)?.notifying.shared != Some(this) {
            return Err(receiver());
        }
        match method {
            CenterMethod::Add => {
                // (名前の無い登録は測っていない)
                let (name, object) = (cpu.reg(Reg::R8), cpu.reg(Reg::R9));
                if name == 0 {
                    return Err(argument());
                }
                let name = self.units(messaging, name)?;
                if !observable(&name) {
                    return Err(argument());
                }
                app(messaging)?.notifying.center.add(Registration { observer: value, selector: fourth, name, object });
            }
            CenterMethod::Remove => app(messaging)?.notifying.center.remove(value),
            CenterMethod::Post => self.post(messaging, Note { name: value, object: fourth })?,
            CenterMethod::Default => {}
        }
        Ok(())
    }

    fn default_center(&mut self, messaging: &mut Messaging, class: u64) -> Result<u64, Stop> {
        if class != app(messaging)?.class(Class::NotificationCenter)? {
            return Err(receiver());
        }
        if let Some(shared) = app(messaging)?.notifying.shared {
            return Ok(shared);
        }
        let shared = self.owned(messaging, Class::NotificationCenter)?;
        app(messaging)?.notifying.shared = Some(shared);
        Ok(shared)
    }

    /// `note` を受ける観察者へのメッセージを積む。
    fn post(&mut self, messaging: &mut Messaging, note: Note) -> Result<(), Stop> {
        let name = self.units(messaging, note.name)?;
        let receivers = app(messaging)?.notifying.center.receivers(Posting { name: &name, object: note.object });
        let mut messages = Vec::new();
        if !receivers.is_empty() {
            let made = self.instance(messaging, Class::Notification)?;
            let state = app(messaging)?;
            state.notifying.notes.insert(made, note);
            // (取り出すのは後ろから)
            for (observer, selector) in receivers.into_iter().rev() {
                messages.push(state.message(observer, selector, made));
            }
        }
        app(messaging)?.notifying.posting.push(messages);
        Ok(())
    }

    /// 起動と終了の知らせ `notice` をデリゲートに渡す `NSNotification`。名前は macOS のもので、送り元は `NSApp`。
    ///
    /// # 契約
    /// - 拒む: 同じ名前を通知センターで受ける観察者がいれば `Unsupported` (デリゲートとの順を測っていない)
    ///   @test(sake-mac::messaging nib::a_bundled_application_starts_as_on_macos)
    pub(super) fn lifecycle_note(&mut self, messaging: &mut Messaging, notice: Notice) -> Result<u64, Stop> {
        let name: &[u8] = match notice {
            Notice::WillFinishLaunching => b"NSApplicationWillFinishLaunchingNotification",
            Notice::DidFinishLaunching => b"NSApplicationDidFinishLaunchingNotification",
            Notice::WillTerminate => b"NSApplicationWillTerminateNotification",
            // (`NSNotification` を渡さない知らせ)
            Notice::AskAfterLastWindow | Notice::Terminate => return Err(argument()),
        };
        let units: Vec<u16> = name.iter().copied().map(u16::from).collect();
        let object = app(messaging)?.page.shared;
        if !app(messaging)?.notifying.center.receivers(Posting { name: &units, object }).is_empty() {
            return Err(unhandled(end::Messaging::Framework(end::Name::new(name))));
        }
        let name = self.made(messaging, units)?;
        let made = self.instance(messaging, Class::Notification)?;
        app(messaging)?.notifying.notes.insert(made, Note { name, object });
        Ok(made)
    }

    /// 次の配り先へのメッセージ。
    pub(super) fn next_posted(messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        let posting = &mut app(messaging)?.notifying.posting;
        let message = posting.last_mut().ok_or_else(receiver)?.pop();
        if message.is_none() {
            posting.pop();
        }
        send(cpu, message);
        Ok(())
    }

    /// `NSNotification` のメソッド。
    pub(super) fn note_call(messaging: &mut Messaging, cpu: &mut Cpu, method: NoteMethod) -> Result<(), Stop> {
        let this = cpu.reg(Reg::Rdi);
        let note = app(messaging)?.notifying.notes.get(&this).copied().ok_or_else(receiver)?;
        let answer = match method {
            NoteMethod::Name => note.name,
            NoteMethod::Object => note.object,
            NoteMethod::UserInfo => 0,
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }
}
