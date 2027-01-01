//! AppKit のメソッドの番号から、クラスごとの呼び出しへの振り分け。

use sake_core::host::{Clock, Console};
use sake_mac_core::appkit::library::{Array, Class, Factory, Method, Range, Sending, ColorMethod, FontMethod};
use sake_mac_core::appkit::views::{Action, Caret, Click, Ink, Kind, Sends, Style, Target};
use sake_x64::{Cpu, Reg};
use super::super::Messaging;
use crate::calls::{Service, Stop, xmm};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_num::len64;
use sake_process::input::Input;
use super::{yes, receiver, argument, send, Number, Next, app};
use super::application::application;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行う。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方と、来ることの無いイベントを待つ `run` は `Unsupported` @test(sake-mac::messaging an_application_waiting_for_events_stops)
    /// - 後: macOS と同じ答えと知らせの順 @test(sake-mac::messaging a_window_with_a_button_answers_as_on_macos)
    pub(in super::super) fn app_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Method) -> Result<(), Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            Method::Application(method) => application(app(messaging)?, this, method, value)?,
            Method::Sending(Sending::PerformClick) => {
                // (コードが押したシートのボタンがブロックを呼ぶ形は、呼ぶ所が違う。扱わない)
                if app(messaging)?.screen.answering(this).is_some() {
                    return Err(argument());
                }
                let message = match app(messaging)?.screen.click(this) {
                    Click::Sends(Sends::To(Target(target), Action(action))) => Some(app(messaging)?.message(target, action, this)),
                    Click::Sends(Sends::Nothing) => None,
                    // (相手の無い動作が辿る応答の連なりは測っていない)
                    Click::Sends(Sends::Chain) | Click::Mixed => return Err(argument()),
                    Click::NotButton => return Err(receiver()),
                };
                send(cpu, message);
                return Ok(());
            }
            Method::Sending(Sending::PerformItem) => return self.perform_item(messaging, cpu),
            Method::Sending(Sending::Run) => return self.next_message(messaging, cpu, Next::Run),
            Method::Sending(Sending::Terminate) => return self.next_message(messaging, cpu, Next::Terminate),
            Method::Sending(Sending::FinishLaunching) => return self.next_message(messaging, cpu, Next::Launch),
            Method::Sending(Sending::PerformClose) => return self.ask_close(messaging, cpu),
            Method::Sending(Sending::ShouldClose) => {
                // (BOOL は下の 8 ビット)
                if yes(value) {
                    Self::close(messaging, this)?;
                }
                0
            }
            Method::Font(FontMethod::Size) => {
                let font = Self::font_at(messaging, this)?;
                return xmm::set_double(cpu, font.size.bits()).ok_or_else(argument);
            }
            Method::Color(ColorMethod::Component(channel)) => {
                let color = app(messaging)?.colors.get(&this).copied().ok_or_else(receiver)?.ok_or_else(receiver)?;
                return xmm::set_double(cpu, color.bits(channel)).ok_or_else(argument);
            }
            Method::Font(method) => self.font_call(messaging, cpu, method)?,
            Method::Alert(method) => return self.alert_call(messaging, cpu, method),
            Method::Tab(method) => return self.tab_call(messaging, cpu, method),
            Method::Combo(method) => return self.combo_call(messaging, cpu, method),
            Method::Decor(method) => self.decor_call(messaging, cpu, method)?,
            Method::Timer(method) => return self.timer_call(messaging, cpu, method),
            Method::Events(method) => return self.event_call(messaging, cpu, method),
            Method::Date(method) => return self.date_call(messaging, cpu, method),
            Method::Panel(method) => self.panel_call(messaging, cpu, method)?,
            Method::Files(method) => return self.files_call(messaging, cpu, method),
            Method::Sending(Sending::Modal) => return self.next_modal(messaging, cpu),
            Method::Nib(method) => return self.nib_call(messaging, cpu, method),
            Method::Sending(Sending::Nib) => return self.next_loading(messaging, cpu),
            Method::Sending(Sending::Await) => return self.await_event(messaging, cpu),
            Method::Sending(Sending::SendEvent) => return self.send_event(messaging, cpu),
            Method::Center(method) => return self.center_call(messaging, cpu, method),
            Method::Note(method) => return Self::note_call(messaging, cpu, method),
            Method::Sending(Sending::Post) => return Self::next_posted(messaging, cpu),
            Method::Range(Range::Value) => return Self::range_number(messaging, cpu, Number::Value),
            Method::Range(Range::Low) => return Self::range_number(messaging, cpu, Number::Low),
            Method::Range(Range::High) => return Self::range_number(messaging, cpu, Number::High),
            Method::Range(method) => Self::range(messaging, cpu, method)?,
            Method::Manager(method) => self.manager(messaging, cpu, method)?,
            Method::Color(ColorMethod::Srgb) => self.srgb(messaging, cpu)?,
            Method::Window(method) => self.window(messaging, cpu, method)?,
            Method::Text(method) => self.text_view_call(messaging, cpu, method)?,
            Method::View(method) => self.view(messaging, this, method, value)?,
            Method::Menu(method) => return self.menu_call(messaging, cpu, method),
            Method::Screen(method) => return self.screen_call(messaging, cpu, method),
            Method::Array(method) => {
                let array = app(messaging)?.arrays.get(&this).ok_or_else(receiver)?;
                match method {
                    Array::Count => len64(array.len()),
                    Array::ObjectAt => {
                        let found = usize::try_from(value).ok().and_then(|index| array.get(index));
                        found.copied().ok_or_else(argument)?
                    }
                }
            }
            Method::Factory(Factory::Button) => self.button(messaging, cpu)?,
            Method::Factory(Factory::Label) => {
                if this != app(messaging)?.class(Class::TextField)? {
                    return Err(receiver());
                }
                let value = self.units(messaging, value)?;
                let at = self.instance(messaging, Class::TextField)?;
                app(messaging)?.screen.place(at, Kind::Field { value, caret: Caret::End, style: Style::LABEL, ink: Ink::default() });
                at
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }
}
