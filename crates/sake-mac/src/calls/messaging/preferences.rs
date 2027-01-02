//! `NSUserDefaults` の呼び出し。値の重なりと文字列の読み方は sake-mac-core の `foundation::preferences` が持つ。
//! 始めの利用者のディレクトリは空なので、設定はプロセスの初めには無い。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::{Kind, Preference};
use sake_mac_core::foundation::numeral::Numeral;
use sake_mac_core::foundation::preferences::{self, Domains};
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::values::{Entry, Held};
use super::{Messaging, numbers, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 設定の値に入れ子にできる入れ物の深さ。
const DEEPEST: u8 = 64;

/// `+standardUserDefaults` のオブジェクト (無ければ 0) と、その値のオブジェクト。値は持っている (`retain`)。
#[derive(Clone, Debug, Default)]
pub(super) struct Standard {
    object: u64,
    domains: Domains<u64>,
}

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

const fn receiver() -> Stop {
    unhandled(end::Messaging::Receiver)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行う。受け手は RDI、引数は RDX と R10 (呼び口で RCX から移した) か XMM0。
    pub(super) fn preference_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Preference) -> Result<(), Stop> {
        let (this, first, second) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        if method != Preference::Standard && (this == 0 || this != messaging.preferences.object) {
            return Err(receiver());
        }
        let answer = match method {
            Preference::Standard => self.standard(messaging, this)?,
            Preference::Register => {
                self.register(messaging, first)?;
                0
            }
            Preference::Object => self.preferred(messaging, first)?,
            Preference::Text => self.preferred_text(messaging, first)?,
            Preference::Array | Preference::Dictionary => {
                let value = self.preferred(messaging, first)?;
                let found = match messaging.values.held.get(&value) {
                    Some(Held::Array(_)) => method == Preference::Array,
                    Some(Held::Dictionary(_)) => method == Preference::Dictionary,
                    Some(Held::Attributed { .. } | Held::Number(_) | Held::Set(_)) | None => false,
                };
                if found { value } else { 0 }
            }
            Preference::Read(kind) => {
                let number = self.preferred_number(messaging, first, kind)?;
                return numbers::read(cpu, number, kind);
            }
            // (nil は鍵を外す)
            Preference::SetObject if first == 0 => {
                self.unprefer(messaging, second)?;
                0
            }
            Preference::SetObject => {
                let value = self.property(messaging, first, 0)?;
                self.prefer(messaging, second, value)?;
                0
            }
            Preference::Write(kind) => {
                // (実数の値は XMM0 なので、鍵は整数の引数の一つめ)
                let key = if matches!(kind, Kind::Float | Kind::Double) { first } else { second };
                let number = numbers::made(cpu, kind)?;
                let value = self.number_object(messaging, number)?;
                self.prefer(messaging, key, value)?;
                0
            }
            Preference::Remove => {
                self.unprefer(messaging, first)?;
                0
            }
            Preference::Synchronize => 1,
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// 一つだけのオブジェクト。手放さない。
    fn standard(&mut self, messaging: &mut Messaging, isa: u64) -> Result<u64, Stop> {
        if messaging.preferences.object == 0 {
            let at = self.autoreleased(messaging, isa, &[])?;
            messaging.objects.retain(at);
            messaging.preferences.object = at;
        }
        Ok(messaging.preferences.object)
    }

    /// `number` の `NSNumber`。
    fn number_object(&mut self, messaging: &mut Messaging, number: Numeral) -> Result<u64, Stop> {
        let isa = messaging.text.ok_or_else(receiver)?.number();
        self.fresh(messaging, isa, Held::Number(number))
    }

    /// 設定に置く値: プロパティリストの物の、後から変わらない写し。文字列と数は変わらないので同じ物、配列と辞書は中まで写す。
    fn property(&mut self, messaging: &mut Messaging, at: u64, depth: u8) -> Result<u64, Stop> {
        let depth = depth.checked_add(1).filter(|&depth| depth <= DEEPEST).ok_or_else(argument)?;
        match messaging.values.held.get(&at).cloned() {
            Some(Held::Number(_)) => Ok(at),
            Some(Held::Array(objects)) => {
                let mut copies = Vec::new();
                for object in objects {
                    copies.push(self.property(messaging, object, depth)?);
                }
                self.array(messaging, copies)
            }
            Some(Held::Dictionary(entries)) => {
                let mut copies = Vec::new();
                for Entry { key, units, value } in entries {
                    let value = self.property(messaging, value, depth)?;
                    messaging.objects.retain(key);
                    messaging.objects.retain(value);
                    copies.push(Entry { key, units, value });
                }
                let isa = messaging.text.ok_or_else(receiver)?.dictionary();
                self.fresh(messaging, isa, Held::Dictionary(copies))
            }
            Some(Held::Attributed { .. } | Held::Set(_)) => Err(argument()),
            // (中身を持たないのは文字列。ほかは `units` が拒む)
            None => {
                self.units(messaging, at)?;
                self.fixed(messaging, at)
            }
        }
    }

    /// `registerDefaults:` の辞書 `at` の組を登録する。
    fn register(&mut self, messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        let Some(Held::Dictionary(entries)) = messaging.values.held.get(&at).cloned() else { return Err(argument()) };
        for entry in entries {
            let value = self.property(messaging, entry.value, 0)?;
            messaging.objects.retain(value);
            if let Some(old) = messaging.preferences.domains.register(entry.units, value) {
                messaging.objects.autorelease(old);
            }
        }
        Ok(())
    }

    /// 鍵 `key` の値を `value` に設定する。
    fn prefer(&mut self, messaging: &mut Messaging, key: u64, value: u64) -> Result<(), Stop> {
        let units = self.given_units(messaging, key)?;
        messaging.objects.retain(value);
        if let Some(old) = messaging.preferences.domains.set(units, value) {
            messaging.objects.autorelease(old);
        }
        Ok(())
    }

    /// 鍵 `key` の設定した値を外す。
    fn unprefer(&mut self, messaging: &mut Messaging, key: u64) -> Result<(), Stop> {
        let units = self.given_units(messaging, key)?;
        if let Some(old) = messaging.preferences.domains.remove(&units) {
            messaging.objects.autorelease(old);
        }
        Ok(())
    }

    /// 鍵 `key` の値のオブジェクト。無ければ 0。
    fn preferred(&mut self, messaging: &Messaging, key: u64) -> Result<u64, Stop> {
        let units = self.given_units(messaging, key)?;
        Ok(messaging.preferences.domains.get(&units).absent(Absent::NotFound, 0))
    }

    /// `stringForKey:`: 文字列はそのまま、数は `stringValue`、ほかは nil。
    fn preferred_text(&mut self, messaging: &mut Messaging, key: u64) -> Result<u64, Stop> {
        let value = self.preferred(messaging, key)?;
        match messaging.values.held.get(&value) {
            Some(Held::Number(number)) => {
                let units = number.text().ok_or_else(argument)?.encode_utf16().collect();
                self.made(messaging, units)
            }
            Some(Held::Array(_) | Held::Dictionary(_) | Held::Attributed { .. } | Held::Set(_)) => Ok(0),
            None => Ok(value),
        }
    }

    /// `boolForKey:` などが読む数。値が無いか入れ物なら 0。
    fn preferred_number(&mut self, messaging: &Messaging, key: u64, kind: Kind) -> Result<Numeral, Stop> {
        let zero = Numeral::Signed(0);
        let value = self.preferred(messaging, key)?;
        if value == 0 {
            return Ok(zero);
        }
        match messaging.values.held.get(&value) {
            Some(Held::Number(number)) => return Ok(*number),
            Some(Held::Array(_) | Held::Dictionary(_) | Held::Attributed { .. } | Held::Set(_)) => return Ok(zero),
            None => {}
        }
        let units = self.units(messaging, value)?;
        let read = match kind {
            Kind::Bool => preferences::truth(&units).map(|truth| Numeral::Signed(i64::from(truth))),
            Kind::Float => preferences::real(&units).and_then(|text| text.parse().ok()).map(Numeral::Float),
            Kind::Double => preferences::real(&units).and_then(|text| text.parse().ok()).map(Numeral::Double),
            Kind::Int | Kind::UnsignedInt | Kind::Integer | Kind::UnsignedInteger | Kind::LongLong | Kind::UnsignedLongLong => preferences::integer(&units).map(Numeral::Signed),
        };
        read.ok_or_else(argument)
    }
}
