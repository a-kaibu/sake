//! 自前の libobjc のホストの呼び出し: ゲストの受け手とセレクタを読み、次に呼ぶ実装を R11 に置く。
//!
//! どのメソッドを呼ぶかと参照の数の判断は sake-mac-core の `objc`。

use kome::Instant;
use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::objc::{Runtime, Unrecognized};
use sake_mac_core::appkit::library::AppKit;
use sake_mac_core::foundation::library::Framework;
use sake_mac_core::objc::library::{Call, Library, Named};
use sake_mac_core::objc::objects::{Objects, Receiver};
use sake_mac_core::objc::returns;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_scene::Scene;
use sake_mac_core::appkit::views::Refused;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Outcome, Service, Stop, stamp};

mod app;
mod text;
use crate::end::{self, Case, End, Name, Signal, Unsupported};

/// セレクタの名前の長さの上限。
const LONGEST: usize = 1024;

/// 決まったセレクタの番地の在り処。
#[derive(Clone, Copy, Debug)]
enum Place {
    /// 実行ファイルが使うセレクタの欄。同じ名前は同じ番地にする。
    Slot(u64),
    /// libobjc のデータの中の名前。
    Literal(u64),
}

/// 一つのプロセスの Objective-C のランタイムの状態。
pub struct Messaging {
    runtime: Runtime,
    objects: Objects,
    selectors: BTreeMap<&'static [u8], Place>,
    /// すぐ戻る所と、RDI を返す所と、手放してから返す所。
    back: u64,
    kept: u64,
    released: u64,
    /// 戻り値を手渡しで受け取る関数の番地。
    receivers: [u64; 2],
    /// 自動解放せずに手渡している戻り値。
    handed: Option<u64>,
    /// `NSObject` のクラス。
    object: u64,
    /// 作った文字列の、番地から UTF-16。
    strings: BTreeMap<u64, Vec<u16>>,
    /// Foundation の `NSString` と定数の文字列のクラス。読み込まなければ `None`。
    text: Option<text::Classes>,
    /// AppKit のアプリ。読み込まなければ `None`。
    app: Option<app::App>,
    /// 自前のフレームワークのクラスとメタクラス。
    framework: Vec<u64>,
}

impl std::fmt::Debug for Messaging {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Messaging").field("objects", &self.objects).finish_non_exhaustive()
    }
}

impl Messaging {
    /// `runtime` のクラスを持ち、オブジェクトの無い状態。`used` は実行ファイルのセレクタの名前と欄。
    pub(crate) fn new(runtime: Runtime, used: Vec<(Vec<u8>, u64)>, library: &Library, foundation: Option<&Framework>, appkit: Option<&AppKit>) -> Messaging {
        let mut selectors = BTreeMap::new();
        let classes = foundation.iter().flat_map(|page| &page.classes).chain(appkit.iter().flat_map(|page| &page.classes));
        let framework = classes.flat_map(|class| [class.at, class.meta]).collect();
        for (named, at) in &library.selectors {
            let slot = used.iter().find(|(name, _)| name == named.name()).map(|(_, slot)| Place::Slot(*slot));
            selectors.insert(named.name(), slot.absent(Absent::NotFound, Place::Literal(*at)));
        }
        Messaging { runtime, objects: Objects::default(), selectors, back: library.back, kept: library.kept, released: library.released, receivers: library.receivers, handed: None, object: library.object, strings: BTreeMap::new(), text: foundation.map(text::Classes::new), app: appkit.map(app::App::new), framework }
    }
}

impl Messaging {
    /// 画面を操作する呼ぶ側がいることにする。
    pub(crate) const fn interact(&mut self) {
        if let Some(app) = &mut self.app {
            app.interact();
        }
    }

    /// 今の画面の木。
    pub(crate) fn scene(&self) -> Scene {
        self.app.as_ref().map(app::App::scene).absent_default(Absent::Omitted)
    }

    /// 次に鳴るタイマーの時刻。
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.app.as_ref()?.deadline().map(Instant::from_nanos)
    }

    /// 番号 `serial` の部品を押す。
    pub(crate) fn press(&mut self, serial: u32) -> Result<(), Refused> {
        self.app.as_mut().ok_or(Refused::NotPressable)?.press(serial)
    }

    /// 番号 `serial` の欄の中身を置き換える。
    pub(crate) fn set_value(&mut self, serial: u32, units: &[u16]) -> Result<(), Refused> {
        self.app.as_mut().ok_or(Refused::NotEditable)?.set_value(serial, units)
    }

    /// 入力先の欄に打つ。
    pub(crate) fn type_text(&mut self, units: &[u16]) -> Result<(), Refused> {
        self.app.as_mut().ok_or(Refused::NoFocus)?.type_text(units)
    }
}

