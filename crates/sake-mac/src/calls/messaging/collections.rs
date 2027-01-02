//! `NSArray` と `NSDictionary` の呼び出し。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::Collection;
use sake_num::{Absent, OrAbsent as _, len64};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::values::{Entry, Held};
use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// `arrayWithObjects:` の引数の数の上限。
const ARGUMENTS_MOST: u64 = 1024;

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

const fn receiver() -> Stop {
    unhandled(end::Messaging::Receiver)
}

/// `at` の配列の中身。
fn items(messaging: &mut Messaging, at: u64) -> Result<&mut Vec<u64>, Stop> {
    match messaging.values.held.get_mut(&at) {
        Some(Held::Array(objects)) => Ok(objects),
        Some(Held::Dictionary(_) | Held::Attributed { .. } | Held::Number(_) | Held::Set(_)) | None => Err(receiver()),
    }
}

/// `at` の辞書の組。
fn entries(messaging: &mut Messaging, at: u64) -> Result<&mut Vec<Entry>, Stop> {
    match messaging.values.held.get_mut(&at) {
        Some(Held::Dictionary(entries)) => Ok(entries),
        Some(Held::Array(_) | Held::Attributed { .. } | Held::Number(_) | Held::Set(_)) | None => Err(receiver()),
    }
}

