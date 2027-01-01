//! 見た目の持ち物 (色の名前、層、画像の欄、タブの見出しの場所) の呼び出し。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::{Class, DecorMethod, Named};
use sake_mac_core::appkit::views::{Kind, Layering};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver, yes};
use crate::calls::{Messaging, Service, Stop};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 見た目の持ち物のメソッドの答え。
    pub(super) fn decor_call(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: DecorMethod) -> Result<u64, Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        Ok(match method {
            DecorMethod::Color(named) => self.named_color(messaging, this, named)?,
            // (`CGColor` は色を指す値で、ここでは色のオブジェクトそのもの)
            DecorMethod::CgColor => {
                app(messaging)?.colors.get(&this).ok_or_else(receiver)?;
                this
            }
            DecorMethod::SetWantsLayer => {
                // (層を外す形は測っていない)
                if !yes(value) {
                    return Err(argument());
                }
                if app(messaging)?.screen.views.get(&this).ok_or_else(receiver)?.layer.is_none() {
                    let layer = self.owned(messaging, Class::Layer)?;
                    app(messaging)?.screen.give_layer(Layering { view: this, layer });
                }
                0
            }
            DecorMethod::WantsLayer => u64::from(app(messaging)?.screen.layer(this).ok_or_else(receiver)? != 0),
            DecorMethod::Layer => app(messaging)?.screen.layer(this).ok_or_else(receiver)?,
            DecorMethod::SetBackground => {
                self.layer_object(messaging, this)?;
                if !app(messaging)?.colors.contains_key(&value) {
                    return Err(argument());
                }
                // (層は色を持つ)
                messaging.objects.retain(value);
                app(messaging)?.screen.backgrounds.insert(this, value);
                0
            }
            DecorMethod::Background => {
                self.layer_object(messaging, this)?;
                match app(messaging)?.screen.backgrounds.get(&this) {
                    Some(&color) => color,
                    None => return Err(receiver()),
                }
            }
            // (sake に渡るのは実行ファイル一つだけで、束のリソースは無いので、名前の画像は無い)
            DecorMethod::ImageNamed => {
                self.units(messaging, value)?;
                0
            }
            DecorMethod::Image => {
                Self::frame(messaging, this)?;
                0
            }
            DecorMethod::SetImage => {
                Self::frame(messaging, this)?;
                // (画像のオブジェクトは作れないので、nil だけ)
                if value != 0 {
                    return Err(argument());
                }
                0
            }
            DecorMethod::FrameStyle => *Self::frame(messaging, this)?,
            DecorMethod::SetFrameStyle => {
                // (`NSImageFrameStyle` は五つ)
                if value > 4 {
                    return Err(argument());
                }
                *Self::frame(messaging, this)? = value;
                0
            }
            DecorMethod::TabPosition => *Self::tab_side(messaging, this)?,
            DecorMethod::SetTabPosition => {
                // (測ったのは上 (1) と下 (2))
                if !matches!(value, 1 | 2) {
                    return Err(argument());
                }
                *Self::tab_side(messaging, this)? = value;
                0
            }
            // (上は `NSTopTabsBezelBorder` (0)、下は `NSLeftTabsBezelBorder` の番号の 1)
            DecorMethod::TabType => u64::from(*Self::tab_side(messaging, this)? == 2),
        })
    }

    /// 名前の色のオブジェクト。成分は測っていない。
    fn named_color(&mut self, messaging: &mut Messaging, class: u64, named: Named) -> Result<u64, Stop> {
        if class != app(messaging)?.class(Class::Color)? {
            return Err(receiver());
        }
        if let Some(&color) = app(messaging)?.named_colors.get(&named) {
            return Ok(color);
        }
        let color = self.owned(messaging, Class::Color)?;
        let app = app(messaging)?;
        app.named_colors.insert(named, color);
        app.colors.insert(color, None);
        Ok(color)
    }

    /// `at` が層のオブジェクトか。
    fn layer_object(&mut self, messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        if self.pointer(at)? != app(messaging)?.class(Class::Layer)? {
            return Err(receiver());
        }
        Ok(())
    }

    /// 画像の欄 `at` の枠の形。
    fn frame(messaging: &mut Messaging, at: u64) -> Result<&mut u64, Stop> {
        match Self::kind(messaging, at)? {
            Kind::Image { frame } => Ok(frame),
            Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => Err(receiver()),
        }
    }

    /// タブ `at` の見出しの場所。
    fn tab_side(messaging: &mut Messaging, at: u64) -> Result<&mut u64, Stop> {
        match Self::kind(messaging, at)? {
            Kind::Tabs { position, .. } => Ok(position),
            Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Image { .. } | Kind::Combo { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => Err(receiver()),
        }
    }
}
