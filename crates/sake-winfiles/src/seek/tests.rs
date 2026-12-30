//! 位置の試験: 動かした位置は読み返せ、拒む移動は位置を変えない。

use proptest::prelude::*;
use sake_host::{FileToken, HostPath};
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::sync::EndKey;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Handle, Offset, SeekOrigin};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::files::{Access, Files, Opening, Share};

const FILE: u32 = 4;
const NUL: u32 = 8;
const CONSOLE_LESS: u32 = 12;

struct World {
    files: Files,
    key: FileKey,
    null: u64,
    memory: BTreeMap<u32, u8>,
}

impl World {
    fn new(length: u64) -> Self {
        let mut files = Files::default();
        let opening = Opening { access: Access { read: true, ..Access::WRITE }, share: Share::ALL, vanishes: false };
        let key = files.insert(FileToken(1), HostPath::new(Vec::new()).folded(), opening, length);
        World { files, key, null: 0, memory: BTreeMap::new() }
    }

    fn words(&self, at: u32) -> u64 {
        u64::from_le_bytes(core::array::from_fn(|n| self.memory.get(&at.saturating_add(u32::try_from(n).unwrap_or_default())).copied().unwrap_or(0)))
    }
}

impl sake_winapi::guest::Memory for World {
    fn load(&mut self, _: kome::ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        crate::testing::load(&self.memory, at, into);
        Ok(())
    }

    fn store(&mut self, _: kome::ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        crate::testing::store(&mut self.memory, at, bytes);
        Ok(())
    }

    fn writable(&mut self, _: kome::ProcessId, _: Va, _: usize) -> Result<(), Halt> {
        Ok(())
    }
}

impl Seeking for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(self)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        match handle.0 {
            FILE => Some(Object::File(self.key)),
            NUL => Some(Object::Null),
            _ => None,
        }
    }

    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn pipe_busy(&self, _: EndKey) -> bool {
        false
    }

    fn pipe_extent(&self, _: EndKey) -> Option<(u64, Result<u64, WinError>)> {
        None
    }

    fn pipe_seek(&mut self, _: EndKey, _: u64) {}

    fn pipe_sized(&mut self, _: EndKey) -> Result<(), Halt> {
        Ok(())
    }

    fn null_position(&mut self) -> &mut u64 {
        &mut self.null
    }
}

fn position(world: &mut World, handle: u32) -> u64 {
    let answer = set_file_pointer_ex(world, (Handle(handle), LargeInteger(0), Va::new(0x100), SeekOrigin(1))).unwrap();
    assert_eq!(answer, Answer::new(1));
    world.words(0x100)
}

proptest! {
    /// 動いた先の位置は FILE_CURRENT で読み返せて、長さは変わらない。失敗は位置を変えない。
    #[test]
    fn moving_is_read_back(length in 0_u64..0x1000, start in 0_u32..0x1000, delta in -0x2000_i32..0x2000, origin in 0_u32..4, handle in prop::sample::select(vec![FILE, NUL])) {
        let mut world = World::new(length);
        set_file_pointer(&mut world, (Handle(handle), Offset(start), Va::new(0), SeekOrigin(0))).unwrap();
        prop_assert_eq!(position(&mut world, handle), u64::from(start));
        let base = match origin {
            0 => Some(0),
            1 => Some(u64::from(start)),
            2 => Some(if handle == FILE { length } else { 0 }),
            _ => None,
        };
        let target = base.and_then(|base| base.checked_add_signed(i64::from(delta)));
        let low = u32::from_le_bytes(delta.to_le_bytes());
        let answer = set_file_pointer(&mut world, (Handle(handle), Offset(low), Va::new(0), SeekOrigin(origin))).unwrap();
        if let Some(target) = target {
            prop_assert_eq!(u64::from(answer.value), target);
            prop_assert_eq!(position(&mut world, handle), target);
        } else {
            prop_assert_eq!(answer.value, u32::MAX);
            prop_assert_eq!(position(&mut world, handle), u64::from(start));
        }
        let size = get_file_size(&mut world, (Handle(handle), Va::new(0))).unwrap();
        prop_assert_eq!(u64::from(size.value), if handle == FILE { length } else { 0 });
        let kind = get_file_type(&mut world, (Handle(handle),)).unwrap();
        prop_assert_eq!(kind.value, if handle == FILE { 1 } else { 2 });
    }

    /// 上の半分の指し先があれば 64 ビットの位置を書く。
    #[test]
    fn high_halves_round_trip(high in 0_u32..0x10, low: u32) {
        let mut world = World::new(0);
        world.memory.extend(high.to_le_bytes().iter().enumerate().map(|(n, &byte)| (0x200_u32.saturating_add(u32::try_from(n).unwrap_or_default()), byte)));
        let answer = set_file_pointer(&mut world, (Handle(FILE), Offset(low), Va::new(0x200), SeekOrigin(0))).unwrap();
        prop_assert_eq!(answer.value, low);
        prop_assert_eq!(position(&mut world, FILE), u64::from(low) | u64::from(high) << 32);
        let ex = get_file_size_ex(&mut world, (Handle(FILE), Va::new(0x300))).unwrap();
        prop_assert_eq!(ex, Answer::new(1));
        prop_assert_eq!(world.words(0x300), 0);
    }

    /// 扱えないハンドルは ERROR_INVALID_HANDLE。
    #[test]
    fn unknown_handles_are_refused(method in 0_u32..3) {
        let mut world = World::new(1);
        let answer = set_file_pointer(&mut world, (Handle(CONSOLE_LESS), Offset(0), Va::new(0), SeekOrigin(method))).unwrap();
        prop_assert_eq!(answer, Answer::fail(WinError::INVALID_HANDLE, u32::MAX));
        prop_assert_eq!(target(&mut world, Handle(CONSOLE_LESS)), Ok(Target::Fail(WinError::INVALID_HANDLE)));
    }
}
