//! 四つの関数 ([`Operation`])。

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Flags, Hwnd, Lresult};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation};

use super::{Announce, Call, Changed, View, change, change_ex, resumed};

/// `ChangeDisplaySettingsA(DEVMODEA, 旗)`。
pub struct ChangeDisplaySettingsA;

impl Operation for ChangeDisplaySettingsA {
    type Args = (Va, Flags);
    type State<'a> = View<'a>;
    type Ask = Announce;
    type Next = Answer;

    /// # 契約
    /// - 拒む: 測っていない旗、[`available`] の拒む試し、測っていない DEVMODE と大きさ、ウィンドウのある切り替えは `Halt`
    /// - 後: 試しは画面を変えず、あれば 0、無ければ -2 (8・16 ビットは最後のエラーが ERROR_NO_MORE_FILES)。他は大きさを替え、親の無いウィンドウがあれば最後のエラーを 0 にして WM_DISPLAYCHANGE を送り 0。一覧に無い大きさは -2 @test(sake::guests cdstest::the_default_host_matches_windows) @test(sake::guests screenhd::the_default_host_matches_windows) @test(switching_keeps_the_rules)
    fn start(view: View<'_>, (devmode, flags): (Va, Flags)) -> Changed {
        change(view, Call { text: Encoding::Ansi, old: true, devmode, flags: flags.0 })
    }

    fn resume(_: View<'_>, next: Answer, _: Lresult) -> Changed {
        resumed(next)
    }
}

/// `ChangeDisplaySettingsW(DEVMODEW, 旗)`。
pub struct ChangeDisplaySettingsW;

impl Operation for ChangeDisplaySettingsW {
    type Args = (Va, Flags);
    type State<'a> = View<'a>;
    type Ask = Announce;
    type Next = Answer;

    /// # 契約
    /// - 拒む: dmSize が 220 でない DEVMODEW と、[`ChangeDisplaySettingsA`] の拒むもの
    /// - 後: DEVMODEW で、他は [`ChangeDisplaySettingsA`] と同じ @test(sake::guests chgex::the_default_host_matches_windows) @test(switching_keeps_the_rules)
    fn start(view: View<'_>, (devmode, flags): (Va, Flags)) -> Changed {
        change(view, Call { text: Encoding::Wide, old: false, devmode, flags: flags.0 })
    }

    fn resume(_: View<'_>, next: Answer, _: Lresult) -> Changed {
        resumed(next)
    }
}

/// `ChangeDisplaySettingsExA(装置名, DEVMODEA, ウィンドウ, 旗, 引数)`。
pub struct ChangeDisplaySettingsExA;

impl Operation for ChangeDisplaySettingsExA {
    type Args = (Va, Va, Hwnd, Flags, Va);
    type State<'a> = View<'a>;
    type Ask = Announce;
    type Next = Answer;

    /// # 契約
    /// - 拒む: 読めない装置名、試しでない呼び出しの引数、[`ChangeDisplaySettingsA`] の拒むもの、156 でない dmSize
    /// - 後: 他の装置名か NULL でないウィンドウは -5、他は [`ChangeDisplaySettingsA`] と同じ @test(sake::guests chgex::the_default_host_matches_windows) @test(switching_keeps_the_rules)
    fn start(view: View<'_>, (device, devmode, hwnd, flags, param): (Va, Va, Hwnd, Flags, Va)) -> Changed {
        change_ex(view, Call { text: Encoding::Ansi, old: false, devmode, flags: flags.0 }, device, (hwnd, param))
    }

    fn resume(_: View<'_>, next: Answer, _: Lresult) -> Changed {
        resumed(next)
    }
}

/// `ChangeDisplaySettingsExW(装置名, DEVMODEW, ウィンドウ, 旗, 引数)`。
pub struct ChangeDisplaySettingsExW;

impl Operation for ChangeDisplaySettingsExW {
    type Args = (Va, Va, Hwnd, Flags, Va);
    type State<'a> = View<'a>;
    type Ask = Announce;
    type Next = Answer;

    /// # 契約
    /// - 拒む: [`ChangeDisplaySettingsExA`] の拒むもの (dmSize は 220)
    /// - 後: DEVMODEW と UTF-16 の装置名で、他は [`ChangeDisplaySettingsExA`] と同じ @test(sake::guests chgex::the_default_host_matches_windows) @test(switching_keeps_the_rules)
    fn start(view: View<'_>, (device, devmode, hwnd, flags, param): (Va, Va, Hwnd, Flags, Va)) -> Changed {
        change_ex(view, Call { text: Encoding::Wide, old: false, devmode, flags: flags.0 }, device, (hwnd, param))
    }

    fn resume(_: View<'_>, next: Answer, _: Lresult) -> Changed {
        resumed(next)
    }
}
