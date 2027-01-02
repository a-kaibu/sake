//! ランタイムの関数: ゲストの番地と名前を読み、表に聞いて答える。扱うのは記録した使い方と、そのほか嘘にならない答えだけ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::objc::library::{Named, Reflect};
use sake_mac_core::objc::weak::Reference;
use sake_mac_core::objc::{Declared, Unregistered, documented_by_root};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{LONGEST, Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end::{self, Name};

/// 登録していないクラスを渡された呼び出しの終わり。
const fn unregistered(Unregistered: Unregistered) -> Stop {
    unhandled(end::Messaging::Receiver)
}

/// システムのクラスの名前の接頭辞。その名前で登録の無いクラスは、実機にはあるので「無い」と答えられない。
const SYSTEM: [&[u8]; 7] = [b"NS", b"CA", b"CI", b"CF", b"QL", b"WK", b"_"];

/// ゲストに渡した `Method` の値と、指すメソッド。
#[derive(Clone, Default)]
pub(super) struct Handles {
    at: BTreeMap<(Declared, Vec<u8>), u64>,
    method: BTreeMap<u64, (Declared, Vec<u8>)>,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `function` を行い、答えを RAX に置く。
    ///
    /// # 契約
    /// - 拒む: 答えが嘘になる使い方 (実装の無いシステムのメソッドやクラス、ARC の変数への `object_setIvar`) は `Unsupported` @test(sake-mac::messaging runtime_questions_outside_the_records_stop)
    /// - 後: macOS と同じ答え @test(sake-mac::messaging the_runtime_answers_as_on_macos)
    pub(super) fn reflect_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, function: Reflect) -> Result<(), Stop> {
        let (first, second, third) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rsi), cpu.reg(Reg::Rdx));
        // (nil を聞いたら、何もせずに nil や 0 を答える関数)
        let asked_nil = match function {
            Reflect::Responds | Reflect::InstanceMethod | Reflect::InstanceVariable => first == 0 || second == 0,
            Reflect::ObjectClass | Reflect::SelectorString | Reflect::SetImplementation => first == 0,
            Reflect::ClassName | Reflect::Superclass | Reflect::IsMeta | Reflect::InstanceSize | Reflect::AddMethod | Reflect::ReplaceMethod | Reflect::IvarName | Reflect::IvarOffset | Reflect::GetIvar | Reflect::SetIvar | Reflect::FindClass | Reflect::RequiredClass | Reflect::MetaClass | Reflect::Selector | Reflect::SelectorName | Reflect::StoreWeak | Reflect::LoadWeak | Reflect::DestroyWeak => false,
        };
        if asked_nil {
            cpu.set_reg(Reg::Rax, 0);
            return Ok(());
        }
        let answer = match function {
            Reflect::ClassName | Reflect::Superclass | Reflect::IsMeta | Reflect::InstanceSize => self.class_question(messaging, function, first)?,
            Reflect::Responds => u64::from(self.answering(messaging, first, second)?.is_some()),
            Reflect::InstanceMethod => match self.answering(messaging, first, second)? {
                Some(method) => self.handle(messaging, method)?,
                None => 0,
            },
            Reflect::AddMethod | Reflect::ReplaceMethod => self.install(messaging, function, (first, second), third)?,
            Reflect::SetImplementation => {
                let (place, selector) = messaging.handles.method.get(&first).ok_or_else(|| unhandled(end::Messaging::Argument))?;
                messaging.runtime.replace(*place, selector, second).map_err(unregistered)?.absent(Absent::NotFound, 0)
            }
            Reflect::InstanceVariable => self.variable_named(messaging, first, second)?,
            Reflect::IvarName | Reflect::IvarOffset => self.variable_question(messaging, function, first)?,
            Reflect::GetIvar | Reflect::SetIvar => self.instance_variable(messaging, function, (first, second), third)?,
            Reflect::ObjectClass => match messaging.runtime.isa(first) {
                Some(meta) => meta,
                None => self.pointer(first)?,
            },
            Reflect::FindClass | Reflect::RequiredClass | Reflect::MetaClass => self.class_named(messaging, function, first)?,
            Reflect::Selector => {
                let name = self.name_at(first)?;
                self.selector_named(messaging, &name)?
            }
            // (セレクタは名前の文字列の番地)
            Reflect::SelectorName => {
                if first == 0 {
                    return Err(unhandled(end::Messaging::Argument));
                }
                first
            }
            Reflect::SelectorString => {
                let name = self.name_at(first)?;
                let text = std::str::from_utf8(&name).map_err(|_| unhandled(end::Messaging::Argument))?;
                self.made(messaging, text.encode_utf16().collect())?
            }
            Reflect::StoreWeak | Reflect::LoadWeak | Reflect::DestroyWeak => self.weak_call(messaging, function, first, second)?,
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `at` の名前。0 は扱わない。
    fn name_at(&mut self, at: u64) -> Result<Vec<u8>, Stop> {
        if at == 0 {
            return Err(unhandled(end::Messaging::Argument));
        }
        self.string(at, LONGEST)
    }

    fn class_question(&mut self, messaging: &mut Messaging, function: Reflect, class: u64) -> Result<u64, Stop> {
        let unknown = || unhandled(end::Messaging::Receiver);
        if class == 0 {
            return if function == Reflect::ClassName { self.selector_named(messaging, b"nil") } else { Ok(0) };
        }
        let runtime = &messaging.runtime;
        if function == Reflect::Superclass {
            return Ok(runtime.superclass(class).map_err(unregistered)?.absent(Absent::Empty, 0));
        }
        if function == Reflect::IsMeta {
            return Ok(u64::from(runtime.is_meta(class)));
        }
        if function == Reflect::InstanceSize {
            return runtime.aligned_size(class).ok_or_else(unknown);
        }
        // (中身の同じ文字列を指せばよいので、セレクタと同じ置き場にする)
        let name = runtime.class_name(class).ok_or_else(unknown)?.to_vec();
        self.selector_named(messaging, &name)
    }

    /// `class` の表の `selector` を持たないという答えが嘘になるなら止める。
    fn refuse_if_unknown(messaging: &Messaging, class: u64, selector: &[u8]) -> Result<(), Stop> {
        let runtime = &messaging.runtime;
        let root = runtime.meta(messaging.object).into_iter().chain([messaging.object]).collect::<Vec<_>>();
        if runtime.inherits_any(class, &messaging.framework) || (runtime.inherits_any(class, &root) && documented_by_root(selector)) {
            return Err(unhandled(end::Messaging::Framework(Name::new(selector))));
        }
        Ok(())
    }

    /// `class` のオブジェクトが `selector` (番地) を受けるメソッド。
    fn answering(&mut self, messaging: &Messaging, class: u64, selector: u64) -> Result<Option<(Declared, Vec<u8>)>, Stop> {
        let selector = self.string(selector, LONGEST)?;
        let found = messaging.runtime.declaring(class, &selector);
        if found.is_none() {
            Self::refuse_if_unknown(messaging, class, &selector)?;
        }
        Ok(found.map(|place| (place, selector)))
    }

    /// `method` の `Method` の値 (同じメソッドは同じ値)。
    fn handle(&mut self, messaging: &mut Messaging, method: (Declared, Vec<u8>)) -> Result<u64, Stop> {
        if let Some(at) = messaging.handles.at.get(&method) {
            return Ok(*at);
        }
        let at = self.allocate(8)?;
        if at == 0 {
            return Err(Stop::Errno(crate::calls::NO_MEMORY));
        }
        messaging.handles.at.insert((method.0, method.1.clone()), at);
        messaging.handles.method.insert(at, method);
        Ok(at)
    }

    /// `class_addMethod` (足したか) と `class_replaceMethod` (前の実装)。
    fn install(&mut self, messaging: &mut Messaging, function: Reflect, (class, selector): (u64, u64), imp: u64) -> Result<u64, Stop> {
        if class == 0 || selector == 0 || imp == 0 {
            return Err(unhandled(end::Messaging::Argument));
        }
        let selector = self.string(selector, LONGEST)?;
        let place = messaging.runtime.own_table(class).ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        let had = messaging.runtime.declared_at(place, &selector).is_some();
        // (自分の表に無くても実機ではあるかもしれないのは、フレームワークのクラスとルートのクラス)
        if !had && (messaging.framework.contains(&class) || (place.class == messaging.object && documented_by_root(&selector))) {
            return Err(unhandled(end::Messaging::Framework(Name::new(&selector))));
        }
        if function == Reflect::AddMethod && had {
            return Ok(0);
        }
        let old = messaging.runtime.replace(place, &selector, imp).map_err(unregistered)?.absent(Absent::NotFound, 0);
        Ok(if function == Reflect::AddMethod { 1 } else { old })
    }

    fn variable_named(&mut self, messaging: &Messaging, class: u64, name: u64) -> Result<u64, Stop> {
        let name = self.string(name, LONGEST)?;
        let found = messaging.runtime.variable(class, &name);
        // (フレームワークのクラスと `isa` の変数は、実機にはある)
        if found.is_none() && !messaging.runtime.is_meta(class) && (name == b"isa" || messaging.runtime.inherits_any(class, &messaging.framework)) {
            return Err(unhandled(end::Messaging::Framework(Name::new(&name))));
        }
        Ok(found.absent(Absent::NotFound, 0))
    }

    fn variable_question(&mut self, messaging: &mut Messaging, function: Reflect, variable: u64) -> Result<u64, Stop> {
        if variable == 0 {
            return Ok(0);
        }
        let (name, offset) = messaging.runtime.variable_at(variable).ok_or_else(|| unhandled(end::Messaging::Argument))?;
        if function == Reflect::IvarOffset {
            return Ok(u64::from(offset));
        }
        let name = name.to_vec();
        self.selector_named(messaging, &name)
    }

    /// `object_getIvar` と `object_setIvar`。
    fn instance_variable(&mut self, messaging: &Messaging, function: Reflect, (object, variable): (u64, u64), value: u64) -> Result<u64, Stop> {
        if object == 0 || variable == 0 {
            return Ok(0);
        }
        let (_, offset) = messaging.runtime.variable_at(variable).ok_or_else(|| unhandled(end::Messaging::Argument))?;
        let at = object.wrapping_add(u64::from(offset));
        if function == Reflect::GetIvar {
            return self.pointer(at);
        }
        // (ARC の変数への書き込みは、変数の持ち方に合わせて retain や弱い参照にする: 測っていない)
        let isa = self.pointer(object)?;
        if messaging.runtime.lookup(isa, Named::Destruct.name()).is_some() {
            return Err(unhandled(end::Messaging::Argument));
        }
        self.give(at, &value.to_le_bytes())?;
        Ok(0)
    }

    fn class_named(&mut self, messaging: &Messaging, function: Reflect, name: u64) -> Result<u64, Stop> {
        let name = self.name_at(name)?;
        let Some(class) = messaging.runtime.named(&name) else {
            let system = SYSTEM.iter().any(|prefix| name.starts_with(prefix));
            // (`objc_getRequiredClass` の無いクラスは objc4 が行を書いて終わる: 測っていない)
            if system || function == Reflect::RequiredClass {
                return Err(unhandled(end::Messaging::Framework(Name::new(&name))));
            }
            return Ok(0);
        };
        if function == Reflect::MetaClass { messaging.runtime.meta(class).ok_or_else(|| unhandled(end::Messaging::Receiver)) } else { Ok(class) }
    }

    /// 弱い参照の関数。
    fn weak_call(&mut self, messaging: &mut Messaging, function: Reflect, place: u64, value: u64) -> Result<u64, Stop> {
        if function == Reflect::DestroyWeak {
            messaging.weak.store(Reference { place, object: 0 });
            return Ok(0);
        }
        if function == Reflect::StoreWeak {
            // (片付けている途中のオブジェクトを指すと objc4 は止まる: 測っていない)
            if messaging.objects.dying(value) {
                return Err(unhandled(end::Messaging::Argument));
            }
            self.give(place, &value.to_le_bytes())?;
            messaging.weak.store(Reference { place, object: value });
            return Ok(value);
        }
        let value = self.pointer(place)?;
        if value == 0 || messaging.objects.dying(value) {
            return Ok(0);
        }
        // (`retain` を定め直したクラスは、その実装が呼ばれる: 測っていない)
        let isa = self.pointer(value)?;
        if [Named::Retain, Named::Autorelease].iter().any(|named| messaging.runtime.declaring(isa, named.name()).is_some_and(|found| found.class != messaging.object)) {
            return Err(unhandled(end::Messaging::Argument));
        }
        messaging.objects.retain(value);
        messaging.objects.autorelease(value);
        Ok(value)
    }
}
