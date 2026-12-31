//! `NSFont`・`NSFontManager`・`NSColor` の呼び出し。

use sake_mac_core::appkit::fonts::{Face, Family, Font, Points, Srgb, Trait};
use sake_mac_core::appkit::library::{Class, FontMethod, Manager};
use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver};
use crate::calls::{Messaging, Service, Stop, xmm};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `font` のオブジェクト。
    pub(super) fn font_object(&mut self, messaging: &mut Messaging, font: Font) -> Result<u64, Stop> {
        if let Some(at) = app(messaging)?.fonts.get(&font) {
            return Ok(*at);
        }
        let at = self.instance(messaging, Class::Font)?;
        messaging.objects.retain(at);
        app(messaging)?.fonts.insert(font, at);
        Ok(at)
    }

    /// `at` のフォント。
    pub(super) fn font_at(messaging: &mut Messaging, at: u64) -> Result<Font, Stop> {
        app(messaging)?.fonts.iter().find_map(|(font, known)| (*known == at).then_some(*font)).ok_or_else(argument)
    }

    /// 欄の初めの文字の色のオブジェクト。
    pub(super) fn initial_text_color(&mut self, messaging: &mut Messaging) -> Result<u64, Stop> {
        if let Some(at) = app(messaging)?.text_color {
            return Ok(at);
        }
        let at = self.instance(messaging, Class::Color)?;
        messaging.objects.retain(at);
        let state = app(messaging)?;
        state.colors.insert(at, None);
        state.text_color = Some(at);
        Ok(at)
    }

    /// `NSFont` のメソッド。
    pub(super) fn font_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: FontMethod) -> Result<u64, Stop> {
        let this = cpu.reg(Reg::Rdi);
        let units: Vec<u16> = match method {
            FontMethod::Named => {
                if this != app(messaging)?.class(Class::Font)? {
                    return Err(receiver());
                }
                let name = self.units(messaging, cpu.reg(Reg::Rdx))?;
                // (測った名前の他と、0 以下の大きさは測っていない)
                let face = Face::named(&name).ok_or_else(argument)?;
                let size = Points::new(xmm::double(cpu, 0).ok_or_else(argument)?).ok_or_else(argument)?;
                return self.font_object(messaging, Font { face, size });
            }
            FontMethod::Name => Self::font_at(messaging, this)?.face.name().encode_utf16().collect(),
            FontMethod::Family => Self::font_at(messaging, this)?.face.family_name().encode_utf16().collect(),
            // (大きさは倍精度で返すので、呼ぶ側が扱う)
            FontMethod::Size => return Err(receiver()),
        };
        self.made(messaging, units)
    }

    /// `NSFontManager` のメソッド。
    pub(super) fn manager(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: Manager) -> Result<u64, Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let state = app(messaging)?;
        let (shared, class) = (state.page.manager, state.class(Class::FontManager)?);
        if method == Manager::Shared {
            return if this == class { Ok(shared) } else { Err(receiver()) };
        }
        if this != shared {
            return Err(receiver());
        }
        let font = Self::font_at(messaging, value)?;
        if method == Manager::Traits {
            // (細い書体の特徴は測っていない)
            if font.face.family == Family::HelveticaLight {
                return Err(argument());
            }
            return Ok(font.face.traits());
        }
        let added = Trait::of(cpu.reg(Reg::R10)).ok_or_else(argument)?;
        // (細い書体の変換は測っていない)
        let face = font.face.with(added).ok_or_else(argument)?;
        self.font_object(messaging, Font { face, ..font })
    }

    /// `+[NSColor colorWithSRGBRed:green:blue:alpha:]`。
    pub(super) fn srgb(&mut self, messaging: &mut Messaging, cpu: &Cpu) -> Result<u64, Stop> {
        if cpu.reg(Reg::Rdi) != app(messaging)?.class(Class::Color)? {
            return Err(receiver());
        }
        let color = Srgb::new([xmm::double(cpu, 0).ok_or_else(argument)?, xmm::double(cpu, 1).ok_or_else(argument)?, xmm::double(cpu, 2).ok_or_else(argument)?, xmm::double(cpu, 3).ok_or_else(argument)?]).ok_or_else(argument)?;
        let at = self.instance(messaging, Class::Color)?;
        app(messaging)?.colors.insert(at, Some(color));
        Ok(at)
    }
}
