//! MCI の状態の表。

use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_host::HostPath;

use super::*;
use crate::movie::Movie;

/// 一つの名前だけを持つ表。
struct One(String);

impl DeviceNames for One {
    fn device_named(&self, name: &str) -> Option<(u32, ThreadId)> {
        name.eq_ignore_ascii_case(&self.0).then(|| (1, ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))))
    }
}

/// 番号 `id` の動画の装置。
fn device(id: u32) -> Device {
    let bytes = include_bytes!("../../../../guest/mpegdec/clip.mpg");
    let movie = Movie::open(bytes).expect("動画");
    Device::new(id, HostPath::new(Vec::new()).folded(), movie)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn prop_numbers_in_use_are_not_given_again(waves in proptest::collection::btree_set(1u32..8, 0..6), movie in proptest::option::of(1u32..8), closed in proptest::option::of(1u32..8)) {
        let movies = Movies { player: movie.map(device), closed, ..Movies::default() };
        let given = lowest_free(|id| waves.contains(&id), &movies).expect("番号");
        let used = |id: u32| waves.contains(&id) || movie == Some(id);
        prop_assert!(!used(given));
        prop_assert!((1..given).all(used));
        prop_assert_eq!(movies.any_open(), movie.is_some());
        for id in 1..8 {
            prop_assert_eq!(movies.open(id), movie == Some(id));
            prop_assert_eq!(movies.knows(id), movie == Some(id) || closed == Some(id));
        }
    }

    #[test]
    fn prop_a_used_name_is_taken(name in "[a-c]{1,3}", other in "[a-c]{1,3}", alias: bool) {
        let table = One(name.to_ascii_uppercase());
        let code = if alias { Code::DuplicateAlias } else { Code::DeviceOpen };
        prop_assert_eq!(taken(&table, &other, alias), (name == other).then_some(code));
    }

    #[test]
    fn prop_the_kind_decides_the_device(stem in "[x-z]{1,5}") {
        let file = format!("{stem}.WAV");
        prop_assert_eq!(wave_kind(None, &file), Ok(Ok(())));
        prop_assert_eq!(wave_kind(Some("WaveAudio"), &stem), Ok(Ok(())));
        prop_assert_eq!(wave_kind(Some(&stem), &file), Ok(Err(Code::InvalidDeviceName)));
        let refusal = Err(Halt::Refused(MciCase::DeviceTypeOrEmptyName.into()));
        prop_assert_eq!(wave_kind(None, &stem), refusal);
        prop_assert_eq!(wave_kind(Some("sequencer"), &file), refusal);
    }
}
