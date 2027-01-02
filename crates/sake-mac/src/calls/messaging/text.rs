//! `NSString` のメソッド。文字の並びはホストが UTF-16 で持ち、定数の文字列はゲストの `__cfstring` から読む。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::case;
use sake_mac_core::foundation::library::{Framework, Text};
use sake_mac_core::foundation::string;
use sake_num::{Absent, OrAbsent as _, len64};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// Foundation の文字列のクラス。
#[derive(Clone, Copy, Debug)]
pub(super) struct Classes {
    /// `NSString` とそのメタクラス。
    string: [u64; 2],
    /// 定数の文字列のクラスとそのメタクラス。
    constant: [u64; 2],
    /// `NSArray`。
    array: u64,
    /// `NSDictionary`。
    dictionary: u64,
    /// `NSNumber`。
    number: u64,
    /// `NSMutableString`。
    mutable: u64,
}

impl Classes {
    /// `NSArray` のクラス。
    pub(super) const fn array(&self) -> u64 {
        self.array
    }

    /// `NSDictionary` のクラス。
    pub(super) const fn dictionary(&self) -> u64 {
        self.dictionary
    }

    /// `NSNumber` のクラス。
    pub(super) const fn number(&self) -> u64 {
        self.number
    }

    /// `NSString` のクラス。
    pub(super) const fn string(&self) -> u64 {
        self.string[0]
    }

    /// `NSMutableString` のクラス。
    pub(super) const fn mutable(&self) -> u64 {
        self.mutable
    }

    pub(super) const fn new(framework: &Framework) -> Classes {
        let [string, constant, _, _, _, dictionary, _, array, _, _, number, _, _, _, mutable, _, _, _, _, _] = &framework.classes;
        Classes { string: [string.at, string.meta], constant: [constant.at, constant.meta], array: array.at, dictionary: dictionary.at, number: number.at, mutable: mutable.at }
    }
}

