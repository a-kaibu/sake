//! 共有の色のパネル (`NSColorPanel`) とフォントのパネル (`NSFontPanel`) と、窓の地の色。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::fonts::{Channel, Face, Font, Srgb};
use sake_mac_core::appkit::library::{Class, Named, PanelMethod};
use sake_mac_core::appkit::views::{Opening, PanelParts, Rgb};
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Message, app, argument, receiver, yes};
use crate::calls::{Messaging, Service, Stop};

/// 窓の地の色。
#[derive(Clone, Debug, Default)]
pub(super) struct Painting {
    /// `windowBackgroundColor` のオブジェクト。
    window_color: Option<u64>,
    /// 地の色を決めた窓と、その色。
    pub(super) backgrounds: BTreeMap<u64, u64>,
    /// `NSFontManager` の持つ `selectedFont`。
    selected: Option<Font>,
    /// `changeFont:` を送っている間の、パネルで選んだフォント。`convertFont:` はこれを返し、戻ったら `selected` になる。
    picking: Option<Font>,
}

impl Painting {
    /// `changeFont:` が戻った。
    pub(super) const fn settle(&mut self) {
        if let Some(font) = self.picking.take() {
            self.selected = Some(font);
        }
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 色のパネルと窓の地の色のメソッド。
    pub(super) fn panel_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: PanelMethod) -> Result<u64, Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        Ok(match method {
            PanelMethod::Shared => {
                Self::panel_class(messaging, this)?;
                if app(messaging)?.screen.panel.is_none() {
                    self.open_panel(messaging)?;
                }
                app(messaging)?.screen.panel.ok_or_else(receiver)?.parts.window
            }
            PanelMethod::Exists => {
                Self::panel_class(messaging, this)?;
                u64::from(app(messaging)?.screen.panel.is_some())
            }
            PanelMethod::Color => app(messaging)?.screen.panel.filter(|panel| panel.parts.window == this).ok_or_else(receiver)?.color,
            PanelMethod::SetColor => {
                if !app(messaging)?.screen.is_panel(this) {
                    return Err(receiver());
                }
                // (相手を決めていないパネルは、`setColor:` で何も送らない)
                let rgb = Self::rgb(messaging, value)?;
                messaging.objects.retain(value);
                let state = app(messaging)?;
                state.screen.take_color(value);
                state.screen.paint(rgb);
                0
            }
            PanelMethod::Background => {
                Self::shown(messaging, this)?;
                let set = app(messaging)?.painting.backgrounds.get(&this).copied();
                if let Some(color) = set { color } else { self.window_color(messaging)? }
            }
            PanelMethod::SetBackground => {
                Self::shown(messaging, this)?;
                if !app(messaging)?.colors.contains_key(&value) {
                    return Err(argument());
                }
                messaging.objects.retain(value);
                app(messaging)?.painting.backgrounds.insert(this, value);
                0
            }
            PanelMethod::SetSelectedFont => {
                Self::manager_receiver(messaging, this)?;
                // (複数の選択は測っていない)
                if yes(cpu.reg(Reg::R10)) {
                    return Err(argument());
                }
                let font = Self::font_at(messaging, value)?;
                let state = app(messaging)?;
                (state.painting.selected, state.painting.picking) = (Some(font), None);
                state.screen.follow(font.face);
                0
            }
            PanelMethod::SelectedFont => {
                Self::manager_receiver(messaging, this)?;
                let selected = app(messaging)?.painting.selected;
                if let Some(font) = selected { self.font_object(messaging, font)? } else { 0 }
            }
            PanelMethod::ConvertFont => {
                Self::manager_receiver(messaging, this)?;
                Self::font_at(messaging, value)?;
                let picking = app(messaging)?.painting.picking;
                if let Some(font) = picking { self.font_object(messaging, font)? } else { value }
            }
            PanelMethod::OrderFontPanel => {
                Self::manager_receiver(messaging, this)?;
                if app(messaging)?.screen.chooser.is_none() {
                    self.open_chooser(messaging)?;
                }
                let state = app(messaging)?;
                let window = state.screen.chooser.ok_or_else(receiver)?.window;
                state.screen.show(window);
                0
            }
        })
    }

    fn manager_receiver(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        if at != app(messaging)?.page.manager {
            return Err(receiver());
        }
        Ok(())
    }

    /// 出ていないフォントのパネルを作り、決めてあるフォントを選んでおく。
    fn open_chooser(&mut self, messaging: &mut Messaging) -> Result<(), Stop> {
        let window = self.owned(messaging, Class::FontPanel)?;
        let content = self.owned(messaging, Class::View)?;
        let state = app(messaging)?;
        // (`NSWindowStyleMaskTitled | NSWindowStyleMaskClosable`)
        let selected = state.painting.selected;
        state.screen.open_chooser(Opening { window, content, style: 3 }, selected.map(|font| font.face));
        Ok(())
    }

    /// パネルで書体 `face` を選んだ: 大きさは `selectedFont` のままで、`changeFont:` を主な窓の応答の連なりに送る。
    pub(super) fn chose(&mut self, messaging: &mut Messaging, face: Face) -> Result<Option<Message>, Stop> {
        let state = app(messaging)?;
        // (フォントを決めないまま選ぶ形は測っていない)
        let size = state.painting.selected.ok_or_else(argument)?.size;
        state.painting.picking = Some(Font { face, size });
        let manager = state.page.manager;
        let selector = state.page.change_font;
        let Some(content) = state.screen.main_content() else {
            state.painting.settle();
            return Ok(None);
        };
        let message = self.chained(messaging, selector, content, manager)?;
        if message.is_none() {
            app(messaging)?.painting.settle();
        }
        Ok(message)
    }

    fn panel_class(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        if at != app(messaging)?.class(Class::ColorPanel)? {
            return Err(receiver());
        }
        Ok(())
    }

    /// 出ていない色のパネルを作る。
    fn open_panel(&mut self, messaging: &mut Messaging) -> Result<(), Stop> {
        let window = self.owned(messaging, Class::ColorPanel)?;
        let content = self.owned(messaging, Class::View)?;
        let mut channels = [[0; 2]; 3];
        for part in channels.iter_mut().flatten() {
            *part = self.owned(messaging, Class::TextField)?;
        }
        let caption = self.owned(messaging, Class::TextField)?;
        let hex = self.owned(messaging, Class::TextField)?;
        // (初めの色は灰色の色の空間の白で、成分は持たない)
        let color = self.owned(messaging, Class::Color)?;
        let state = app(messaging)?;
        state.colors.insert(color, None);
        state.screen.open_panel(PanelParts { window, content, channels, caption, hex }, color);
        Ok(())
    }

    fn window_color(&mut self, messaging: &mut Messaging) -> Result<u64, Stop> {
        if let Some(at) = app(messaging)?.painting.window_color {
            return Ok(at);
        }
        let at = self.owned(messaging, Class::Color)?;
        let state = app(messaging)?;
        state.colors.insert(at, None);
        state.painting.window_color = Some(at);
        Ok(at)
    }

    /// 色のオブジェクト `at` の、パネルの欄に出る値。
    fn rgb(messaging: &mut Messaging, at: u64) -> Result<Rgb, Stop> {
        let state = app(messaging)?;
        // (欄の初めの文字の色は、欄では黒)
        if state.text_color == Some(at) {
            return Ok(Rgb { red: 0, green: 0, blue: 0 });
        }
        // (明るい見た目の窓の地の色は、欄では白)
        if state.painting.window_color == Some(at) {
            return Ok(Rgb::WHITE);
        }
        let named = state.named_colors.iter().find_map(|(named, known)| (*known == at).then_some(*named));
        match named {
            Some(Named::Red) => return Ok(Rgb { red: 255, green: 0, blue: 0 }),
            Some(Named::Green) => return Ok(Rgb { red: 0, green: 255, blue: 0 }),
            Some(Named::Blue) => return Ok(Rgb { red: 0, green: 0, blue: 255 }),
            Some(Named::Yellow | Named::White | Named::Black) | None => {}
        }
        let color: Srgb = state.colors.get(&at).copied().flatten().ok_or_else(argument)?;
        let byte = |channel| color.byte(channel).ok_or_else(argument);
        Ok(Rgb { red: byte(Channel::Red)?, green: byte(Channel::Green)?, blue: byte(Channel::Blue)? })
    }

    /// パネルで `rgb` を選んだ: 色のオブジェクトを作ってパネルに持たせ、`changeColor:` を主な窓の応答の連なりに送る。
    pub(super) fn picked(&mut self, messaging: &mut Messaging, rgb: Rgb) -> Result<Option<Message>, Stop> {
        let color = self.owned(messaging, Class::Color)?;
        let part = |byte: u8| f64::from(byte) / 255.0;
        let srgb = Srgb::new([part(rgb.red), part(rgb.green), part(rgb.blue), 1.0]).ok_or_else(argument)?;
        let state = app(messaging)?;
        state.colors.insert(color, Some(srgb));
        let window = state.screen.panel.ok_or_else(receiver)?.parts.window;
        state.screen.take_color(color);
        let Some(content) = state.screen.main_content() else { return Ok(None) };
        let selector = state.page.change_color;
        self.chained(messaging, selector, content, window)
    }
}
