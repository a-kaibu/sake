use kome::{Duration, Instant, ObjectId, ThreadId};
use proptest::prelude::*;
use sake_host::SoundStream;
use sake_ole32_core::shared::SharedObjects;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Millis, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{View, add_ref, get_balance, get_state, get_volume, put_balance, put_volume, set_notify_flags};
use crate::cases::QuartzCase;
use crate::graph::{Face, Graph};
use crate::notices::Notices;
use crate::playback::Playback;
use crate::songs::Songs;

/// グラフのポインタ。
const THIS: ComObject = ComObject(0x100);
/// 出力先。
const OUT: u32 = 0x2000;

/// 一つのグラフと、そのメモリ。
pub(crate) struct World {
    pub(crate) memory: BTreeMap<u32, u8>,
    pub(crate) graphs: SharedObjects<Face, Graph>,
    pub(crate) songs: Songs,
    pub(crate) notices: BTreeMap<SoundStream, Notices>,
    pub(crate) services: BTreeMap<ThreadId, (u32, ObjectId)>,
}

impl World {
    pub(crate) fn new(song: bool) -> World {
        let mut graphs = SharedObjects::default();
        let song = song.then(|| (SoundStream(1), Playback::new(Duration::from_nanos(100))));
        graphs.insert(Face::Audio, THIS.0, Graph { song, ..Graph::default() });
        let memory = (0..4).map(|at| (OUT.wrapping_add(at), 0xCC)).collect();
        World { memory, graphs, songs: Songs::default(), notices: BTreeMap::new(), services: BTreeMap::new() }
    }

    pub(crate) fn view(&mut self) -> View<'_> {
        View { guest: Guest::sole(&mut self.memory), now: Instant::from_nanos(0), graphs: &mut self.graphs, songs: &mut self.songs, notices: &mut self.notices, services: &mut self.services }
    }

    pub(crate) fn word(&self) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|at| *self.memory.get(&OUT.wrapping_add(u32::try_from(at).unwrap())).unwrap()))
    }
}

/// 戻り値。
fn value(answer: Result<Answer, Halt>) -> u32 {
    answer.unwrap().value
}

#[test]
fn a_graph_without_a_song_answers() {
    let mut world = World::new(false);
    assert_eq!(value(add_ref(world.view(), (THIS,))), 2);
    assert_eq!(value(put_balance(world.view(), (THIS, Number(0)))), 0x8000_4001);
    assert_eq!(value(get_balance(world.view(), (THIS, Va::new(OUT)))), 0x8000_4001);
    assert_eq!(value(get_state(world.view(), (THIS, Millis(0), Va::new(OUT)))), 0);
    assert_eq!(world.word(), 0);
    assert_eq!(value(get_state(world.view(), (THIS, Millis(0), Va::new(0)))), 0x8000_4003);
    let other = ComObject(0x104);
    assert_eq!(add_ref(world.view(), (other,)), Err(Halt::Refused(QuartzCase::NotGraph.into())));
    let mut loaded = World::new(true);
    assert_eq!(value(put_balance(loaded.view(), (THIS, Number(0)))), 0x8004_0253);
}

proptest! {
    #[test]
    fn the_volume_is_remembered(volume in -20_000_i32..20_000) {
        let mut world = World::new(true);
        let fits = (-10_000..=0).contains(&volume);
        prop_assert_eq!(value(put_volume(world.view(), (THIS, Number(volume.cast_unsigned())))), if fits { 0x8000_4005 } else { 0x8007_0057 });
        prop_assert_eq!(value(get_volume(world.view(), (THIS, Va::new(OUT)))), 0x8000_4005);
        prop_assert_eq!(world.word(), if fits { volume.cast_unsigned() } else { 0 });
        let mut empty = World::new(false);
        prop_assert_eq!(value(put_volume(empty.view(), (THIS, Number(0)))), 0x8000_4001);
        prop_assert_eq!(value(get_volume(empty.view(), (THIS, Va::new(OUT)))), 0x8000_4001);
    }

    #[test]
    fn flags_keep_no_queued_notice(flags in 0_u32..4, queued: bool) {
        let mut world = World::new(true);
        if queued {
            world.notices.entry(SoundStream(1)).or_default().push(1);
        }
        let wanted = match (flags, queued) {
            (0, _) | (1, false) => Ok(0),
            (1, true) => Err(Halt::Refused(QuartzCase::NoticesDropped.into())),
            _ => Ok(0x8007_0057),
        };
        prop_assert_eq!(set_notify_flags(world.view(), (THIS, Number(flags))).map(|answer| answer.value), wanted);
    }

    #[test]
    fn the_state_follows_the_playback(runs: bool, pauses: bool) {
        let mut world = World::new(true);
        let now = Instant::from_nanos(5);
        let playback = &mut world.graphs.kind_mut(THIS.0).unwrap().song.as_mut().unwrap().1;
        if runs {
            playback.run(now);
        }
        if pauses {
            playback.pause(now);
        }
        prop_assert_eq!(value(get_state(world.view(), (THIS, Millis(0), Va::new(OUT)))), 0);
        prop_assert_eq!(world.word(), if pauses { 1 } else if runs { 2 } else { 0 });
    }
}
