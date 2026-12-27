use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::testing::{bytes, word};

/// デコーダーと絵の物と出力先。
const THIS: ComObject = ComObject(0x1000);
const OUT: u32 = 0x4000;
const FORMAT: [u8; 16] = [7; 16];

struct One(Thumbnail);

impl Decoders for One {
    fn container(&self, at: u32) -> Option<[u8; 16]> {
        (at == THIS.0).then_some(FORMAT)
    }

    fn thumbnail(&self, at: u32) -> Option<Thumbnail> {
        (at == THIS.0).then_some(self.0)
    }
}

struct World(BTreeMap<u32, u8>);

impl World {
    fn new() -> Self {
        let mut memory = BTreeMap::new();
        for at in OUT..OUT + 0x20 {
            memory.insert(at, 0xcc);
        }
        Self(memory)
    }

    fn call(&mut self, one: &One, call: impl FnOnce(State<'_>) -> Result<Answer, Halt>) -> Result<u32, Halt> {
        let guest = Guest::new(&mut self.0, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        call(State { decoders: one, guest }).map(|answer| answer.value)
    }
}

fn thumbnails() -> impl Strategy<Value = Thumbnail> {
    prop_oneof![Just(Thumbnail::Formless), Just(Thumbnail::Missing), Just(Thumbnail::Present)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 形式の GUID は NULL でない出力先へ書き、他の三つは引数によらず断る。
    #[test]
    fn the_decoder_answers_by_its_container(given in any::<bool>()) {
        let out = Va::new(if given { OUT } else { 0 });
        let one = One(Thumbnail::Formless);
        let mut world = World::new();
        let answered = world.call(&one, |state| get_container_format(state, (THIS, out)));
        prop_assert_eq!(answered, Ok(if given { 0 } else { 0x8007_0057 }));
        prop_assert_eq!(bytes(&world.0, OUT, 16), vec![if given { 7 } else { 0xcc }; 16]);
        let mut world = World::new();
        prop_assert_eq!(world.call(&one, |state| get_preview(state, (THIS, out))), Ok(0x8898_2f81));
        prop_assert_eq!(world.call(&one, |state| get_color_contexts(state, (THIS, DataLength(0), out, out))), Ok(0x8898_2f81));
        prop_assert_eq!(world.call(&one, |state| get_thumbnail(state, (THIS, out))), Ok(0x8898_2f44));
        prop_assert_eq!(bytes(&world.0, OUT, 16), vec![0xcc; 16]);
        let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
        prop_assert_eq!(world.call(&one, |state| get_preview(state, (ComObject(1), out))), stopped);
    }

    /// 絵の縮小の絵は、JPEG の形式だけが出力先を見て NULL にする。
    #[test]
    fn only_jpeg_frames_clear_the_thumbnail(thumbnail in thumbnails(), given in any::<bool>()) {
        let out = Va::new(if given { OUT } else { 0 });
        let mut world = World::new();
        let answered = world.call(&One(thumbnail), |state| get_frame_thumbnail(state, (THIS, out)));
        let expected = match (thumbnail, given) {
            (Thumbnail::Formless, _) | (Thumbnail::Missing, true) => Ok(0x8898_2f44),
            (Thumbnail::Missing | Thumbnail::Present, false) => Ok(0x8007_0057),
            (Thumbnail::Present, true) => Err(Halt::Refused(WindowscodecsCase::FileThumbnail.into())),
        };
        prop_assert_eq!(answered, expected);
        let cleared = thumbnail == Thumbnail::Missing && given;
        prop_assert_eq!(word(&world.0, OUT), if cleared { 0 } else { 0xcccc_cccc });
    }
}
