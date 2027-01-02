//! 台帳の試験。

mod classes;
mod companions;
mod names;

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hinstance;

use super::deeds::Deeds;
use super::releasing::Released;
use super::{Ledger, paths};
use crate::cases::Kernel32Case;

/// 模型に使う DLL の名前。どれもクラスだけの DLL ではない。
const STEMS: [&str; 12] =
    ["bcryptprimitives", "crypt32", "d3dx9_43", "dwrite", "gdi32", "imm32", "sakeuser32", "user32", "usp10", "winmm", "xaudio2_8", "xaudio2_9"];

/// 台帳への一つの操作。
#[derive(Clone, Copy, Debug)]
enum Step {
    /// import に書かれた。
    Import(&'static str),
    /// 名前で読み込んだ。
    Count(&'static str),
    /// 放した。
    Release(&'static str),
    /// 名前を引き当てた。
    Resolve(&'static str),
    /// ページを置いた。
    Place(&'static str),
}

/// 任意の操作。
fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = (0..5_u8, proptest::sample::select(&STEMS[..])).prop_map(|(kind, stem)| match kind {
        0 => Step::Import(stem),
        1 => Step::Count(stem),
        2 => Step::Release(stem),
        3 => Step::Resolve(stem),
        _ => Step::Place(stem),
    });
    proptest::collection::vec(step, 0..40)
}

/// 名前で読み込むか import すると、放しても残る DLL。
const fn residue(stem: &str) -> &'static [&'static str] {
    match stem.as_bytes() {
        b"user32" | b"d3dx9_43" => &["user32", "gdi32", "imm32"],
        b"dwrite" => &["bcryptprimitives"],
        _ => &[],
    }
}

/// 模型の一つの DLL: 放さないか、読み込んだ数、名前を引き当てたか、置いたページ。
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    pinned: bool,
    loads: u32,
    resolved: bool,
    page: Option<u32>,
}

/// 名前から状態への、決まりを一つずつ書いた模型。
#[derive(Clone, Debug, Default)]
struct Model(BTreeMap<&'static str, Seen>);

impl Model {
    fn loaded(&self, stem: &str) -> bool {
        self.0.get(stem).is_some_and(|seen| seen.pinned || seen.loads != 0)
    }

    fn pin(&mut self, stems: &[&'static str]) {
        for stem in stems {
            self.0.entry(stem).or_default().pinned = true;
        }
    }

    fn apply(&mut self, step: Step, page: u32) {
        match step {
            Step::Import(stem) => {
                self.pin(residue(stem));
                self.pin(&[stem]);
                if stem == "usp10" {
                    self.pin(residue("user32"));
                }
                self.0.entry(stem).or_default().resolved = true;
            }
            Step::Count(stem) => {
                if !self.loaded(stem) {
                    self.pin(residue(stem));
                }
                let seen = self.0.entry(stem).or_default();
                seen.loads = seen.loads.saturating_add(1);
            }
            Step::Release(stem) => {
                if let Some(seen) = self.0.get_mut(stem) {
                    let held = seen.pinned || seen.loads != 0;
                    seen.loads = seen.loads.saturating_sub(1);
                    seen.resolved &= !held || seen.pinned || seen.loads != 0;
                }
            }
            Step::Resolve(stem) => {
                let first = self.0.get_mut(stem).is_some_and(|seen| !core::mem::replace(&mut seen.resolved, true));
                if first && stem == "usp10" {
                    self.pin(residue("user32"));
                }
            }
            Step::Place(stem) => self.0.entry(stem).or_default().page = Some(page),
        }
    }
}

proptest! {
    /// 任意の操作の列の後も、台帳は決まりを一つずつ書いた模型と同じ DLL を、同じ数だけ読み込んでいる。
    #[test]
    fn the_ledger_follows_the_model(steps in steps()) {
        let mut ledger = Ledger::default();
        let mut model = Model::default();
        for (at, &step) in steps.iter().enumerate() {
            let page = 0x10_0000_u32.saturating_add(u32::try_from(at)?.saturating_mul(0x1000));
            let before = model.clone();
            model.apply(step, page);
            match step {
                Step::Import(stem) => ledger.import(stem, &format!("{stem}.dll")),
                Step::Count(stem) => prop_assert_eq!(ledger.count(stem, Some(String::from("path"))), Ok(())),
                Step::Release(stem) => match ledger.release(stem, Deeds::NONE) {
                    Ok(Released::Missing) => prop_assert!(!before.loaded(stem)),
                    Ok(Released::Held) => prop_assert!(before.loaded(stem) && model.loaded(stem)),
                    Ok(Released::Gone { .. }) => prop_assert!(before.loaded(stem) && !model.loaded(stem)),
                    Err(case) => prop_assert!(case == Kernel32Case::CompanionRelease && !before.loaded(stem)),
                },
                Step::Resolve(stem) => {
                    let left = ledger.resolve(stem, Deeds::NONE);
                    prop_assert!(left.is_none() || (["usp10", "xaudio2_8"].contains(&stem) && before.0.get(stem).is_some_and(|seen| !seen.resolved)));
                }
                Step::Place(stem) => ledger.place(stem, Hinstance(page)),
            }
            for stem in STEMS {
                let seen = model.0.get(stem).copied().unwrap_or_default();
                prop_assert_eq!((ledger.known(stem), ledger.pinned(stem), ledger.loaded(stem)), (model.0.contains_key(stem), seen.pinned, model.loaded(stem)), "{} {:?}", stem, step);
                prop_assert_eq!(ledger.page(stem), seen.page.map(Hinstance));
                if let Some(page) = seen.page {
                    prop_assert_eq!(ledger.named(Hinstance(page)), Some(stem));
                }
            }
            let stems = ledger.loaded_stems();
            prop_assert!(stems.windows(2).all(|pair| pair.first() < pair.get(1)) && !stems.contains(&"sakeuser32"));
            prop_assert!(STEMS.iter().filter(|stem| **stem != "sakeuser32" && model.loaded(stem)).all(|stem| stems.contains(stem)));
            prop_assert!(ledger.unmeasured_loads().iter().all(|stem| stems.contains(stem) && !paths::measured_stem(stem)));
        }
    }

    /// 断る読み込み (測っていないパス、あふれる数) は台帳を変えない。
    #[test]
    fn a_refused_count_changes_nothing(steps in steps(), stem in proptest::sample::select(&STEMS[..])) {
        let mut ledger = Ledger::default();
        let mut model = Model::default();
        for step in steps {
            model.apply(step, 0);
            if let Step::Import(stem) = step {
                ledger.import(stem, &format!("{stem}.dll"));
            }
        }
        let before = ledger.clone();
        if ledger.count(stem, None).is_err() {
            prop_assert!(!before.loaded(stem));
            prop_assert_eq!(&ledger, &before);
        }
        for (from, full) in [("winmm", "winmm"), ("riched20", "gdi32")] {
            let mut ledger = before.clone();
            ledger.rows.entry(full.to_owned()).or_default().loads = u32::MAX;
            let full = ledger.clone();
            if !full.loaded(from) || from == "winmm" {
                prop_assert_eq!(ledger.count(from, Some(String::from("path"))), Err(Kernel32Case::LoadCountOverflow));
                prop_assert_eq!(&ledger, &full);
            }
        }
    }

    /// 実行中に読み込んだゲストの DLL の import は、放せる数に変えて放すと、それだけが読み込んでいないものになる。
    #[test]
    fn imports_of_a_guest_dll_can_be_dropped(first in proptest::sample::subsequence(&STEMS[..], 0..6), later in proptest::sample::subsequence(&STEMS[..], 0..6)) {
        let mut ledger = Ledger::default();
        for stem in &first {
            ledger.import(stem, &format!("{stem}.dll"));
        }
        let before = ledger.imported();
        prop_assert!(before.iter().all(|stem| ledger.pinned(stem)));
        for stem in &later {
            ledger.import(stem, &format!("{stem}.dll"));
        }
        let dropped = ledger.release_imports(&before);
        prop_assert!(dropped.iter().all(|stem| ledger.loaded(stem) && !ledger.pinned(stem) && !before.contains(stem)));
        ledger.drop_loads(&dropped);
        prop_assert!(dropped.iter().all(|stem| !ledger.loaded(stem)));
        prop_assert!(before.iter().all(|stem| ledger.pinned(stem)));
        for stem in later {
            prop_assert!(ledger.loaded(stem) || dropped.iter().any(|gone| gone == stem));
        }
    }
}
