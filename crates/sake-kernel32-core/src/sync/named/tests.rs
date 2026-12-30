use kome::{Kernel, ProcessId, SignalSpec};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Va;

use super::*;
use crate::testing::Bytes;

pub(crate) struct World {
    pub(crate) bytes: Bytes,
    handles: Handles,
    objects: Objects,
    pub(crate) kernel: Kernel,
    pub(crate) process: ProcessId,
    mutexes: BTreeMap<MutexKey, ObjectId>,
    forgotten: Vec<Shared>,
    pub(crate) mappings: crate::mapping::calls::tests::Table,
}

impl Default for World {
    fn default() -> Self {
        let (kernel, process) = crate::testing::process();
        Self { bytes: Bytes::default(), handles: Handles::default(), objects: Objects::default(), kernel, process, mutexes: BTreeMap::default(), forgotten: Vec::new(), mappings: crate::mapping::calls::tests::Table::default() }
    }
}

impl Namespace for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.bytes)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn handles(&mut self) -> &mut Handles {
        &mut self.handles
    }

    fn objects(&mut self) -> &mut Objects {
        &mut self.objects
    }

    fn create_signal(&mut self, mode: SignalMode, most: u64, start: u64) -> Result<Option<ObjectId>, Halt> {
        Ok(self.kernel.create_object(self.process, SignalSpec::new(mode, most).starting_at(start)).ok())
    }

    fn make_mutex(&mut self, _: bool) -> Result<Option<MutexKey>, Halt> {
        let signal = self.create_signal(SignalMode::Consume, 1, 1)?.ok_or(state("合図が取れない"))?;
        let key = self.mutexes_key();
        self.mutexes.insert(key, signal);
        Ok(Some(key))
    }

    fn make_timer(&mut self, mode: SignalMode, _: bool) -> Result<Option<ObjectId>, Halt> {
        self.create_signal(mode, 1, 0)
    }

    fn mutex_signal(&mut self, key: MutexKey) -> Result<ObjectId, Halt> {
        self.mutexes.get(&key).copied().ok_or(state("mutex が無い"))
    }

    fn retain(&mut self, signal: ObjectId) -> Result<bool, Halt> {
        Ok(self.kernel.retain_object(self.process, signal).is_ok())
    }

    fn release(&mut self, signal: ObjectId) -> Result<(), Halt> {
        self.kernel.release_object(self.process, signal)?;
        Ok(())
    }

    fn forget(&mut self, shared: Shared) -> Result<(), Halt> {
        self.forgotten.push(shared);
        Ok(())
    }
}

impl World {
    fn mutexes_key(&mut self) -> MutexKey {
        let mut table = crate::sync::Mutexes::default();
        let mut key = None;
        for _ in 0..=self.mutexes.len() {
            key = table.add(crate::wait::mutex::Mutex::new(self.kernel.create_object(self.process, SignalSpec::new(SignalMode::Consume, 1)).unwrap(), None));
        }
        key.unwrap()
    }
}

fn recipes() -> impl Strategy<Value = Recipe> {
    prop_oneof![
        any::<(bool, bool)>().prop_map(|(manual, set)| Recipe::Event { mode: mode(manual), set }),
        (0_u32..3, 1_u32..4).prop_map(|(first, extra)| Recipe::Semaphore { first, most: first.saturating_add(extra) }),
        any::<bool>().prop_map(|held| Recipe::Mutex { held }),
        any::<bool>().prop_map(|fine| Recipe::Timer { mode: SignalMode::Consume, fine }),
    ]
}

const NAME: u32 = 0x1000;

proptest! {
    /// 名前は最後のハンドルを閉じるまで残り、同じ種類を作ると ERROR_ALREADY_EXISTS、違う種類は作れず開けもしない。
    #[test]
    fn a_name_lives_until_its_last_handle(recipe in recipes(), other in recipes(), opens in 0_usize..3) {
        let mut world = World::default();
        world.bytes.put(NAME, b"thing\0");
        let asked = AccessMask(recipe.kind().all());
        let creation = |recipe: Recipe| Creation { name: NameAt::Ansi(Va::new(NAME)), recipe, asked: AccessMask(recipe.kind().all()), inherited: false };
        let opening = |kind| Opening { name: NameAt::Ansi(Va::new(NAME)), kind, asked, inherited: true };
        let first = create(&mut world, creation(recipe)).unwrap();
        prop_assert_eq!(first.error, Some(WinError::SUCCESS));
        let mut handles = vec![Handle(first.value)];
        let again = create(&mut world, creation(other)).unwrap();
        if other.kind() == recipe.kind() {
            prop_assert_eq!(again.error, Some(WinError::ALREADY_EXISTS));
            handles.push(Handle(again.value));
        } else {
            prop_assert_eq!(again.value, 0);
            prop_assert_eq!(open(&mut world, opening(other.kind())).unwrap().value, 0);
        }
        for _ in 0..opens {
            handles.push(Handle(open(&mut world, opening(recipe.kind())).unwrap().value));
        }
        let name = ObjectName { global: false, text: "thing".encode_utf16().collect() };
        let shared = world.objects.find(&name).unwrap();
        prop_assert!(signal(&mut world, shared).is_ok());
        prop_assert!(another(&mut world, shared, Rights::created(recipe.kind(), asked)).unwrap().is_some());
        close(&mut world, shared).unwrap();
        for (at, _) in handles.iter().enumerate() {
            prop_assert!(world.objects.find(&name).is_some());
            prop_assert!(world.forgotten.is_empty());
            close(&mut world, shared).unwrap();
            prop_assert_eq!(at.saturating_add(1) < handles.len(), world.objects.find(&name).is_some());
        }
        prop_assert_eq!(world.forgotten.len(), 1);
        prop_assert_eq!(open(&mut world, opening(recipe.kind())).unwrap().error, Some(WinError::FILE_NOT_FOUND));
    }
}
