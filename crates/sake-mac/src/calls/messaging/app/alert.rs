//! `NSAlert` と、窓のシートの答えのブロック。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::blocks::{COPY, DESCRIPTOR, DISPOSE, FLAGS, Flags, INVOKE, SIZE};
use sake_mac_core::appkit::library::{AlertMethod, Class};
use sake_mac_core::appkit::views::{Alert, Answer, Attaching, DEFAULT_TITLE, Kind, Look, Toggle, Wiring};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Message, app, argument, receiver, send};
use crate::calls::{Messaging, Service, Stop};

/// 呼んでいる答えのブロックと、そのシートの窓。
#[derive(Clone, Copy, Debug)]
pub(super) struct Answering {
    pub(super) window: u64,
    pub(super) block: u64,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSAlert` のメソッド。
    pub(super) fn alert_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: AlertMethod) -> Result<(), Stop> {
        let (this, value, fourth) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let isa = self.pointer(this)?;
        let state = app(messaging)?;
        if isa != state.class(Class::Alert)? {
            return Err(receiver());
        }
        let alert = state.alerts.entry(this).or_default().clone();
        let answer = match method {
            AlertMethod::SetMessage => {
                let message = self.units(messaging, value)?;
                Self::alert(messaging, this)?.message = message;
                0
            }
            AlertMethod::SetInformative => {
                let informative = self.units(messaging, value)?;
                Self::alert(messaging, this)?.informative = informative;
                0
            }
            AlertMethod::Message => self.made(messaging, alert.message)?,
            AlertMethod::Informative => self.made(messaging, alert.informative)?,
            AlertMethod::SetStyle => {
                // (`NSAlertStyle` は三つ)
                if value > 2 {
                    return Err(argument());
                }
                Self::alert(messaging, this)?.style = value;
                0
            }
            AlertMethod::Style => alert.style,
            AlertMethod::AddButton => {
                // (出した後に足す形は測っていない)
                if alert.shown {
                    return Err(argument());
                }
                let title = self.units(messaging, value)?;
                let button = self.alert_button(messaging, title)?;
                Self::alert(messaging, this)?.buttons.push(button);
                button
            }
            // (取り込みのあるブロックは、写す関数を呼んで戻る)
            AlertMethod::Begin => {
                let copy = self.begin_sheet(messaging, this, value, fourth)?;
                send(cpu, copy);
                return Ok(());
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `NSAlert` のオブジェクト `at` の状態。
    fn alert(messaging: &mut Messaging, at: u64) -> Result<&mut Alert, Stop> {
        app(messaging)?.alerts.get_mut(&at).ok_or_else(receiver)
    }

    /// シートに持たせる部品を作る。アラートが持つので、自動解放しない。
    pub(super) fn owned(&mut self, messaging: &mut Messaging, class: Class) -> Result<u64, Stop> {
        let at = self.instance(messaging, class)?;
        messaging.objects.retain(at);
        Ok(at)
    }

    /// 題が `title` のシートのボタン。
    fn alert_button(&mut self, messaging: &mut Messaging, title: Vec<u16>) -> Result<u64, Stop> {
        let button = self.owned(messaging, Class::Button)?;
        app(messaging)?.screen.place(button, Kind::Button { title, wiring: Wiring::default(), bezel: 0, toggle: Toggle::Two(false), look: Look::Push });
        Ok(button)
    }

    /// `this` を窓 `window` のシートにする。`handler` は答えを渡すブロック。返すのは、写したブロックの写す関数の呼び出し。
    fn begin_sheet(&mut self, messaging: &mut Messaging, this: u64, window: u64, handler: u64) -> Result<Option<Message>, Stop> {
        let alert = Self::alert(messaging, this)?.clone();
        // (出ていない窓、もうシートのある窓、同じアラートをもう一度出す形は測っていない)
        let state = app(messaging)?;
        if alert.shown || state.screen.sheets.contains_key(&window) || !state.screen.windows.get(&window).is_some_and(|window| window.visible) {
            return Err(argument());
        }
        let answers = if alert.buttons.is_empty() {
            let button = self.alert_button(messaging, DEFAULT_TITLE.encode_utf16().collect())?;
            vec![Answer { button, code: 0 }]
        } else {
            alert.answers()
        };
        let content = self.owned(messaging, Class::View)?;
        let texts = vec![(self.owned(messaging, Class::TextField)?, alert.message), (self.owned(messaging, Class::TextField)?, alert.informative)];
        let (handler, copy) = self.keep_block(handler)?;
        if !app(messaging)?.screen.attach(Attaching { window, content, texts, answers, handler }) {
            return Err(argument());
        }
        Self::alert(messaging, this)?.shown = true;
        Ok(copy)
    }

    /// シートのボタンが押された。ブロックがあれば呼ぶものを返し (シートはブロックが戻ってから外す)、無ければ外す。
    pub(super) fn answer_sheet(&mut self, messaging: &mut Messaging, window: u64, code: u64) -> Result<Option<Message>, Stop> {
        // (同じシートに二度目の答えが溜まっていた)
        let Some(handler) = app(messaging)?.screen.sheets.get(&window).map(|sheet| sheet.handler) else { return Ok(None) };
        if handler == 0 {
            Self::end_sheet(messaging, window)?;
            return Ok(None);
        }
        let function = self.pointer(handler.wrapping_add(INVOKE))?;
        app(messaging)?.answering = Some(Answering { window, block: handler });
        // (ブロックの本体の引数は、ブロックと答え)
        Ok(Some(Message { function, receiver: handler, selector: code, argument: 0 }))
    }

    /// ブロック `block` を持ち続ける形にする。スタックのブロックはヒープへ写し、写す関数があれば呼ぶものも返す。
    fn keep_block(&mut self, block: u64) -> Result<(u64, Option<Message>), Stop> {
        if block == 0 || !self.block_flags(block)?.copied() {
            return Ok((block, None));
        }
        let flags = self.block_flags(block)?;
        let description = self.pointer(block.wrapping_add(DESCRIPTOR))?;
        let size = self.pointer(description.wrapping_add(SIZE))?;
        let held = self.allocate(size)?;
        let bytes = self.bytes(block, usize::try_from(size).map_err(|_| argument())?)?;
        if self.memory.copy_out(self.files, held, &bytes)? < bytes.len() {
            return Err(receiver());
        }
        if !flags.helpers() {
            return Ok((held, None));
        }
        let function = self.pointer(description.wrapping_add(COPY))?;
        Ok((held, Some(Message { function, receiver: held, selector: block, argument: 0 })))
    }

    /// 呼び終えたブロック `block` の後始末。写したものなら、片付ける関数の呼び出しを返すか、そのまま返す。
    pub(super) fn drop_block(&mut self, messaging: &mut Messaging, block: u64) -> Result<Option<Message>, Stop> {
        let flags = self.block_flags(block)?;
        if !flags.copied() {
            return Ok(None);
        }
        if !flags.helpers() {
            self.libc.heap.release(block);
            return Ok(None);
        }
        let description = self.pointer(block.wrapping_add(DESCRIPTOR))?;
        let function = self.pointer(description.wrapping_add(DISPOSE))?;
        app(messaging)?.dropping = Some(block);
        Ok(Some(Message { function, receiver: block, selector: 0, argument: 0 }))
    }

    fn block_flags(&mut self, block: u64) -> Result<Flags, Stop> {
        // (旗は下の 32 ビット)
        let [a, b, c, d, ..] = self.pointer(block.wrapping_add(FLAGS))?.to_le_bytes();
        Ok(Flags(u32::from_le_bytes([a, b, c, d])))
    }

    /// `window` のシートを外し、その部品を手放す。
    pub(super) fn end_sheet(messaging: &mut Messaging, window: u64) -> Result<(), Stop> {
        let Some((_, removed)) = app(messaging)?.screen.dismiss(window) else { return Ok(()) };
        for at in removed {
            messaging.objects.autorelease(at);
        }
        Ok(())
    }
}
