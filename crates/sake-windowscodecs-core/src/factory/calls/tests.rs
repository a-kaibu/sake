use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::*;
use crate::cases::WindowscodecsCase;
use crate::testing::word;

/// 工場の物と出力先。
const THIS: ComObject = ComObject(0x1000);
const OUT: u32 = 0x4000;

struct One;

impl Factories for One {
    fn is_factory(&self, at: u32) -> bool {
        at == THIS.0
    }
}

fn memory() -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for at in OUT..OUT + 4 {
        memory.insert(at, 0xcc);
    }
    memory
}

fn state(memory: &mut BTreeMap<u32, u8>) -> State<'_> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    State { factories: &One, guest }
}

fn created<O>(args: (ComObject, Va), address: u32, memory: &mut BTreeMap<u32, u8>) -> Result<(Option<Kind>, u32), Halt>
where
    O: for<'a> Operation<Args = (ComObject, Va), State<'a> = State<'a>, Ask = NewObject, Next = Made>,
{
    match O::start(state(memory), args)? {
        Step::Done(Answer { value, .. }) => Ok((None, value)),
        Step::Ask(asked, made) => match O::resume(state(memory), made, address)? {
            Step::Done(Answer { value, .. }) => Ok((Some(asked.kind), value)),
            Step::Ask(..) => Err(Halt::Refused(WindowscodecsCase::NotWicObject.into())),
        },
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 物の種類を頼み、返ったポインタを出力先へ書く。NULL は作らずに E_INVALIDARG。
    #[test]
    fn a_creation_writes_the_new_object(address in any::<u32>(), given in any::<bool>(), which in 0_usize..6) {
        let out = Va::new(if given { OUT } else { 0 });
        let kinds = [Kind::Palette, Kind::Converter, Kind::Scaler, Kind::Clipper, Kind::Turner, Kind::Stream];
        let kind = kinds.get(which).copied().unwrap();
        let run = [
            created::<CreatePalette>,
            created::<CreateFormatConverter>,
            created::<CreateBitmapScaler>,
            created::<CreateBitmapClipper>,
            created::<CreateBitmapFlipRotator>,
            created::<CreateStream>,
        ];
        let run = run.get(which).copied().unwrap();
        let mut memory = memory();
        let answered = run((THIS, out), address, &mut memory);
        let expected = if given { (Some(kind), 0) } else { (None, 0x8007_0057) };
        prop_assert_eq!(answered, Ok(expected));
        prop_assert_eq!(word(&memory, OUT), if given { address } else { 0xcccc_cccc });
        let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
        prop_assert_eq!(run((ComObject(1), out), address, &mut memory), stopped);
    }
}
