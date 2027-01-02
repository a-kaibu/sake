//! 文字列を作る・切り出す・書き換える呼び出し。探し方と道の計算は sake-mac-core の `foundation`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::Editing;
use sake_mac_core::foundation::path;
use sake_mac_core::foundation::search::{self, Options};
use sake_mac_core::foundation::string;
use sake_num::{Absent, OrAbsent as _, len64};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 書き換えて長くできる文字列の長さの上限。
const LONGEST: usize = 1 << 20;

/// `NSNotFound`。
const NOT_FOUND: u64 = i64::MAX.cast_unsigned();

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

/// 長さ `length` の文字列の `NSRange` の場所。外に出る範囲は例外になる。扱わない。
fn within([location, count]: [u64; 2], length: usize) -> Result<core::ops::Range<usize>, Stop> {
    let end = location.checked_add(count).filter(|&end| end <= len64(length)).ok_or_else(argument)?;
    Ok(usize::try_from(location).map_err(|_| argument())?..usize::try_from(end).map_err(|_| argument())?)
}

/// 末尾 (`length`) までの番号。
fn index(at: u64, length: usize) -> Result<usize, Stop> {
    usize::try_from(at).ok().filter(|&at| at <= length).ok_or_else(argument)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行う。受け手は RDI、引数は RDX、R10 (呼び口で RCX から移した)、R8、R9、続きはスタック。
    pub(super) fn editing_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Editing) -> Result<(), Stop> {
        let (this, first, second) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let classes = messaging.text.ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        let answer = match method {
            // (受け手はクラス)
            Editing::New => self.made_of(messaging, this, Vec::new())?,
            Editing::WithString => {
                let units = self.given_units(messaging, first)?;
                self.made_of(messaging, this, units)?
            }
            Editing::Init => {
                messaging.strings.insert(this, Vec::new());
                this
            }
            Editing::InitWithString => {
                let units = self.given_units(messaging, first)?;
                messaging.strings.insert(this, units);
                this
            }
            // (写しは呼び出し元が持つ)
            Editing::Copy => {
                let copy = self.fixed(messaging, this)?;
                messaging.objects.retain(copy);
                copy
            }
            Editing::MutableCopy => {
                let units = self.units(messaging, this)?;
                let copy = self.made_of(messaging, classes.mutable(), units)?;
                messaging.objects.retain(copy);
                copy
            }
            Editing::Substring => {
                let units = self.units(messaging, this)?;
                let range = within([first, second], units.len())?;
                self.part(messaging, &units, range)?
            }
            Editing::From => {
                let units = self.units(messaging, this)?;
                let range = index(first, units.len())?..units.len();
                self.part(messaging, &units, range)?
            }
            Editing::To => {
                let units = self.units(messaging, this)?;
                let range = 0..index(first, units.len())?;
                self.part(messaging, &units, range)?
            }
            Editing::Find | Editing::FindWith => {
                let bits = if method == Editing::Find { 0 } else { second };
                let options = Options::from_bits(bits).ok_or_else(argument)?;
                let (units, part) = (self.units(messaging, this)?, self.given_units(messaging, first)?);
                let found = search::matches(&units, &part, options).ok_or_else(argument)?;
                let (location, length) = found.first().map(|&at| (len64(at), len64(part.len()))).absent(Absent::NotFound, (NOT_FOUND, 0));
                cpu.set_reg(Reg::Rdx, length);
                location
            }
            Editing::AppendPath => {
                let joined = path::appending(&self.units(messaging, this)?, &self.given_units(messaging, first)?);
                self.made(messaging, joined)?
            }
            Editing::Append => {
                let part = self.given_units(messaging, first)?;
                let end = self.units(messaging, this)?.len();
                Self::splice(messaging, this, end..end, part)?
            }
            Editing::AppendFormat => {
                let format = string::utf8(&self.given_units(messaging, first)?).ok_or_else(argument)?;
                let bytes = self.format_string(cpu, &format, messaging)?;
                let part = string::from_utf8(&bytes).ok_or_else(argument)?;
                let end = self.units(messaging, this)?.len();
                Self::splice(messaging, this, end..end, part)?
            }
            Editing::Set => {
                let part = self.given_units(messaging, first)?;
                let end = self.units(messaging, this)?.len();
                Self::splice(messaging, this, 0..end, part)?
            }
            Editing::Insert => {
                let part = self.given_units(messaging, first)?;
                let at = index(second, self.units(messaging, this)?.len())?;
                Self::splice(messaging, this, at..at, part)?
            }
            Editing::Delete => {
                let range = within([first, second], self.units(messaging, this)?.len())?;
                Self::splice(messaging, this, range, Vec::new())?
            }
            Editing::Replace => {
                let part = self.given_units(messaging, cpu.reg(Reg::R8))?;
                let range = within([first, second], self.units(messaging, this)?.len())?;
                Self::splice(messaging, this, range, part)?
            }
            Editing::ReplaceAll => self.replace_all(messaging, cpu)?,
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `units` の `range` の部分の、新しい文字列。
    fn part(&mut self, messaging: &mut Messaging, units: &[u16], range: core::ops::Range<usize>) -> Result<u64, Stop> {
        let part = units.get(range).ok_or_else(argument)?.to_vec();
        self.made(messaging, part)
    }

    /// `NSMutableString` の `at` の `range` を `part` にする。答えは無い。
    fn splice(messaging: &mut Messaging, at: u64, range: core::ops::Range<usize>, part: Vec<u16>) -> Result<u64, Stop> {
        let units = messaging.strings.get_mut(&at).ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        if units.len().saturating_add(part.len()) > LONGEST || units.get(range.clone()).is_none() {
            return Err(argument());
        }
        units.splice(range, part);
        Ok(0)
    }

    /// `replaceOccurrencesOfString:withString:options:range:`。答えは置き換えた数。`NSRange` はレジスタに収まらず、
    /// 戻り先の次のスタックにある。
    fn replace_all(&mut self, messaging: &mut Messaging, cpu: &Cpu) -> Result<u64, Stop> {
        let (this, options) = (cpu.reg(Reg::Rdi), Options::from_bits(cpu.reg(Reg::R8)).ok_or_else(argument)?);
        let stack = cpu.reg(Reg::Rsp);
        let given = [self.pointer(stack.wrapping_add(8))?, self.pointer(stack.wrapping_add(16))?];
        let part = self.given_units(messaging, cpu.reg(Reg::Rdx))?;
        let other = self.given_units(messaging, cpu.reg(Reg::R10))?;
        let units = self.units(messaging, this)?;
        let range = within(given, units.len())?;
        let mut found = search::matches(units.get(range.clone()).ok_or_else(argument)?, &part, options).ok_or_else(argument)?;
        // (後ろから置き換えれば、前の位置は変わらない)
        found.sort_unstable();
        for &at in found.iter().rev() {
            let start = range.start.saturating_add(at);
            Self::splice(messaging, this, start..start.saturating_add(part.len()), other.clone())?;
        }
        Ok(len64(found.len()))
    }
}
