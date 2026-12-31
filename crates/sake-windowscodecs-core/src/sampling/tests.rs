use proptest::prelude::*;
use sake_image::{Format, Palette, Size};
use sake_winapi::step::Step;

use super::*;
use crate::format::guid_of;
use crate::object::{Face, Object};
use crate::source::Objects;
use crate::testing::{SOURCE, source_answered, holding, source_memory};

const THIS: u32 = 0x3000;
const BLOCK: u32 = 0x4000;

/// 頼みに答える。方法の呼び出しは呼び先の番号を覚える。
struct Host {
    size: Size,
    copy_result: u32,
    asked: Vec<u32>,
}

impl Host {
    fn answered(&mut self, wanted: &Wanted) -> Supplied {
        match wanted {
            Wanted::Call(invoke) => {
                let size = self.size;
                Supplied::Returned(source_answered(invoke, &mut self.asked, self.copy_result, |slot, at, len| filled(size, slot, at, len)))
            }
            Wanted::Object(_) => Supplied::Made(0x5000),
            Wanted::Block(_) => Supplied::Block(Some(BLOCK)),
            Wanted::Finish { .. } => Supplied::Done,
        }
    }
}

/// 呼び先 `slot` の `at` 番目の置き場の中身。
fn filled(size: Size, slot: u32, at: usize, len: usize) -> Vec<u8> {
    match slot {
        3 => (if at == 0 { size.width } else { size.height }).to_le_bytes().to_vec(),
        4 => guid_of(Format::Bgr32).to_vec(),
        _ => vec![0; len],
    }
}

/// パレット [`THIS`] を置いて、終わりまで進める。答え、後始末の頼み、パレットの色の数を返す。
fn run(host: &mut Host, inked_size: Option<Size>) -> (u32, Vec<(u32, bool, bool)>, usize) {
    let mut memory = source_memory();
    memory.extend((BLOCK..BLOCK.wrapping_add(0x1000)).map(|at| (at, 0)));
    let mut objects = Objects::default();
    objects.insert(Face::Palette, THIS, Object::Palette(Palette::default()));
    let begin = Start { this: THIS, source: SOURCE, count: 4, transparent: false };
    let mut step = match inked_size {
        Some(size) => inked(holding(&mut objects, &mut memory), begin, size),
        None => start(holding(&mut objects, &mut memory), begin),
    };
    let mut finishes = Vec::new();
    loop {
        match step.unwrap() {
            Step::Done(answer) => {
                let Some(Object::Palette(palette)) = objects.kind_ref(THIS) else { panic!("パレット") };
                return (answer.value, finishes, palette.colors().len());
            }
            Step::Ask(wanted, next) => {
                if let Wanted::Finish { block, inked, loaded, .. } = wanted {
                    finishes.push((block, inked, loaded));
                }
                let supplied = host.answered(&wanted);
                step = resume(holding(&mut objects, &mut memory), next, supplied);
            }
        }
    }
}

proptest! {
    #[test]
    fn a_source_is_asked_and_copied(width in 1_u32..8, height in 1_u32..8, failing in any::<bool>()) {
        let copy_result = if failing { 0x8000_4005 } else { 0 };
        let mut host = Host { size: Size { width, height }, copy_result, asked: Vec::new() };
        let (value, finishes, colors) = run(&mut host, None);
        prop_assert_eq!(value, copy_result);
        prop_assert_eq!(&host.asked[..3], &[4, 0, 4]);
        prop_assert_eq!(finishes, vec![(BLOCK, false, !failing)]);
        prop_assert_eq!(colors > 0, !failing);
    }

    #[test]
    fn an_inked_source_starts_with_the_resolution(width in 1_u32..8, height in 1_u32..8) {
        let size = Size { width, height };
        let mut host = Host { size, copy_result: 0x8000_4005, asked: Vec::new() };
        let (value, ..) = run(&mut host, Some(size));
        prop_assert_eq!(value, 0x8000_4005);
        prop_assert_eq!(&host.asked[..2], &[5, 7]);
    }

    #[test]
    fn a_refused_source_releases_the_palette(palette in 1_u32..u32::MAX) {
        let start = Start { this: THIS, source: SOURCE, count: 4, transparent: false };
        let asking = Asking { start, path: Path::Converted, size: Size { width: 1, height: 1 }, wide: 1, high: 1, format: Format::Bgr32, palette, indexed: false };
        prop_assert_eq!(Next::Resolution(asking).palette(), palette);
        prop_assert_eq!(Next::First(start).palette(), 0);
    }
}
