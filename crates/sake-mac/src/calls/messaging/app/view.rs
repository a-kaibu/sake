//! 部品 (`NSView`・`NSControl`・`NSTextField`・`NSButton`) の呼び出し。

use sake_core::host::{Clock, Console};
use sake_mac_core::appkit::library::{Class, View, ButtonSetting, FieldSetting, Setting};
use sake_mac_core::appkit::range::{Bar, Level, Slider};
use sake_mac_core::appkit::fonts::Font;
use sake_mac_core::appkit::views::{Caret, Child, Combo, Ink, Kind, Look, Style, Switch, Toggle, Wiring};
use sake_x64::{Cpu, Reg};
use super::super::Messaging;
use crate::calls::{Service, Stop};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::input::Input;
use super::{UNTITLED, yes, written, look, receiver, argument, answer, app};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `+[NSButton buttonWithTitle:target:action:]`。
    pub(super) fn button(&mut self, messaging: &mut Messaging, cpu: &Cpu) -> Result<u64, Stop> {
        let (this, title, target, action) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10), cpu.reg(Reg::R8));
        if this != app(messaging)?.class(Class::Button)? {
            return Err(receiver());
        }
        // (相手の無い動作は応答の連なりを辿る。測っていない)
        if target == 0 {
            return Err(argument());
        }
        let title = self.units(messaging, title)?;
        let at = self.instance(messaging, Class::Button)?;
        app(messaging)?.screen.place(at, Kind::Button { title, wiring: Wiring { target, action }, bezel: 0, toggle: Toggle::Two(false), look: Look::Push });
        Ok(at)
    }

    /// `NSView` と下のクラスのメソッド。
    pub(super) fn view(&mut self, messaging: &mut Messaging, this: u64, method: View, value: u64) -> Result<u64, Stop> {
        match method {
            View::Init => {
                let isa = self.pointer(this)?;
                let kind = if isa == app(messaging)?.class(Class::View)? {
                    Kind::View
                } else if isa == app(messaging)?.class(Class::Box)? {
                    // (作ったときの題は "Title")
                    Kind::Box { title: "Title".encode_utf16().collect(), caption: 0 }
                } else if isa == app(messaging)?.class(Class::ImageView)? {
                    Kind::Image { frame: 0 }
                } else if isa == app(messaging)?.class(Class::TextView)? {
                    // (作ったばかりの地は描く)
                    Kind::Text { value: Vec::new(), background: true }
                } else if isa == app(messaging)?.class(Class::ComboBox)? {
                    Kind::Combo { list: Combo::default(), wiring: Wiring::default() }
                } else if isa == app(messaging)?.class(Class::TabView)? {
                    Kind::Tabs { items: Vec::new(), selected: None, position: 1 }
                } else if isa == app(messaging)?.class(Class::ScrollView)? {
                    Kind::Scroll { border: 0 }
                } else if isa == app(messaging)?.class(Class::TextField)? {
                    Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::FIELD, ink: Ink::default() }
                } else if isa == app(messaging)?.class(Class::Switch)? {
                    Kind::Switch { switch: Switch::default(), wiring: Wiring::default() }
                } else if isa == app(messaging)?.class(Class::Slider)? {
                    Kind::Slider { slider: Slider::default(), wiring: Wiring::default() }
                } else if isa == app(messaging)?.class(Class::ProgressIndicator)? {
                    Kind::Bar { bar: Bar::default(), animating: false }
                } else if isa == app(messaging)?.class(Class::LevelIndicator)? {
                    Kind::Level { level: Level::default() }
                } else if isa == app(messaging)?.class(Class::Button)? {
                    Kind::Button { title: UNTITLED.to_vec(), wiring: Wiring::default(), bezel: 0, toggle: Toggle::Two(false), look: Look::Push }
                } else {
                    return Err(receiver());
                };
                app(messaging)?.screen.place(this, kind);
                Ok(this)
            }
            // (画面の木に位置と大きさは無いので、変わるものは無い)
            View::SetBounds => {
                Self::kind(messaging, this)?;
                Ok(0)
            }
            View::AddSubview => {
                let screen = &mut app(messaging)?.screen;
                let loose = screen.views.get(&value).is_some_and(|view| view.parent.is_none());
                if !screen.add(Child { parent: this, child: value }) {
                    return Err(argument());
                }
                // (上の部品が下の部品を持つ。移すだけなら持ち主の数は変わらない)
                if loose {
                    messaging.objects.retain(value);
                }
                Ok(0)
            }
            View::Subviews => {
                // (タブの下の部品の並びは、macOS の持つものと違うので返さない)
                if app(messaging)?.screen.tabs(this).is_some() {
                    return Err(receiver());
                }
                let below = app(messaging)?.screen.views.get(&this).map(|view| view.subviews.clone()).ok_or_else(receiver)?;
                let at = self.instance(messaging, Class::Array)?;
                app(messaging)?.arrays.insert(at, below);
                Ok(at)
            }
            View::SetStringValue => {
                let units = self.units(messaging, value)?;
                if !app(messaging)?.screen.assign(this, units) {
                    return Err(receiver());
                }
                Ok(0)
            }
            View::StringValue => {
                let units = match Self::kind(messaging, this)? {
                    Kind::Field { value, .. } => value.clone(),
                    Kind::Button { toggle, .. } => written(*toggle).to_vec(),
                    Kind::Switch { switch, .. } => switch.written(),
                    Kind::Slider { slider, .. } => slider.value().written(),
                    Kind::Level { level } => level.value.written(),
                    Kind::Combo { list, .. } => list.value.clone(),
                    Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Bar { .. } | Kind::Text { .. } => return Err(receiver()),
                };
                self.made(messaging, units)
            }
            View::ButtonTitle => {
                let units = match Self::kind(messaging, this)? {
                    Kind::Button { title, .. } | Kind::Box { title, .. } => title.clone(),
                    Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Combo { .. } | Kind::View | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => return Err(receiver()),
                };
                self.made(messaging, units)
            }
            View::Is(flag) => Ok(u64::from(answer(flag, Self::kind(messaging, this)?)?)),
            View::State => match Self::kind(messaging, this)? {
                Kind::Switch { switch, .. } => Ok(switch.state().cast_unsigned()),
                Kind::Button { toggle, .. } => Ok(toggle.value().cast_unsigned()),
                Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => Err(receiver()),
            },
            View::Border => match Self::kind(messaging, this)? {
                Kind::Scroll { border } => Ok(*border),
                Kind::View | Kind::Box { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => Err(receiver()),
            },
            View::AllowsMixed => Ok(u64::from(matches!(Self::toggle(messaging, this)?, Toggle::Three(_)))),
            View::Font => {
                let set = match Self::kind(messaging, this)? {
                    Kind::Field { ink, .. } => ink.font,
                    Kind::Button { .. } => None,
                    Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => return Err(receiver()),
                };
                match set {
                    Some(at) => Ok(at),
                    None => self.font_object(messaging, Font::CONTROL),
                }
            }
            View::TextColor => {
                let set = match Self::kind(messaging, this)? {
                    Kind::Field { ink, .. } => ink.color,
                    Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => return Err(receiver()),
                };
                match set {
                    Some(at) => Ok(at),
                    None => self.initial_text_color(messaging),
                }
            }
            View::Set(setting) => {
                self.set_part(messaging, this, setting, value)?;
                Ok(0)
            }
        }
    }

    /// ボタン `at` の状態。
    pub(super) fn toggle(messaging: &mut Messaging, at: u64) -> Result<Toggle, Stop> {
        match Self::kind(messaging, at)? {
            Kind::Button { toggle, .. } => Ok(*toggle),
            Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => Err(receiver()),
        }
    }

    /// 部品 `this` の持ち物を `value` にする。
    pub(super) fn set_part(&mut self, messaging: &mut Messaging, this: u64, setting: Setting, value: u64) -> Result<(), Stop> {
        match setting {
            Setting::Title => {
                let units = self.units(messaging, value)?;
                match Self::kind(messaging, this)? {
                    Kind::Button { title, .. } | Kind::Box { title, .. } => *title = units,
                    Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Combo { .. } | Kind::View | Kind::Field { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => return Err(receiver()),
                }
            }
            Setting::Border => {
                // (`NSBorderType` は四つ)
                if value > 3 {
                    return Err(argument());
                }
                match Self::kind(messaging, this)? {
                    Kind::Scroll { border } => *border = value,
                    Kind::View | Kind::Box { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => return Err(receiver()),
                }
            }
            Setting::Button(setting) => {
                let screen = &mut app(messaging)?.screen;
                let done = match setting {
                    ButtonSetting::State => screen.set_state(this, value.cast_signed()),
                    ButtonSetting::Mixed => screen.allow_mixed(this, yes(value)),
                    ButtonSetting::Type => screen.restyle(this, look(value).ok_or_else(argument)?),
                    ButtonSetting::Bezel | ButtonSetting::Target | ButtonSetting::Action => match Self::kind(messaging, this)? {
                        Kind::Button { bezel, wiring, .. } => {
                            match setting {
                                ButtonSetting::Bezel => *bezel = value,
                                ButtonSetting::Target => wiring.target = value,
                                ButtonSetting::Action => wiring.action = value,
                                ButtonSetting::State | ButtonSetting::Mixed | ButtonSetting::Type => {}
                            }
                            true
                        }
                        Kind::Switch { wiring, .. } | Kind::Slider { wiring, .. } | Kind::Combo { wiring, .. } => match setting {
                            ButtonSetting::Target => {
                                wiring.target = value;
                                true
                            }
                            ButtonSetting::Action => {
                                wiring.action = value;
                                true
                            }
                            ButtonSetting::Bezel | ButtonSetting::State | ButtonSetting::Mixed | ButtonSetting::Type => false,
                        },
                        Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => false,
                    },
                };
                if !done {
                    return Err(receiver());
                }
            }
            Setting::Resizing => app(messaging)?.screen.views.get_mut(&this).ok_or_else(receiver)?.resizing = value,
            Setting::Field(setting) => {
                // (BOOL は下の 8 ビット)
                let on = yes(value);
                match setting {
                    FieldSetting::Font => {
                        Self::font_at(messaging, value)?;
                    }
                    // (欄は色を持つので、手放さない)
                    FieldSetting::TextColor => {
                        if !app(messaging)?.colors.contains_key(&value) {
                            return Err(argument());
                        }
                        messaging.objects.retain(value);
                    }
                    FieldSetting::Bezeled | FieldSetting::Background | FieldSetting::Editable | FieldSetting::Selectable => {}
                }
                // (打っている欄の打てる・選べるを変えた後の入力先は測っていない)
                if matches!(setting, FieldSetting::Editable | FieldSetting::Selectable) && app(messaging)?.screen.focus == Some(this) {
                    return Err(receiver());
                }
                // (選ぶ欄で測ったのは、打てるかだけ)
                if let Kind::Combo { list, .. } = Self::kind(messaging, this)? {
                    if setting != FieldSetting::Editable {
                        return Err(receiver());
                    }
                    list.editable = on;
                    return Ok(());
                }
                match Self::kind(messaging, this)? {
                    Kind::Field { style, ink, .. } => match setting {
                        FieldSetting::Bezeled => style.bezeled = on,
                        FieldSetting::Background => style.background = on,
                        FieldSetting::Editable => style.editable = on,
                        FieldSetting::Selectable => *style = style.with_selectable(on),
                        FieldSetting::Font => ink.font = Some(value),
                        FieldSetting::TextColor => ink.color = Some(value),
                    },
                    Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. } => return Err(receiver()),
                }
            }
        }
        Ok(())
    }
}