/// 文字列の長さの上限 (ゲストの定数と C の文字列を読むときの)。
const LONGEST: usize = 1 << 20;

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `at` の `count` バイト。
    pub(in crate::calls) fn bytes(&mut self, at: u64, count: usize) -> Result<Vec<u8>, Stop> {
        if count > LONGEST {
            return Err(argument());
        }
        let mut bytes = vec![0; count];
        if self.memory.copy_in(self.files, at, &mut bytes)? < count {
            return Err(unhandled(end::Messaging::Receiver));
        }
        Ok(bytes)
    }

    /// 文字列 `at` の UTF-16。
    pub(in crate::calls) fn units(&mut self, messaging: &Messaging, at: u64) -> Result<Vec<u16>, Stop> {
        if let Some(units) = messaging.strings.get(&at) {
            return Ok(units.clone());
        }
        let classes = messaging.text.ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        if self.pointer(at)? != classes.constant[0] {
            return Err(unhandled(end::Messaging::Receiver));
        }
        let flags = self.pointer(at.wrapping_add(8))?;
        let data = self.pointer(at.wrapping_add(16))?;
        let length = usize::try_from(self.pointer(at.wrapping_add(24))?).map_err(|_| argument())?;
        let width = string::width(flags).ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        let bytes = self.bytes(data, length.checked_mul(width).ok_or_else(argument)?)?;
        Ok(string::constant(flags, &bytes).absent_default(Absent::NotFound))
    }

    /// `isa` のクラスの、中身が `bytes` の自動解放するオブジェクトを作る。
    pub(super) fn autoreleased(&mut self, messaging: &mut Messaging, isa: u64, bytes: &[u8]) -> Result<u64, Stop> {
        let size = len64(bytes.len()).saturating_add(8);
        let at = self.allocate(size)?;
        if at == 0 {
            return Err(Stop::Errno(crate::calls::NO_MEMORY));
        }
        self.give(at, &isa.to_le_bytes())?;
        self.give(at.wrapping_add(8), bytes)?;
        messaging.objects.create(at);
        messaging.objects.autorelease(at);
        Ok(at)
    }

    /// 中身が `units` の自動解放する文字列。
    pub(super) fn made(&mut self, messaging: &mut Messaging, units: Vec<u16>) -> Result<u64, Stop> {
        let classes = messaging.text.ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        self.made_of(messaging, classes.string(), units)
    }

    /// `isa` のクラスの、中身が `units` の自動解放する文字列。
    pub(super) fn made_of(&mut self, messaging: &mut Messaging, isa: u64, units: Vec<u16>) -> Result<u64, Stop> {
        let at = self.autoreleased(messaging, isa, &[])?;
        messaging.strings.insert(at, units);
        Ok(at)
    }

    /// 後から変わらない文字列: `NSMutableString` はその時の写し、ほかはそのもの。
    pub(super) fn fixed(&mut self, messaging: &mut Messaging, at: u64) -> Result<u64, Stop> {
        let classes = messaging.text.ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        if self.pointer(at)? != classes.mutable() {
            return Ok(at);
        }
        let units = self.units(messaging, at)?;
        self.made(messaging, units)
    }

    /// `method` を行い、答えを RAX に置く。
    ///
    /// # 契約
    /// - 拒む: 文字列でない受け手と引数、範囲の外の番号は `Unsupported` @test(sake-mac::messaging text_outside_a_string_stops)
    /// - 後: macOS と同じ答え @test(sake-mac::messaging strings_answer_as_on_macos)
    pub(super) fn text_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Text) -> Result<(), Stop> {
        let (receiver, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            Text::StringWithFormat => {
                // (書式は定数もホストが作ったものも読める。測ったのは、結果が UTF-8 で表せる形)
                let format = string::utf8(&self.units(messaging, value)?).ok_or_else(argument)?;
                let bytes = self.format_string(cpu, &format, messaging)?;
                let units = string::from_utf8(&bytes).ok_or_else(argument)?;
                // (受け手はクラス)
                self.made_of(messaging, receiver, units)?
            }
            Text::Length => len64(self.units(messaging, receiver)?.len()),
            Text::CharacterAtIndex => {
                let units = self.units(messaging, receiver)?;
                let unit = usize::try_from(value).ok().and_then(|index| units.get(index));
                u64::from(*unit.ok_or_else(argument)?)
            }
            Text::Utf8String => match string::utf8(&self.units(messaging, receiver)?) {
                // (バッファは自動解放するオブジェクトの中身にする)
                Some(mut bytes) => {
                    bytes.push(0);
                    let object = messaging.object;
                    self.autoreleased(messaging, object, &bytes)?.wrapping_add(8)
                }
                None => 0,
            },
            Text::UppercaseString => {
                let units = case::uppercase(&self.units(messaging, receiver)?);
                self.made(messaging, units)?
            }
            Text::LowercaseString => {
                let units = case::lowercase(&self.units(messaging, receiver)?);
                self.made(messaging, units)?
            }
            Text::StringByAppendingString => {
                if value == 0 {
                    return Err(argument());
                }
                let units = [self.units(messaging, receiver)?, self.units(messaging, value)?].concat();
                self.made(messaging, units)?
            }
            Text::IsEqualToString => {
                let classes = messaging.text.ok_or_else(|| unhandled(end::Messaging::Receiver))?;
                let other = value != 0 && (messaging.strings.contains_key(&value) || self.pointer(value)? == classes.constant[0]);
                u64::from(other && self.units(messaging, receiver)? == self.units(messaging, value)?)
            }
            Text::Hash => string::hash(&self.units(messaging, receiver)?),
            Text::StringWithUtf8String => {
                if value == 0 {
                    return Err(argument());
                }
                let bytes = self.string(value, LONGEST)?;
                match string::from_utf8(&bytes) {
                    Some(units) => self.made_of(messaging, receiver, units)?,
                    None => 0,
                }
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }
}
