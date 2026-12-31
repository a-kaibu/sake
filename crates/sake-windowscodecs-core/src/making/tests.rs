use proptest::prelude::*;
use sake_image::{Format, Size};
use sake_winapi::step::Step;

use super::*;
use crate::bitmap::{Held, Pixels};
use crate::format::guid_of;
use crate::object::Object;
use crate::source::Objects;
use crate::testing::{SOURCE, source_answered, blank_word, holding, source_memory, word};

const OUT: u32 = 0x8000;

/// 頼みに答える。方法の呼び出しは、呼び先の番号と引数を覚える。
struct Host {
    format: Format,
    size: Size,
    asked: Vec<u32>,
    copy_result: u32,
}

impl Host {
    fn answered(&mut self, wanted: &Wanted) -> Supplied {
        match wanted {
            Wanted::Call(invoke) => {
                let (format, size) = (self.format, self.size);
                Supplied::Returned(source_answered(invoke, &mut self.asked, self.copy_result, |slot, at, len| filled(format, size, slot, at, len)))
            }
            Wanted::Placed { .. } => Supplied::Placed(Ok(Held { at: 0x4000, stride: 16 })),
            Wanted::Object { .. } => Supplied::Made(0x5000),
            Wanted::Release { .. } => Supplied::Done,
            Wanted::Use(_) => panic!("写していないビットマップは無い"),
        }
    }
}

/// 呼び先 `slot` の `at` 番目の置き場の中身。
fn filled(format: Format, size: Size, slot: u32, at: usize, len: usize) -> Vec<u8> {
    match slot {
        3 => (if at == 0 { size.width } else { size.height }).to_le_bytes().to_vec(),
        4 => guid_of(format).to_vec(),
        5 => 96.0_f64.to_le_bytes().to_vec(),
        _ => vec![0; len],
    }
}

/// 頼みに答えながら終わりまで進めて、答えと作った物を返す。
fn run(host: &mut Host, part: Part) -> (u32, Vec<Object>, u32) {
    let mut memory = source_memory();
    memory.extend(blank_word(OUT));
    let mut objects = Objects::default();
    let mut made = Vec::new();
    let mut step = start(holding(&mut objects, &mut memory), Start { source: SOURCE, out: sake_winapi::portable::WordOut::narrow(sake_winapi::guest::Va::new(OUT)), part });
    loop {
        match step.unwrap() {
            Step::Done(answer) => return (answer.value, made, word(&memory, OUT)),
            Step::Ask(wanted, next) => {
                let supplied = host.answered(&wanted);
                if let Wanted::Object { object, .. } = wanted {
                    made.push(*object);
                }
                step = resume(holding(&mut objects, &mut memory), next, supplied);
            }
        }
    }
}

fn host(size: Size, copy_result: u32) -> Host {
    Host { format: Format::Bgra32, size, asked: Vec::new(), copy_result }
}

proptest! {
    #[test]
    fn a_guest_source_is_asked_in_order(width in 1_u32..64, height in 1_u32..64, failing in any::<bool>()) {
        let copy_result = if failing { 0x8000_4005 } else { 0 };
        let mut host = host(Size { width, height }, copy_result);
        let (value, made, written) = run(&mut host, Part::Whole(2));
        prop_assert_eq!(&host.asked, &[4, 0, 3, 4, 5, 7]);
        prop_assert_eq!(value, copy_result);
        if failing {
            prop_assert!(made.is_empty());
            prop_assert_eq!(written, 0xcccc_cccc);
        } else {
            let [Object::Bitmap(bitmap)] = made.as_slice() else { return Err(TestCaseError::fail("ビットマップが一つ")) };
            prop_assert_eq!(bitmap.size, Size { width, height });
            prop_assert_eq!(bitmap.pixels, Pixels::Held(Held { at: 0x4000, stride: 16 }));
            prop_assert_eq!(written, 0x5000);
        }
    }

    #[test]
    fn a_rectangle_asks_the_size_twice(width in 1_u32..64, height in 1_u32..64) {
        let mut host = host(Size { width, height }, 0);
        let (value, made, _) = run(&mut host, Part::Cut { x: 0, y: 0, width, height });
        prop_assert_eq!(value, 0);
        prop_assert_eq!(made.len(), 1);
        prop_assert_eq!(&host.asked, &[4, 0, 3, 3, 4, 5, 7]);
    }
}
