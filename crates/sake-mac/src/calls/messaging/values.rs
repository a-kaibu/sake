//! `NSArray`・`NSDictionary`・`NSAttributedString` の中身。オブジェクトはゲストのヒープに置き、中身はここが持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::Value;
use sake_mac_core::foundation::numeral::Numeral;
use sake_mac_core::objc::objects::Objects;
use sake_num::len64;
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use std::collections::VecDeque;
use sake_x64::{Cpu, Reg};

use super::sets::Member;
use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 辞書の一組。鍵は文字列で、中身で比べる。
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) key: u64,
    pub(super) units: Vec<u16>,
    pub(super) value: u64,
}

/// 一つの値の中身。持っているオブジェクトは、値を手放すときに手放す。
#[derive(Clone, Debug)]
pub(super) enum Held {
    /// 並び。
    Array(Vec<u64>),
    /// 鍵と値の組。
    Dictionary(Vec<Entry>),
    /// 文字と属性の辞書 (無ければ 0)。
    Attributed { units: Vec<u16>, attributes: u64 },
    /// `NSNumber` の値。
    Number(Numeral),
    /// 集合の物。
    Set(Vec<Member>),
}

/// 作った値。番地はオブジェクトの番地。
#[derive(Clone, Debug, Default)]
pub(super) struct Values {
    pub(super) held: BTreeMap<u64, Held>,
    /// 中身から外して、まだ手放していないオブジェクト。外した順。
    pub(super) dropped: VecDeque<u64>,
    /// 作った集合に、まだ入れていない物。
    pub(super) pending: BTreeMap<u64, VecDeque<u64>>,
}

impl Values {
    /// 配列 `at` の中身。
    pub(super) fn array(&self, at: u64) -> Option<&[u64]> {
        match self.held.get(&at) {
            Some(Held::Array(objects)) => Some(objects),
            Some(Held::Dictionary(_) | Held::Attributed { .. } | Held::Number(_) | Held::Set(_)) | None => None,
        }
    }

    /// 手放すオブジェクト `at` の中身を捨て、持っていたオブジェクトを手放す。
    pub(super) fn forget(&mut self, at: u64, objects: &mut Objects) {
        self.pending.remove(&at);
        match self.held.remove(&at) {
            Some(Held::Array(held)) => {
                for object in held {
                    objects.autorelease(object);
                }
            }
            Some(Held::Dictionary(entries)) => {
                for entry in entries {
                    objects.autorelease(entry.key);
                    objects.autorelease(entry.value);
                }
            }
            Some(Held::Attributed { attributes, .. }) if attributes != 0 => objects.autorelease(attributes),
            Some(Held::Set(members)) => {
                for member in members {
                    objects.autorelease(member.object);
                }
            }
            Some(Held::Attributed { .. } | Held::Number(_)) | None => {}
        }
    }
}

const fn argument() -> Stop {
    unhandled(end::Messaging::Argument)
}

const fn receiver() -> Stop {
    unhandled(end::Messaging::Receiver)
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行い、答えを RAX に置く。
    pub(super) fn value_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Value) -> Result<(), Stop> {
        let (this, first, second) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let answer = match method {
            Value::InitAttributed => {
                if first == 0 || (second != 0 && !matches!(messaging.values.held.get(&second), Some(Held::Dictionary(_)))) {
                    return Err(argument());
                }
                let units = self.units(messaging, first)?;
                if second != 0 {
                    messaging.objects.retain(second);
                }
                messaging.values.held.insert(this, Held::Attributed { units, attributes: second });
                this
            }
            Value::AttributedString => {
                let units = Self::attributed(messaging, this)?.to_vec();
                self.made(messaging, units)?
            }
            Value::AttributedLength => len64(Self::attributed(messaging, this)?.len()),
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// 属性つきの文字列 `at` の文字。
    pub(super) fn attributed(messaging: &Messaging, at: u64) -> Result<&[u16], Stop> {
        match messaging.values.held.get(&at) {
            Some(Held::Attributed { units, .. }) => Ok(units),
            Some(Held::Dictionary(_) | Held::Array(_) | Held::Number(_) | Held::Set(_)) | None => Err(receiver()),
        }
    }
}
