//! 読んでいる nib を一つずつ進める: 自分の物を作り、窓とメニューを置き、接続して、`awakeFromNib` を送り、見える窓を出す。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::Class;
use sake_mac_core::appkit::nib::{self, Need};
use sake_mac_core::appkit::views::{Action, Target};
use sake_nib::{Connection, Item, Reference};
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::super::{Message, app, argument, receiver, send};
use super::{Loading, Step};
use crate::calls::{Messaging, Service, Stop};

/// outlet の両端の番地。
#[derive(Clone, Copy)]
struct Ends {
    source: u64,
    destination: u64,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 次に送るものを決める。無くなれば、RDX の答え (BOOL) を置いて RAX を 0 にする。
    pub(in crate::calls::messaging::app) fn next_loading(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        let answered = cpu.reg(Reg::Rdx);
        let Some(mut loading) = app(messaging)?.loading.pop().ok_or_else(receiver)? else {
            cpu.set_reg(Reg::Rdx, 0);
            send(cpu, None);
            return Ok(());
        };
        while let Some(step) = loading.steps.pop_front() {
            if let Some(message) = self.step(messaging, &mut loading, step, answered)? {
                app(messaging)?.loading.push(Some(loading));
                send(cpu, Some(message));
                return Ok(());
            }
        }
        self.finish(messaging, &loading)?;
        cpu.set_reg(Reg::Rdx, 1);
        send(cpu, None);
        Ok(())
    }

    /// 一つ進め、送るものがあれば返す。`answered` は直前に送ったものの答え。
    fn step(&mut self, messaging: &mut Messaging, loading: &mut Loading, step: Step, answered: u64) -> Result<Option<Message>, Stop> {
        match step {
            Step::Alloc { class } => {
                let selector = self.selector_named(messaging, b"alloc")?;
                Ok(Some(app(messaging)?.message(class, selector, 0)))
            }
            Step::Init => {
                let selector = self.selector_named(messaging, b"init")?;
                Ok(Some(app(messaging)?.message(answered, selector, 0)))
            }
            Step::Keep { id } => {
                if answered == 0 {
                    return Err(receiver());
                }
                if !loading.keeping {
                    messaging.objects.autorelease(answered);
                }
                loading.placed.0.insert(id.0, answered);
                Ok(None)
            }
            Step::Build => {
                self.build(messaging, loading)?;
                Ok(None)
            }
            Step::Connect(connection) => self.joined(messaging, loading, connection),
            Step::Awake => self.awake(messaging, loading),
        }
    }

    /// 窓・部品・メニュー・項目のオブジェクトを作り、画面に置く。
    fn build(&mut self, messaging: &mut Messaging, loading: &mut Loading) -> Result<(), Stop> {
        for item in &loading.interface.items {
            // (下のクラスの窓は、作り方を測っていない)
            if matches!(item, Item::Window(window) if window.class != "NSWindow") {
                return Err(argument());
            }
        }
        for (id, need) in nib::needs(&loading.interface) {
            let class = match need {
                Need::Window => Class::Window,
                Need::View => Class::View,
                Need::Button => Class::Button,
                Need::Field => Class::TextField,
                Need::Menu => Class::Menu,
                Need::Item => Class::MenuItem,
            };
            let at = self.owned(messaging, class)?;
            loading.placed.0.insert(id.0, at);
        }
        app(messaging)?.screen.load(&loading.interface, &loading.placed).map_err(|_| argument())
    }

    /// 番号 `id` の物の番地。持ち主が nil なら `None`。
    fn object(loading: &Loading, id: Reference) -> Result<Option<u64>, Stop> {
        match loading.placed.0.get(&id.0) {
            Some(at) => Ok(Some(*at)),
            None if id == loading.interface.owner => Ok(None),
            None => Err(receiver()),
        }
    }

    /// 一つの接続。送るものがあれば返す。
    fn joined(&mut self, messaging: &mut Messaging, loading: &Loading, connection: Connection) -> Result<Option<Message>, Stop> {
        match connection {
            Connection::Outlet { source, destination, name } => {
                let (Some(source), Some(destination)) = (Self::object(loading, source)?, Self::object(loading, destination)?) else { return Ok(None) };
                self.outlet(messaging, Ends { source, destination }, &name)
            }
            Connection::Action { control, target, action } => {
                let Some(control) = Self::object(loading, control)? else { return Ok(None) };
                let target = match target {
                    Some(target) => Self::object(loading, target)?,
                    None => None,
                };
                let selector = self.selector_named(messaging, action.as_bytes())?;
                // (相手の無い動作は 0 にする。最初の応答者を辿る)
                let target = target.absent(Absent::Omitted, 0);
                if !app(messaging)?.screen.connect(control, Target(target), Action(selector)) {
                    return Err(receiver());
                }
                Ok(None)
            }
        }
    }

    /// outlet は `set名前:` を受ければ送り、受けなければ同じ名前のインスタンス変数に入れる。
    fn outlet(&mut self, messaging: &mut Messaging, ends: Ends, name: &str) -> Result<Option<Message>, Stop> {
        let Ends { source, destination } = ends;
        let isa = self.pointer(source)?;
        let mut letters = name.chars();
        let first = letters.next().ok_or_else(argument)?;
        let setter = format!("set{}{}:", first.to_ascii_uppercase(), letters.as_str());
        if messaging.runtime.lookup(isa, setter.as_bytes()).is_some() {
            let selector = self.selector_named(messaging, setter.as_bytes())?;
            return Ok(Some(app(messaging)?.message(source, selector, destination)));
        }
        // (受ける物も変数も無い outlet は、測っていない)
        let offset = messaging.runtime.ivar(isa, name.as_bytes()).ok_or_else(argument)?;
        messaging.objects.retain(destination);
        self.give(source.wrapping_add(u64::from(offset)), &destination.to_le_bytes())?;
        Ok(None)
    }

    /// nib の物と持ち主のうち、`awakeFromNib` を受けるものに送る。二つ以上が受けるときの順は測っていない。
    fn awake(&mut self, messaging: &mut Messaging, loading: &Loading) -> Result<Option<Message>, Stop> {
        let mut receivers = Vec::new();
        for &at in loading.placed.0.values() {
            let isa = self.pointer(at)?;
            if messaging.runtime.lookup(isa, b"awakeFromNib").is_some() && !receivers.contains(&at) {
                receivers.push(at);
            }
        }
        match receivers.as_slice() {
            [] => Ok(None),
            &[at] => {
                let selector = self.selector_named(messaging, b"awakeFromNib")?;
                Ok(Some(app(messaging)?.message(at, selector, 0)))
            }
            _ => Err(argument()),
        }
    }

    /// 見える窓を出し、一番上の物の配列を書く。
    fn finish(&mut self, messaging: &mut Messaging, loading: &Loading) -> Result<(), Stop> {
        let mut top = Vec::new();
        if let Some(id) = loading.interface.application {
            top.extend(Self::object(loading, id)?);
        }
        for item in &loading.interface.items {
            let id = match item {
                Item::Window(window) => window.id,
                Item::Menu(menu) => menu.id,
                Item::Custom { id, .. } => *id,
            };
            top.extend(Self::object(loading, id)?);
            if let Item::Window(window) = item
                && window.visible
                && let Some(at) = Self::object(loading, id)?
            {
                app(messaging)?.screen.order_front(at);
            }
        }
        if loading.out != 0 {
            let array = self.array(messaging, top)?;
            self.give(loading.out, &array.to_le_bytes())?;
        }
        Ok(())
    }
}