/// 並びの中の場所。
fn place(index: u64, objects: &[u64]) -> Result<usize, Stop> {
    usize::try_from(index).ok().filter(|&index| index < objects.len()).ok_or_else(argument)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行い、答えを RAX に置く。受け手は RDI、引数は RDX と R10 (呼び口で RCX から移した)。
    pub(super) fn collection_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Collection) -> Result<(), Stop> {
        let (this, first, second) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let answer = match method {
            Collection::NewArray => self.fresh(messaging, this, Held::Array(Vec::new()))?,
            Collection::NewDictionary => self.fresh(messaging, this, Held::Dictionary(Vec::new()))?,
            Collection::InitArray => {
                messaging.values.held.insert(this, Held::Array(Vec::new()));
                this
            }
            Collection::InitDictionary => {
                messaging.values.held.insert(this, Held::Dictionary(Vec::new()));
                this
            }
            Collection::ArrayWithObject => {
                // (nil は例外になる。扱わない)
                if first == 0 {
                    return Err(argument());
                }
                messaging.objects.retain(first);
                self.fresh(messaging, this, Held::Array(vec![first]))?
            }
            Collection::ArrayWithObjects => {
                let objects = self.listed_objects(cpu)?;
                for &object in &objects {
                    messaging.objects.retain(object);
                }
                self.fresh(messaging, this, Held::Array(objects))?
            }
            Collection::DictionaryWithObject => {
                let at = self.fresh(messaging, this, Held::Dictionary(Vec::new()))?;
                self.put_entry(messaging, at, [second, first])?;
                at
            }
            Collection::Count => match messaging.values.held.get(&this) {
                Some(Held::Array(objects)) => len64(objects.len()),
                Some(Held::Dictionary(entries)) => len64(entries.len()),
                Some(Held::Attributed { .. } | Held::Number(_) | Held::Set(_)) | None => return Err(receiver()),
            },
            Collection::ObjectAt => {
                let objects = items(messaging, this)?;
                let at = place(first, objects)?;
                objects.get(at).copied().ok_or_else(argument)?
            }
            Collection::First => items(messaging, this)?.first().copied().absent(Absent::Empty, 0),
            Collection::Last => items(messaging, this)?.last().copied().absent(Absent::Empty, 0),
            Collection::Add | Collection::Insert => {
                let count = items(messaging, this)?.len();
                let index = if method == Collection::Add { Some(count) } else { usize::try_from(second).ok().filter(|&index| index <= count) };
                let index = index.filter(|_| first != 0).ok_or_else(argument)?;
                messaging.objects.retain(first);
                items(messaging, this)?.insert(index, first);
                0
            }
            Collection::Replace => {
                Self::replace_item(messaging, this, [first, second])?;
                0
            }
            Collection::SetAt => {
                // (末尾の次の添字は足す)
                if usize::try_from(second).ok() == Some(items(messaging, this)?.len()) && first != 0 {
                    messaging.objects.retain(first);
                    items(messaging, this)?.push(first);
                } else {
                    Self::replace_item(messaging, this, [second, first])?;
                }
                0
            }
            Collection::RemoveAt | Collection::RemoveLast => {
                let objects = items(messaging, this)?;
                let index = if method == Collection::RemoveAt { first } else { len64(objects.len()).checked_sub(1).ok_or_else(argument)? };
                let index = place(index, objects)?;
                let old = objects.remove(index);
                messaging.values.dropped.push_back(old);
                0
            }
            Collection::RemoveAll => {
                let dropped: Vec<u64> = match messaging.values.held.get_mut(&this) {
                    Some(Held::Array(objects)) => core::mem::take(objects),
                    Some(Held::Dictionary(entries)) => core::mem::take(entries).into_iter().flat_map(|entry| [entry.key, entry.value]).collect(),
                    // (`init` していないオブジェクトの解放)
                    Some(Held::Set(members)) => core::mem::take(members).into_iter().map(|member| member.object).collect(),
                    Some(Held::Attributed { .. } | Held::Number(_)) | None => Vec::new(),
                };
                messaging.values.dropped.extend(dropped);
                0
            }
            Collection::Lookup => {
                let units = self.given_units(messaging, first)?;
                entries(messaging, this)?.iter().find(|entry| entry.units == units).map(|entry| entry.value).absent(Absent::NotFound, 0)
            }
            Collection::Set => {
                // (nil の値は例外になる。扱わない)
                if first == 0 {
                    return Err(argument());
                }
                self.put_entry(messaging, this, [second, first])?;
                0
            }
            Collection::SetKeyed => {
                // (添字で nil を入れると、鍵を外す)
                if first == 0 {
                    self.remove_entry(messaging, this, second)?;
                } else {
                    self.put_entry(messaging, this, [second, first])?;
                }
                0
            }
            Collection::RemoveKey => {
                self.remove_entry(messaging, this, first)?;
                0
            }
            Collection::Dropped => messaging.values.dropped.pop_front().absent(Absent::Empty, 0),
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// 中身が `held` の、クラス `isa` の自動解放するオブジェクト。
    pub(super) fn fresh(&mut self, messaging: &mut Messaging, isa: u64, held: Held) -> Result<u64, Stop> {
        let at = self.autoreleased(messaging, isa, &[])?;
        messaging.values.held.insert(at, held);
        Ok(at)
    }

    /// 中身が `objects` の自動解放する `NSArray`。配列は中のオブジェクトを持つ。
    pub(super) fn array(&mut self, messaging: &mut Messaging, objects: Vec<u64>) -> Result<u64, Stop> {
        let isa = messaging.text.ok_or_else(receiver)?.array();
        for &object in &objects {
            messaging.objects.retain(object);
        }
        self.fresh(messaging, isa, Held::Array(objects))
    }

    /// 引数の文字列 `at` の文字。nil は例外になり、文字列でないものは扱わない。
    pub(super) fn given_units(&mut self, messaging: &Messaging, at: u64) -> Result<Vec<u16>, Stop> {
        if at == 0 {
            return Err(argument());
        }
        self.units(messaging, at)
    }

    /// `[index, object]`: 配列 `at` の `index` を `object` にして、前のものを手放す。
    fn replace_item(messaging: &mut Messaging, at: u64, [index, object]: [u64; 2]) -> Result<(), Stop> {
        let objects = items(messaging, at)?;
        let index = place(index, objects)?;
        if object == 0 {
            return Err(argument());
        }
        messaging.objects.retain(object);
        let old = items(messaging, at)?.get_mut(index).map(|held| core::mem::replace(held, object)).ok_or_else(argument)?;
        messaging.values.dropped.push_back(old);
        Ok(())
    }

    /// `[key, value]`: 辞書 `at` の鍵の値を `value` にする。ある鍵なら、鍵は前のままで前の値を手放す。
    fn put_entry(&mut self, messaging: &mut Messaging, at: u64, [key, value]: [u64; 2]) -> Result<(), Stop> {
        let units = self.given_units(messaging, key)?;
        if value == 0 {
            return Err(argument());
        }
        messaging.objects.retain(value);
        let found = entries(messaging, at)?.iter_mut().find(|entry| entry.units == units).map(|entry| core::mem::replace(&mut entry.value, value));
        if let Some(old) = found {
            messaging.values.dropped.push_back(old);
        } else {
            // (鍵は写しを持つ)
            let key = self.fixed(messaging, key)?;
            messaging.objects.retain(key);
            entries(messaging, at)?.push(Entry { key, units, value });
        }
        Ok(())
    }

    /// 辞書 `at` から鍵 `key` を外す。無ければ何もしない。
    fn remove_entry(&mut self, messaging: &mut Messaging, at: u64, key: u64) -> Result<(), Stop> {
        let units = self.given_units(messaging, key)?;
        let held = entries(messaging, at)?;
        if let Some(index) = held.iter().position(|entry| entry.units == units) {
            let entry = held.remove(index);
            messaging.values.dropped.extend([entry.key, entry.value]);
        }
        Ok(())
    }

    /// nil で終わる可変長の引数: RDX、R10 (呼び口で RCX から移した)、R8、R9、続きはスタック。
    pub(super) fn listed_objects(&mut self, cpu: &Cpu) -> Result<Vec<u64>, Stop> {
        let mut objects = Vec::new();
        for index in 0..ARGUMENTS_MOST {
            let object = match index {
                0 => cpu.reg(Reg::Rdx),
                1 => cpu.reg(Reg::R10),
                2 => cpu.reg(Reg::R8),
                3 => cpu.reg(Reg::R9),
                // (スタックの先頭は戻り先)
                _ => self.pointer(cpu.reg(Reg::Rsp).wrapping_add(index.wrapping_sub(3).wrapping_mul(8)))?,
            };
            if object == 0 {
                return Ok(objects);
            }
            objects.push(object);
        }
        Err(argument())
    }
}
