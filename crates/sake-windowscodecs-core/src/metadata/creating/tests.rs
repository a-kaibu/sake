//! 読み手と列挙を作る方法の性質。

use std::num::NonZeroU32;
use std::rc::Rc;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_image::{Container, File};
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::*;
use crate::decoder::state::Scanned;
use sake_ole32_core::flow::Spot;
use crate::testing::word;

/// 物と出力先。
const THIS: u32 = 0x1000;
const OUT: u32 = 0x4000;
/// 1x1 の GIF。
const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";

fn decoder(container: Container) -> Objects {
    let mut file = File::read(GIF).unwrap();
    file.container = container;
    let decoding = Decoding {
        tap: Tap::Inner(0),
        base: 0,
        data: Rc::from(GIF),
        file: Rc::new(file),
        left: Spot::At(0),
        reader: 0,
        copied: BTreeMap::new(),
        roomy: false,
        shrunk: Vec::new(),
        profiled: false,
        asked: BTreeMap::new(),
        handled: false,
        scanned: Scanned::Upto(1),
        idat: None,
        scan: None,
        animation: None,
    };
    let mut objects = Objects::default();
    objects.insert(Face::Decoder, THIS, Object::Decoder(Box::new(decoding)));
    objects
}

fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 4).map(|at| (at, 0xcc)).collect()
}

fn state<'a>(objects: &'a mut Objects, sniffing: &'a mut Sniffing, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    State { objects, sniffing, guest }
}

/// 作った物と、終わった答え。出力先へは `address` を返す。
fn run<O>(objects: &mut Objects, memory: &mut BTreeMap<u32, u8>, args: (ComObject, Va), address: u32) -> Result<(Option<Object>, u32), Halt>
where
    O: for<'a> Operation<Args = (ComObject, Va), State<'a> = State<'a>, Ask = NewWicObject, Next = Handed>,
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
        let (made, value) = run::<DecoderReader>(&mut objects, &mut memory, (ComObject(THIS), Va::new(OUT)), address).unwrap();
        prop_assert_eq!(value, if gif { 0 } else { 0x8898_2f81 });
        prop_assert_eq!(matches!(made, Some(Object::Reader(_))), gif);
        prop_assert_eq!(word(&memory, OUT), if gif { address } else { 0xcccc_cccc });
    }

    #[test]
    fn bmp_frames_have_no_reader(given in any::<bool>()) {
        let mut objects = decoder(Container::Bmp);
        objects.add_face(ComObject(THIS), Face::Frame(0), THIS + 4);
        let out = Va::new(if given { OUT } else { 0 });
        let mut memory = memory();
        let (made, value) = run::<FrameReader>(&mut objects, &mut memory, (ComObject(THIS + 4), out), 1).unwrap();
        prop_assert_eq!(value, if given { 0x8898_2f81 } else { 0x8007_0057 });
        prop_assert!(made.is_none());
    }

    #[test]
    fn an_enumerator_holds_the_owner(address in any::<u32>()) {
        let mut objects = decoder(Container::Gif);
        let mut memory = memory();
        let (made, _) = run::<DecoderReader>(&mut objects, &mut memory, (ComObject(THIS), Va::new(OUT)), address).unwrap();
        objects.insert(Face::Reader, THIS + 8, made.unwrap());
        let (listing, value) = run::<GetEnumerator>(&mut objects, &mut memory, (ComObject(THIS + 8), Va::new(OUT)), address).unwrap();
        prop_assert_eq!(value, 0);
        let first = matches!(listing, Some(Object::Names(Listing { at: 0, copied: false, .. })));
        prop_assert!(first);
        prop_assert_eq!(objects.add_ref::<Halt>(THIS, foreign()), Ok(4));
    }
}
