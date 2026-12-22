//! 入力文脈の状態 (`held`) と変化の知らせ (`notices`)、既定の IME のウィンドウの引数 (`answers`) の性質。Windows 実機との照合は guest/imewnd.c の縦断試験。

use super::{Status, answers, held, notices};
use crate::run::CodePage;
use crate::win::cases::Imm32Case;
use crate::win::user32::Hwnd;

/// 変わった欄だけを、開け閉め・変換の方式・文の方式の決まった番号で知らせる。任意の二つの状態。
#[kani::proof]
#[kani::unwind(1)]
fn imm_status_notices() {
    let before = Status { open: kani::any(), conversion: kani::any(), sentence: kani::any() };
    let after = Status { open: kani::any(), conversion: kani::any(), sentence: kani::any() };
    let [open, conversion, sentence] = notices(before, after);
    assert!(open == if before.open == after.open { None } else { Some(8) });
    assert!(conversion == if before.conversion == after.conversion { None } else { Some(6) });
    assert!(sentence == if before.sentence == after.sentence { None } else { Some(7) });
    assert_eq!(before == after, open.is_none() && conversion.is_none() && sentence.is_none());
}

/// NULL は状態が無く、既定の入力文脈は書いた状態か初めの状態 (閉じていて文の方式は 8) で、他は拒む。任意の番号と状態。
#[kani::proof]
#[kani::unwind(1)]
fn imm_held_status() {
    let context: u32 = kani::any();
    let default = if kani::any() { Some(kani::any::<u32>()) } else { None };
    let status = Status { open: kani::any(), conversion: kani::any(), sentence: kani::any() };
    let written = if kani::any() { Some(status) } else { None };
    let (page, first) = if kani::any() { (CodePage::Western, 0x01) } else { (CodePage::Japanese, 0x19) };
    match held(context, default, written, page) {
        Ok(None) => assert_eq!(context, 0),
        Ok(Some(now)) => {
            assert!(context != 0 && default == Some(context));
            assert!(now == written.unwrap_or(Status { open: false, conversion: first, sentence: 8 }));
        }
        Err(Imm32Case::UnknownContext) => assert!(context != 0 && default != Some(context)),
        Err(_) => unreachable!(),
    }
}

/// NULL と自分のウィンドウだけが既定の IME のウィンドウを答え、無いウィンドウは失敗、他のスレッドのウィンドウは拒む。
#[kani::proof]
#[kani::unwind(1)]
fn imm_answers_default_window() {
    let hwnd = Hwnd(kani::any());
    let own = if kani::any() { Some(kani::any::<bool>()) } else { None };
    match answers(hwnd, own) {
        Ok(true) => assert!(hwnd.0 == 0 || own == Some(true)),
        Ok(false) => assert!(hwnd.0 != 0 && own.is_none()),
        Err(Imm32Case::OtherThreadsWindow) => assert!(hwnd.0 != 0 && own == Some(false)),
        Err(_) => unreachable!(),
    }
}
