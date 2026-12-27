use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_image::Palette;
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

struct One {
    thumbnail: Thumbnail,
    palette: Option<Palette>,
    contexts: Contexts,
    filled: Option<Palette>,
}

/// パレットの物。
const PALETTE: ComObject = ComObject(0x2000);

impl One {
    fn new(thumbnail: Thumbnail) -> Self {
        Self { thumbnail, palette: None, contexts: Contexts::Plain, filled: None }
    }
}

impl Decoders for One {
    fn container(&self, at: u32) -> Option<[u8; 16]> {
        (at == THIS.0).then_some(FORMAT)
    }

    fn thumbnail(&self, at: u32) -> Option<Thumbnail> {
        (at == THIS.0).then_some(self.thumbnail)
    }

    fn palette(&self, at: u32) -> Option<Option<Palette>> {
        (at == THIS.0).then(|| self.palette.clone())
    }

    fn fill(&mut self, at: u32, palette: Palette) -> bool {
        let known = at == PALETTE.0;
        if known {
            self.filled = Some(palette);
        }
        known
    }

    fn contexts(&self, at: u32) -> Option<Contexts> {
        (at == THIS.0).then_some(self.contexts)
    }

    fn answered_contexts(&mut self, _at: u32) {
        self.contexts = Contexts::Plain;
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

    fn call(&mut self, one: &mut One, call: impl FnOnce(State<'_>) -> Result<Answer, Halt>) -> Result<u32, Halt> {
        let guest = Guest::new(&mut self.0, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        call(State { decoders: one, guest }).map(|answer| answer.value)
    }
}

fn thumbnails() -> impl Strategy<Value = Thumbnail> {
    prop_oneof![Just(Thumbnail::Formless), Just(Thumbnail::Missing), Just(Thumbnail::Present)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 全体のパレットは、あるときだけパレットの物へ写す。
    #[test]
    fn only_a_palette_receives_the_whole_palette(held in any::<bool>(), which in 0_usize..3) {
        let out = [ComObject(0), PALETTE, ComObject(1)].get(which).copied().unwrap();
        let mut one = One { palette: held.then(Palette::default), ..One::new(Thumbnail::Formless) };
        let answered = World::new().call(&mut one, |state| copy_palette(state, (THIS, out)));
        let expected = match (held, which) {
            (false, _) => Ok(0x8898_2f45),
            (true, 0) => Ok(0x8007_0057),
            (true, 1) => Ok(0),
            (true, _) => Err(Halt::Refused(WindowscodecsCase::NotWicObject.into())),
        };
        prop_assert_eq!(answered, expected);
        prop_assert_eq!(one.filled.is_some(), held && which == 1);
    }

    /// まだ答えていない JPEG の絵だけが、一度だけ最後のエラーを 0 にする。
    #[test]
    fn a_fresh_jpeg_frame_clears_the_error_once(given in any::<bool>()) {
        let out = Va::new(if given { OUT } else { 0 });
        let mut one = One { contexts: Contexts::Fresh, ..One::new(Thumbnail::Missing) };
        let mut world = World::new();
        let answered = world.call(&mut one, |state| get_frame_color_contexts(state, (THIS, DataLength(0), Va::new(0), out)));
        prop_assert_eq!(answered, Ok(if given { 0 } else { 0x8007_0057 }));
        prop_assert_eq!(one.contexts, if given { Contexts::Plain } else { Contexts::Fresh });
        prop_assert_eq!(word(&world.0, OUT), if given { 0 } else { 0xcccc_cccc });
    }

    /// 形式の GUID は NULL でない出力先へ書き、他の三つは引数によらず断る。
    #[test]
    fn the_decoder_answers_by_its_container(given in any::<bool>()) {
        let out = Va::new(if given { OUT } else { 0 });
        let mut one = One::new(Thumbnail::Formless);
        let mut world = World::new();
        let answered = world.call(&mut one, |state| get_container_format(state, (THIS, out)));
        prop_assert_eq!(answered, Ok(if given { 0 } else { 0x8007_0057 }));
        prop_assert_eq!(bytes(&world.0, OUT, 16), vec![if given { 7 } else { 0xcc }; 16]);
        let mut world = World::new();
        prop_assert_eq!(world.call(&mut one, |state| get_preview(state, (THIS, out))), Ok(0x8898_2f81));
        prop_assert_eq!(world.call(&mut one, |state| get_color_contexts(state, (THIS, DataLength(0), out, out))), Ok(0x8898_2f81));
        prop_assert_eq!(world.call(&mut one, |state| get_thumbnail(state, (THIS, out))), Ok(0x8898_2f44));
        prop_assert_eq!(bytes(&world.0, OUT, 16), vec![0xcc; 16]);
        let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
        prop_assert_eq!(world.call(&mut one, |state| get_preview(state, (ComObject(1), out))), stopped);
    }

    /// 絵の縮小の絵は、JPEG の形式だけが出力先を見て NULL にする。
    #[test]
    fn only_jpeg_frames_clear_the_thumbnail(thumbnail in thumbnails(), given in any::<bool>()) {
        let out = Va::new(if given { OUT } else { 0 });
        let mut world = World::new();
        let answered = world.call(&mut One::new(thumbnail), |state| get_frame_thumbnail(state, (THIS, out)));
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
