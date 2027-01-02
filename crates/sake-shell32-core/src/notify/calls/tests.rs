//! 関数の性質。

use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::step::Answer;
use sake_winapi::word::Word;

use super::{Ansi, E_FAIL, Wide, shell_notify_icon, shell_notify_icon_get_rect};
use crate::shell::testing::{Alone, DESKTOP, TEXT};

/// 大きさ、ウィンドウ、番号だけを持つ 32 ビットの `NOTIFYICONDATA` を置く。
fn data(alone: &mut Alone, window: u32, id: u32) -> Va {
    let mut bytes = Vec::new();
    for word in [508, window, id, 0] {
        bytes.extend_from_slice(&u32::to_le_bytes(word));
    }
    alone.put(TEXT, &bytes)
}

proptest! {
    /// 登録は一度だけ成り、消すまで変えられる。
    #[test]
    fn prop_an_icon_is_added_once(id in any::<u32>(), wide in any::<bool>()) {
        let mut alone = Alone::new(Word::Narrow);
        let at = data(&mut alone, DESKTOP, id);
        let mut call = |message| {
            let args = (Number(message), Ptr::new(at.get().into()));
            if wide { shell_notify_icon::<Wide>(&mut alone, args) } else { shell_notify_icon::<Ansi>(&mut alone, args) }.expect("止まらない")
        };
        let (done, failed) = (Answer::fail(WinError::SUCCESS, 1), Answer::fail(WinError::FAILED, 0));
        prop_assert_eq!([call(1), call(0), call(0), call(1), call(2), call(2), call(5)], [failed, done, failed, done, done, failed, failed]);
    }

    /// 登録の無いアイコンは矩形が無い。
    #[test]
    fn prop_an_unregistered_icon_has_no_rect(id in any::<u32>()) {
        let mut alone = Alone::new(Word::Narrow);
        let at = data(&mut alone, DESKTOP, id);
        let mut bytes = 28_u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&DESKTOP.to_le_bytes());
        bytes.extend_from_slice(&id.to_le_bytes());
        bytes.extend_from_slice(&[0; 16]);
        let identifier = alone.put(TEXT.saturating_add(0x100), &bytes);
        let done = shell_notify_icon_get_rect(&mut alone, (Ptr::new(identifier.get().into()), at)).expect("止まらない");
        prop_assert_eq!(done, Answer::new(E_FAIL));
    }
}
