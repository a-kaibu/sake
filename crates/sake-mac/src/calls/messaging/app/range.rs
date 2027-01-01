//! `NSSlider`・`NSProgressIndicator`・`NSLevelIndicator` の値の呼び出し。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::Range;
use sake_mac_core::appkit::range::{Amount, LevelStyle};
use sake_mac_core::appkit::views::{Kind, Tuning};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Number, app, argument, receiver, yes};
use crate::calls::{Messaging, Service, Stop, xmm};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 倍精度を返す値のメソッド。
    pub(super) fn range_number(messaging: &mut Messaging, cpu: &mut Cpu, number: Number) -> Result<(), Stop> {
        let (value, ends) = match Self::kind(messaging, cpu.reg(Reg::Rdi))? {
            Kind::Slider { slider, .. } => (slider.value(), slider.ends()),
            Kind::Bar { bar, .. } => (bar.value(), bar.ends()),
            Kind::Level { level } => (level.value, level.ends),
            Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Text { .. } => return Err(receiver()),
        };
        let amount = match number {
            Number::Value => value,
            Number::Low => ends.low,
            Number::High => ends.high,
        };
        xmm::set_double(cpu, amount.bits()).ok_or_else(argument)
    }

    /// ほかの値のメソッド。
    pub(super) fn range(messaging: &mut Messaging, cpu: &Cpu, method: Range) -> Result<u64, Stop> {
        let (this, word) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let number = || Amount::new(xmm::double(cpu, 0).ok_or_else(argument)?).ok_or_else(argument);
        let tuning = match method {
            Range::SetValue => Tuning::Value(number()?),
            Range::SetLow => Tuning::Low(number()?),
            Range::SetHigh => Tuning::High(number()?),
            Range::Increment => Tuning::Increment(number()?),
            // (負の目盛りの数は測っていない)
            Range::SetTicks => Tuning::Ticks(u32::try_from(word.cast_signed()).map_err(|_| argument())?),
            Range::SetOnlyTicks => Tuning::OnlyTicks(yes(word)),
            Range::SetIndeterminate => Tuning::Indeterminate(yes(word)),
            Range::Start => Tuning::Animate(true),
            Range::Stop => Tuning::Animate(false),
            // (ほかの番号の形は測っていない)
            Range::SetStyle => match Self::kind(messaging, this)? {
                Kind::Bar { .. } if word <= 1 => Tuning::Spinning(word == 1),
                Kind::Bar { .. } => return Err(argument()),
                Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Text { .. } | Kind::Level { .. } => Tuning::Style(LevelStyle::from_number(word).ok_or_else(argument)?),
            },
            Range::Whole | Range::Ticks | Range::IsIndeterminate | Range::Style => {
                return match (method, Self::kind(messaging, this)?) {
                    // (`int` の戻り値は下の 32 ビット)
                    (Range::Whole, Kind::Slider { slider, .. }) => Ok(u64::from(slider.value().whole().ok_or_else(argument)?.cast_unsigned())),
                    (Range::Ticks, Kind::Slider { slider, .. }) => Ok(u64::from(slider.ticks())),
                    (Range::IsIndeterminate, Kind::Bar { bar, .. }) => Ok(u64::from(bar.indeterminate)),
                    (Range::Whole, Kind::Level { level }) => Ok(u64::from(level.value.whole().ok_or_else(argument)?.cast_unsigned())),
                    (Range::Style, Kind::Level { level }) => Ok(level.style.number()),
                    (Range::Style, Kind::Bar { bar, .. }) => Ok(u64::from(bar.spinning)),
                    _ => Err(receiver()),
                };
            }
            Range::Value | Range::Low | Range::High => return Err(receiver()),
        };
        if !app(messaging)?.screen.tune(this, tuning) {
            return Err(argument());
        }
        Ok(0)
    }
}
