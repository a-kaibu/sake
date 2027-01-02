
use proptest::prelude::*;
use sake_image::{Color, Palette, Profiles};
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::testing::{bytes, word};

/// デコーダーと絵の物と出力先。
const THIS: ComObject = ComObject(0x1000);
const OUT: u32 = 0x4000;
const FORMAT: [u8; 16] = [7; 16];

const PLAIN: Contexts = Contexts::Listed { profiles: Profiles::Listed(0), fresh: false };
const FRESH: Contexts = Contexts::Listed { profiles: Profiles::Listed(0), fresh: true };

struct One {
    palette: Option<Palette>,
    contexts: Contexts,
    filled: Option<Palette>,
    colors: Vec<Color>,
    held: [ColorContext; 2],
}

/// 色のコンテキストの物の番地。
const CONTEXTS: [u32; 2] = [0x3000, 0x3100];
/// 色のコンテキストの番地の並び。
const ARRAY: u32 = 0x5000;
/// パレットの物。
const PALETTE: ComObject = ComObject(0x2000);

impl One {
    fn new() -> Self {
        Self { palette: None, contexts: PLAIN, filled: None, colors: Vec::new(), held: [ColorContext::Empty, ColorContext::Empty] }
    }
}

impl Decoders for One {
    fn container(&self, at: u32) -> Option<[u8; 16]> {
        (at == THIS.0).then_some(FORMAT)
    }

    fn palette(&self, at: u32) -> Result<Option<Palette>, NotDecoder> {
        if at == THIS.0 { Ok(self.palette.clone()) } else { Err(NotDecoder) }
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
        self.contexts = PLAIN;
    }

    fn colors(&self, at: u32) -> Option<Vec<Color>> {
        (at == THIS.0).then(|| self.colors.clone())
    }

    fn color_mut(&mut self, at: u32) -> Option<&mut ColorContext> {
        let which = CONTEXTS.iter().position(|&context| context == at)?;
        self.held.get_mut(which)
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
        let guest = Guest::sole(&mut self.0);
        call(State { decoders: one, guest }).map(|answer| answer.value)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 全体のパレットは、あるときだけパレットの物へ写す。
    #[test]
    fn only_a_palette_receives_the_whole_palette(held in any::<bool>(), which in 0_usize..3) {
        let out = [ComObject(0), PALETTE, ComObject(1)].get(which).copied().unwrap();
        let mut one = One { palette: held.then(Palette::default), ..One::new() };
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
        let mut one = One { contexts: FRESH, ..One::new() };
        let mut world = World::new();
        let answered = world.call(&mut one, |state| get_frame_color_contexts(state, (THIS, DataLength(0), WordOut::narrow(Va::new(0)), out)));
        prop_assert_eq!(answered, Ok(if given { 0 } else { 0x8007_0057 }));
        prop_assert_eq!(one.contexts, if given { PLAIN } else { FRESH });
        prop_assert_eq!(word(&world.0, OUT), if given { 0 } else { 0xcccc_cccc });
    }

    /// 並びへは受け取る数まで入れて入れた数を書き、並びが無いか数が 0 なら持つ数だけを書く。
    #[test]
    fn colors_fill_the_given_contexts(room in 0_u32..4, listed in any::<bool>()) {
        let colors = vec![Color::Profile(vec![1, 2]), Color::Exif(1)];
        let mut one = One { contexts: Contexts::Listed { profiles: Profiles::Listed(2), fresh: false }, colors, ..One::new() };
        let mut world = World::new();
        for (at, byte) in (ARRAY..).zip(CONTEXTS.iter().flat_map(|context| context.to_le_bytes())) {
            world.0.insert(at, byte);
        }
        let array = WordOut::narrow(Va::new(if listed { ARRAY } else { 0 }));
        let answered = world.call(&mut one, |state| get_frame_color_contexts(state, (THIS, DataLength(room), array, Va::new(OUT))));
        prop_assert_eq!(answered, Ok(0));
        let filled = if listed { room.min(2) } else { 0 };
        prop_assert_eq!(word(&world.0, OUT), if filled == 0 { 2 } else { filled });
        prop_assert_eq!(one.held[0] == ColorContext::Empty, filled == 0);
        prop_assert_eq!(one.held[1] == ColorContext::Empty, filled < 2);
    }

    /// 形式の GUID は NULL でない出力先へ書き、他の三つは引数によらず断る。
    #[test]
    fn the_decoder_answers_by_its_container(given in any::<bool>()) {
        let out = Va::new(if given { OUT } else { 0 });
        let mut one = One::new();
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

}