const fn unhandled(messaging: end::Messaging) -> Stop {
    Stop::End(End::Unsupported(Unsupported::Messaging(messaging)))
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// libobjc のホストを呼ぶ関数 `number` を処理する。
    ///
    /// # 契約
    /// - 拒む: 知らない番号と、扱わない使い方は `Unsupported` @test(sake-mac::messaging an_unknown_selector_aborts)
    /// - 後: 受け手に無いセレクタは objc4 と同じ行を書いて SIGABRT @test(sake-mac::messaging an_unknown_selector_aborts)
    /// - 後: 呼び出しごとのレジスタ (`sake_mac_core::objc::library::Call`) @test(sake-mac::messaging messages_run_as_the_methods_say)
    pub(super) fn objc_call(&mut self, cpu: &mut Cpu, number: u32) -> Result<Outcome, End> {
        let unknown = End::Unsupported(Unsupported::Call(number));
        let call = Call::from_number(number).ok_or(unknown)?;
        // (状態を借りたまま他の状態を触るので、一度取り出す)
        let mut messaging = self.libc.messaging.take().ok_or(unknown)?;
        self.files.set_now(stamp(self.host.wall()));
        self.memory.settle(self.files)?;
        let answer = self.message(&mut messaging, cpu, call);
        self.libc.messaging = Some(messaging);
        let answer = self.memory.follow(self.files).map_err(Stop::from).and(answer);
        match answer {
            Ok(()) => Ok(Outcome::Continue),
            Err(Stop::Unmeasured(case)) => Err(End::Unsupported(Unsupported::Use(number, case))),
            Err(Stop::End(end)) => Err(end),
            Err(Stop::Errno(_)) => Err(End::Unsupported(Unsupported::Use(number, Case::Heap))),
            // (`run` が操作を待つ。何も変えていないので、操作の後に同じ呼び出しを行う)
            Err(Stop::Wait) => Ok(Outcome::Wait),
        }
    }

    /// `at` の 8 バイト。
    fn pointer(&mut self, at: u64) -> Result<u64, Stop> {
        let mut word = [0; 8];
        if self.memory.copy_in(self.files, at, &mut word)? < word.len() {
            return Err(unhandled(end::Messaging::Receiver));
        }
        Ok(u64::from_le_bytes(word))
    }

    /// 決まったセレクタの番地。
    fn selector(&mut self, messaging: &Messaging, named: Named) -> Result<u64, Stop> {
        match messaging.selectors.get(named.name()) {
            Some(Place::Slot(slot)) => self.pointer(*slot),
            Some(Place::Literal(at)) => Ok(*at),
            None => Err(Stop::End(crate::end::state("決まったセレクタが表に無い"))),
        }
    }

    /// `found` の実装。無ければ objc4 の `_objc_fatal` と同じく、標準エラーへ一行書いて SIGABRT で終わる (stdio に溜めた分は書かない)。
    fn found(&mut self, messaging: &Messaging, found: Option<u64>, sent: &Unrecognized<'_>) -> Result<u64, Stop> {
        if let Some(imp) = found {
            return Ok(imp);
        }
        if messaging.framework.contains(&sent.isa) {
            return Err(unhandled(end::Messaging::Framework(Name::new(sent.selector))));
        }
        let line = messaging.runtime.unrecognized(sent).ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        match self.emit(2, &line) {
            // (閉じた標準エラーへの失敗は、`_objc_fatal` も見ない)
            Ok(()) | Err(Stop::Errno(_)) => Err(Stop::End(End::Signaled(Signal::Abort))),
            Err(stop) => Err(stop),
        }
    }

    /// このプロセスが `isa` を持つ `receiver` へ `selector` を送った記録。
    const fn sent<'a>(&self, isa: u64, receiver: u64, selector: &'a [u8]) -> Unrecognized<'a> {
        Unrecognized { process: self.files.process().0, isa, receiver, selector }
    }

    /// 呼び出し元が戻り値を手渡しで受け取るか (objc4 の `callerAcceptsOptimizedReturn`)。`back` は呼び出し元へ戻る番地。
    fn accepts(&mut self, messaging: &Messaging, back: u64) -> Result<bool, Stop> {
        let mut code = [0; 9];
        let read = self.memory.copy_in(self.files, back, &mut code)?;
        let Some(call) = code.get(..read).and_then(|code| returns::receiving(code, back)) else { return Ok(false) };
        let at = match call {
            returns::Receiving::Through(slot) => Some(slot),
            returns::Receiving::Call(stub) => {
                let mut code = [0; 6];
                let read = self.memory.copy_in(self.files, stub, &mut code)?;
                code.get(..read).and_then(|code| returns::jump(code, stub))
            }
        };
        let Some(slot) = at else { return Ok(false) };
        Ok(messaging.receivers.contains(&self.pointer(slot)?))
    }

    /// 受け手 `first` へ決まったセレクタを送るように、RSI と R11 を置く。
    fn send_named(&mut self, messaging: &Messaging, cpu: &mut Cpu, named: Named) -> Result<(), Stop> {
        let receiver = cpu.reg(Reg::Rdi);
        let isa = self.pointer(receiver)?;
        let imp = self.found(messaging, messaging.runtime.lookup(isa, named.name()), &self.sent(isa, receiver, named.name()))?;
        let selector = self.selector(messaging, named)?;
        cpu.set_reg(Reg::Rsi, selector);
        cpu.set_reg(Reg::R11, imp);
        Ok(())
    }

    fn message(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, call: Call) -> Result<(), Stop> {
        let first = cpu.reg(Reg::Rdi);
        match call {
            Call::Send => {
                let isa = self.pointer(first)?;
                let selector = self.string(cpu.reg(Reg::Rsi), LONGEST)?;
                let imp = self.found(messaging, messaging.runtime.lookup(isa, &selector), &self.sent(isa, first, &selector))?;
                cpu.set_reg(Reg::R11, imp);
            }
            Call::SendSuper => {
                let receiver = self.pointer(first)?;
                let current = self.pointer(first.wrapping_add(8))?;
                // (0 の受け手への `super` は、翻訳されたプログラムには現れない)
                if receiver == 0 {
                    return Err(unhandled(end::Messaging::Receiver));
                }
                let selector = self.string(cpu.reg(Reg::Rsi), LONGEST)?;
                let isa = self.pointer(receiver)?;
                let imp = self.found(messaging, messaging.runtime.lookup_super(current, &selector), &self.sent(isa, receiver, &selector))?;
                cpu.set_reg(Reg::Rdi, receiver);
                cpu.set_reg(Reg::R11, imp);
            }
            Call::SendNamed(named) => self.send_named(messaging, cpu, named)?,
            Call::ReturnAutoreleased => {
                // (送る形の関数が RAX と RCX を積んでいるので、戻り先はその上)
                let back = self.pointer(cpu.reg(Reg::Rsp).wrapping_add(16))?;
                if self.accepts(messaging, back)? {
                    messaging.handed = Some(first);
                    cpu.set_reg(Reg::R11, messaging.kept);
                } else {
                    self.send_named(messaging, cpu, Named::Autorelease)?;
                }
            }
            Call::RetainReturned => {
                if messaging.handed.take() == Some(first) {
                    cpu.set_reg(Reg::R11, messaging.kept);
                } else {
                    self.send_named(messaging, cpu, Named::Retain)?;
                }
            }
            Call::ClaimReturned => {
                let next = if messaging.handed.take() == Some(first) { messaging.released } else { messaging.kept };
                cpu.set_reg(Reg::R11, next);
            }
            Call::Allocate => {
                let size = messaging.runtime.instance_size(first).ok_or_else(|| unhandled(end::Messaging::Receiver))?;
                let size = u64::from(size.max(8));
                let at = self.allocate(size)?;
                if at != 0 {
                    self.clear(at, size)?;
                    self.give(at, &first.to_le_bytes())?;
                    messaging.objects.create(at);
                }
                cpu.set_reg(Reg::Rax, at);
            }
            Call::ClassOf => {
                let class = if messaging.runtime.is_class(first) { Some(first) } else { messaging.runtime.class_of(self.pointer(first)?) };
                cpu.set_reg(Reg::Rax, class.ok_or_else(|| unhandled(end::Messaging::Receiver))?);
            }
            Call::Retain => {
                messaging.objects.retain(first);
                cpu.set_reg(Reg::Rax, first);
            }
            Call::Release => {
                let isa = self.pointer(first)?;
                let next = if messaging.objects.release(Receiver { at: first, class: isa }) {
                    let dealloc = Named::Dealloc;
                    let imp = self.found(messaging, messaging.runtime.lookup(isa, dealloc.name()), &self.sent(isa, first, dealloc.name()))?;
                    let selector = self.selector(messaging, dealloc)?;
                    cpu.set_reg(Reg::Rsi, selector);
                    imp
                } else {
                    messaging.back
                };
                cpu.set_reg(Reg::R11, next);
            }
            Call::Autorelease => {
                messaging.objects.autorelease(first);
                cpu.set_reg(Reg::Rax, first);
            }
            Call::NextDestructor => {
                let runtime = &messaging.runtime;
                let destruct = Named::Destruct;
                let found = messaging.objects.destructor(first, |from| runtime.declared(from, destruct.name()));
                if found.is_some() {
                    let selector = self.selector(messaging, destruct)?;
                    cpu.set_reg(Reg::Rsi, selector);
                }
                cpu.set_reg(Reg::Rax, found.absent(Absent::NotFound, 0));
            }
            Call::Text(method) => self.text_call(messaging, cpu, method)?,
            Call::App(method) => self.app_call(messaging, cpu, method)?,
            Call::Free => {
                messaging.strings.remove(&first);
                if let Some(app) = &mut messaging.app {
                    app.forget(first)?;
                }
                if messaging.objects.free(first) && !self.libc.heap.release(first) {
                    return Err(Stop::End(crate::end::state("オブジェクトのメモリが確保の帳簿に無い")));
                }
            }
            Call::PoolPush => cpu.set_reg(Reg::Rax, messaging.objects.push()),
            Call::PoolNext => cpu.set_reg(Reg::Rax, messaging.objects.pop(first).absent(Absent::Empty, 0)),
        }
        Ok(())
    }
}
