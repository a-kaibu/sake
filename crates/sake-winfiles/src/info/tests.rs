//! 情報の関数の試験: 決めた時刻は読み返せ、扱えないハンドルは何も書かない。

use proptest::prelude::*;
use sake_host::FoldedPath;
use sake_kernel32_core::files::attributes::Marks;
use sake_kernel32_core::sync::EndKey;
use sake_winapi::args::{DataLength, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::testing::{CONSOLE_LESS as UNKNOWN, FILE, NUL, World};

impl Informing for World {
    fn marks(&mut self, _: &FoldedPath) -> Option<Marks> {
        None
    }

    fn now(&mut self) -> u64 {
        1000
    }

    fn links(&mut self, _: &FoldedPath) -> Result<Option<u32>, Halt> {
        Ok(None)
    }

    fn watched(&self) -> bool {
        self.watched
    }

    fn pipe_number(&self, _: EndKey) -> Option<u64> {
        None
    }
}

proptest! {
    /// 決めた時刻は読み返せ、情報の長さはファイルの長さ。
    #[test]
    fn set_times_are_read_back(created in 1_u64..1 << 62, written in 1_u64..1 << 62, length in 0_u64..1 << 40) {
        let mut world = World::new(length);
        world.memory.extend(created.to_le_bytes().iter().zip(0x100_u32..).map(|(&byte, at)| (at, byte)));
        world.memory.extend(written.to_le_bytes().iter().zip(0x108_u32..).map(|(&byte, at)| (at, byte)));
        let set = set_file_time(&mut world, (Handle(FILE), Va::new(0x100), Va::new(0), Va::new(0x108))).unwrap();
        prop_assert_eq!(set, Answer::new(1));
        let got = get_file_time(&mut world, (Handle(FILE), Va::new(0x200), Va::new(0), Va::new(0x208))).unwrap();
        prop_assert_eq!(got, Answer::new(1));
        prop_assert_eq!(world.words(0x200), created);
        prop_assert_eq!(world.words(0x208), written);
        let info = get_file_information_by_handle(&mut world, (Handle(FILE), Va::new(0x300))).unwrap();
        prop_assert_eq!(info, Answer::new(1));
        prop_assert_eq!(world.words(0x320) & 0xFFFF_FFFF, length >> 32);
        let held = opened(&mut world, Handle(FILE), WinError::INVALID_FUNCTION).unwrap().unwrap();
        prop_assert_eq!(held.times, [created, held.times[1], written]);
    }

    /// 測っていない時刻と、変化を待つ者がいる間の時刻の変更は扱わない。
    #[test]
    fn unmeasured_times_are_refused(time in 1_u64 << 63..u64::MAX) {
        prop_assert!(wish(time).is_err());
        let mut world = World::new(1);
        world.watched = true;
        let refused = set_file_time(&mut world, (Handle(FILE), Va::new(0), Va::new(0), Va::new(0)));
        prop_assert!(refused.is_err());
    }

    /// NUL と無いハンドルは何も書かずに失敗する。
    #[test]
    fn other_handles_write_nothing(handle in prop::sample::select(vec![NUL, UNKNOWN])) {
        let mut world = World::new(1);
        let info = get_file_information_by_handle(&mut world, (Handle(handle), Va::new(0x300))).unwrap();
        prop_assert_eq!(info.value, 0);
        let time = get_file_time(&mut world, (Handle(handle), Va::new(0x200), Va::new(0), Va::new(0))).unwrap();
        prop_assert_eq!(time.value, 0);
        prop_assert!(world.memory.is_empty());
    }

    /// パイプでないハンドルの名前は扱わない。
    #[test]
    fn names_are_for_pipes_only(size in 0_u32..16) {
        let mut world = World::new(1);
        let asked = get_file_information_by_handle_ex(&mut world, (Handle(NUL), Number(2), Va::new(0x400), DataLength(size)));
        prop_assert!(asked.is_err());
    }
}

proptest! {
    /// 欄のバイトは各々のリトルエンディアンの並び。
    #[test]
    fn fields_are_little_endian(fields in prop::collection::vec(any::<u32>(), 0..16)) {
        let bytes = layout::bytes_of(&fields);
        prop_assert_eq!(bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect::<Vec<_>>(), fields);
    }
}
