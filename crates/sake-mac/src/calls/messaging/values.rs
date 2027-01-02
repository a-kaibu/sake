//! `NSDictionary` と `NSAttributedString` の中身。オブジェクトはゲストのヒープに置き、中身はここが持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::library::Value;
use sake_mac_core::objc::objects::Objects;
use sake_num::len64;
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// 一つの値の中身。持っているオブジェクトは、値を手放すときに手放す。
#[derive(Clone, Debug)]
enum Held {
    /// 鍵と値の組。
    Dictionary(Vec<[u64; 2]>),
    /// 文字と属性の辞書 (無ければ 0)。
    Attributed { units: Vec<u16>, attributes: u64 },
}

/// 作った値。番地はオブジェクトの番地。
#[derive(Clone, Debug, Default)]
pub(super) struct Values(BTreeMap<u64, Held>);

impl Values {
    /// 手放すオブジェクト `at` の中身を捨て、持っていたオブジェクトを手放す。
    pub(super) fn forget(&mut self, at: u64, objects: &mut Objects) {
        match self.0.remove(&at) {
            Some(Held::Dictionary(pairs)) => {
                for held in pairs.into_iter().flatten() {
                    objects.autorelease(held);
                }
            }
            Some(Held::Attributed { attributes, .. }) if attributes != 0 => objects.autorelease(attributes),
            Some(Held::Attributed { .. }) | None => {}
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
            Value::DictionaryWithObject => {
                // (nil の値と鍵は例外になる。扱わない)
                if first == 0 || second == 0 {
                    return Err(argument());
                }
                let at = self.autoreleased(messaging, this, &[])?;
                messaging.objects.retain(first);
                messaging.objects.retain(second);
                messaging.values.0.insert(at, Held::Dictionary(vec![[second, first]]));
                at
            }
            Value::InitAttributed => {
                if first == 0 || (second != 0 && !matches!(messaging.values.0.get(&second), Some(Held::Dictionary(_)))) {
                    return Err(argument());
                }
                let units = self.units(messaging, first)?;
                if second != 0 {
                    messaging.objects.retain(second);
                }
                messaging.values.0.insert(this, Held::Attributed { units, attributes: second });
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
        match messaging.values.0.get(&at) {
            Some(Held::Attributed { units, .. }) => Ok(units),
            Some(Held::Dictionary(_)) | None => Err(receiver()),
        }
    }
}
