use proptest::prelude::*;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::callbacks::Lists;

/// 呼び返しが初めの `last` 回だけ 1 を返し、次に 0 を返すときの、呼ばれた引数。
fn heard<L: for<'a> List<State<'a> = (), Ask = Invoke>>(args: L::Args, last: usize) -> Result<(Vec<Vec<Argument>>, Answer), Halt> {
    let mut seen = Vec::new();
    let mut step = Lists::<L>::start((), args)?;
    loop {
        match step {
            Step::Done(answer) => return Ok((seen, answer)),
            Step::Ask(invoke, next) => {
                let value = u32::from(seen.len() < last);
                seen.push(invoke.args);
                step = Lists::<L>::resume((), next, Returned { value, blocks: Vec::new() })?;
            }
        }
    }
}

proptest! {
    /// 地域の番号は 8 桁の 16 進と終わりの 0。止めた所までの列は、止めない列の初め。
    #[test]
    fn every_locale_is_spelled_in_eight_digits(flags in prop::sample::select(vec![0_u32, 1, 2, 4]), last in 0_usize..8) {
        let (all, answer) = heard::<EnumSystemLocalesA>((Va::new(1), Flags(flags)), usize::MAX)?;
        prop_assert_eq!(answer, Answer::new(TRUE));
        for call in &all {
            let [Argument::Block(text)] = call.as_slice() else { panic!("文字列だけ") };
            let (end, digits) = text.split_last().unwrap();
            prop_assert!(*end == 0 && digits.len() == 8 && digits.iter().all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f')));
        }
        let (some, stopped) = heard::<EnumSystemLocalesA>((Va::new(1), Flags(flags)), last)?;
        prop_assert_eq!(stopped, Answer::new(TRUE));
        prop_assert_eq!(&some[..], &all[..all.len().min(last.saturating_add(1))]);
    }

    /// どの呼び返しも名前・旗・lParam の三つ。
    #[test]
    fn every_call_carries_the_parameter(flags in prop::sample::select(vec![3_u32, 4]), param in any::<u32>()) {
        let (all, _) = heard::<EnumSystemLocalesEx>((Va::new(1), Flags(flags), Param(param), Reserved(0)), usize::MAX)?;
        prop_assert!(!all.is_empty());
        for call in all {
            prop_assert!(matches!(call.as_slice(), [Argument::Block(name), Argument::Value(_), Argument::Value(given)] if name.ends_with(&[0, 0]) && *given == param));
        }
    }
}
