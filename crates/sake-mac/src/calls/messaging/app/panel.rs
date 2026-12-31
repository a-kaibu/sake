//! 共有の色のパネル (`NSColorPanel`) と、窓の地の色。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::fonts::{Channel, Srgb};
use sake_mac_core::appkit::library::{Class, Named, PanelMethod};
use sake_mac_core::appkit::views::{PanelParts, Rgb};
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Message, app, argument, receiver};
use crate::calls::{Messaging, Service, Stop};

/// 窓の地の色。
#[derive(Debug, Default)]
pub(super) struct Painting {
    /// `windowBackgroundColor` のオブジェクト。
    window_color: Option<u64>,
    /// 地の色を決めた窓と、その色。
    pub(super) backgrounds: BTreeMap<u64, u64>,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 色のパネルと窓の地の色のメソッド。
    pub(super) fn panel_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: PanelMethod) -> Result<u64, Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        Ok(match method {
            PanelMethod::Shared => {
                Self::panel_class(messaging, this)?;
                match app(messaging)?.screen.panel {
                    Some(panel) => panel.parts.window,
                    None => self.open_panel(messaging)?,
                }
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
                if let Some(panel) = &mut state.screen.panel {
                    panel.color = value;
                }
                state.screen.paint(rgb);
                0
            }
            PanelMethod::Background => {
                Self::shown(messaging, this)?;
                match app(messaging)?.painting.backgrounds.get(&this) {
                    Some(&color) => color,
                    None => self.window_color(messaging)?,
                }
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
        })
    }

    fn panel_class(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        if at != app(messaging)?.class(Class::ColorPanel)? {
            return Err(receiver());
        }
        Ok(())
    }

    /// 出ていない色のパネルを作る。
    fn open_panel(&mut self, messaging: &mut Messaging) -> Result<u64, Stop> {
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
        Ok(window)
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
        // (明るい見た目の窓の地の色は、欄では白)
        if state.painting.window_color == Some(at) {
            return Ok(Rgb::WHITE);
        }
        let named = state.named_colors.iter().find_map(|(named, known)| (*known == at).then_some(*named));
        match named {
            Some(Named::Red) => return Ok(Rgb { red: 255, green: 0, blue: 0 }),
            Some(Named::Green) => return Ok(Rgb { red: 0, green: 255, blue: 0 }),
            Some(Named::Blue) => return Ok(Rgb { red: 0, green: 0, blue: 255 }),
            Some(Named::Yellow) | None => {}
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
        let panel = state.screen.panel.as_mut().ok_or_else(receiver)?;
        panel.color = color;
        let window = panel.parts.window;
        let Some(content) = state.screen.main_content() else { return Ok(None) };
        let selector = state.page.change_color;
        self.chained(messaging, selector, content, window)
    }
}
