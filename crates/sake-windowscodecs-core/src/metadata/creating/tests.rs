//! 読み手と列挙を作る方法の性質。

use std::rc::Rc;

use proptest::prelude::*;
use sake_image::Container;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::*;
use crate::testing::{decoding, word};

/// 物と出力先。
const THIS: u32 = 0x1000;
const OUT: u32 = 0x4000;
fn decoder(container: Container) -> Objects {
    let mut decoding = decoding();
    Rc::make_mut(&mut decoding.file).container = container;
    let mut objects = Objects::default();
    objects.insert(Face::Decoder, THIS, Object::Decoder(Box::new(decoding)));
    objects
}

fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 4).map(|at| (at, 0xcc)).collect()
}

fn state<'a>(objects: &'a mut Objects, sniffing: &'a mut Sniffing, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    let guest = Guest::sole(memory);
    State { objects, sniffing, guest }
}

/// 作った物と、終わった答え。出力先へは `address` を返す。
fn run<O>(objects: &mut Objects, memory: &mut BTreeMap<u32, u8>, args: (ComObject, sake_winapi::portable::WordOut), address: u32) -> Result<(Option<Object>, u32), Halt>
where
    O: for<'a> Operation<Args = (ComObject, sake_winapi::portable::WordOut), State<'a> = State<'a>, Ask = NewWicObject, Next = Handed>,
{
    let mut sniffing = Sniffing::default();
    match O::start(state(objects, &mut sniffing, memory), args)? {
        Step::Done(Answer { value, .. }) => Ok((None, value)),
        Step::Ask(NewWicObject(object), next) => match O::resume(state(objects, &mut sniffing, memory), next, address)? {
            Step::Done(Answer { value, .. }) => Ok((Some(object), value)),
            Step::Ask(..) => Err(foreign()),
        },
    }
}

proptest! {
    #[test]
    fn only_gif_decoders_have_a_reader(gif in any::<bool>(), address in any::<u32>()) {
        let mut objects = decoder(if gif { Container::Gif } else { Container::Png });
        let mut memory = memory();
        let (made, value) = run::<DecoderReader>(&mut objects, &mut memory, (ComObject(THIS), sake_winapi::portable::WordOut::narrow(Va::new(OUT))), address).unwrap();
        prop_assert_eq!(value, if gif { 0 } else { 0x8898_2f81 });
        prop_assert_eq!(matches!(made, Some(Object::Reader(_))), gif);
        prop_assert_eq!(word(&memory, OUT), if gif { address } else { 0xcccc_cccc });
    }

    #[test]
    fn bmp_frames_have_no_reader(given in any::<bool>()) {
        let mut objects = decoder(Container::Bmp);
        objects.add_face(ComObject(THIS), Face::Frame(0), THIS + 4);
        let out = sake_winapi::portable::WordOut::narrow(Va::new(if given { OUT } else { 0 }));
        let mut memory = memory();
        let (made, value) = run::<FrameReader>(&mut objects, &mut memory, (ComObject(THIS + 4), out), 1).unwrap();
        prop_assert_eq!(value, if given { 0x8898_2f81 } else { 0x8007_0057 });
        prop_assert!(made.is_none());
    }

    #[test]
    fn an_enumerator_holds_the_owner(address in any::<u32>()) {
        let mut objects = decoder(Container::Gif);
        let mut memory = memory();
        let (made, _) = run::<DecoderReader>(&mut objects, &mut memory, (ComObject(THIS), sake_winapi::portable::WordOut::narrow(Va::new(OUT))), address).unwrap();
        objects.insert(Face::Reader, THIS + 8, made.unwrap());
        let (listing, value) = run::<GetEnumerator>(&mut objects, &mut memory, (ComObject(THIS + 8), sake_winapi::portable::WordOut::narrow(Va::new(OUT))), address).unwrap();
        prop_assert_eq!(value, 0);
        let first = matches!(listing, Some(Object::Names(Listing { at: 0, copied: false, .. })));
        prop_assert!(first);
        prop_assert_eq!(objects.add_ref::<Halt>(THIS, foreign()), Ok(4));
    }

    #[test]
    fn only_loaded_streams_have_a_reader(tap in any::<u32>(), address in any::<u32>()) {
        let mut objects = decoder(Container::Gif);
        let Some(Object::Decoder(decoding)) = objects.kind_mut(THIS) else { panic!("デコーダー") };
        decoding.tap = Tap::Guest(tap);
        let mut memory = memory();
        let made = run::<DecoderReader>(&mut objects, &mut memory, (ComObject(THIS), sake_winapi::portable::WordOut::narrow(Va::new(OUT))), address);
        prop_assert_eq!(made.err(), Some(Halt::Refused(WindowscodecsCase::ForeignStream.into())));
    }
}
