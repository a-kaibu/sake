//! 装置の状態を変える操作。

use kome::ObjectId;
use sake_input_core::dinput::layout::Layout;
use crate::object::Edition;
use sake_user32_core::pointer::Travel;
use super::*;

impl Device {
    /// イベントを据える (`None` は外す)。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED。据えたイベントがあるのに別に据えようとすれば何も変えずに DIERR_HASEVENT、他は据えて DI_OK @test(sake::guests dinputnotify::the_default_host_matches_windows)
    #[must_use]
    pub const fn set_event(&mut self, front: Front, event: Option<ObjectId>) -> u32 {
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return DIERR_ACQUIRED;
        }
        if event.is_some() && self.event.is_some() {
            return DIERR_HASEVENT;
        }
        self.event = event;
        DI_OK
    }

    /// バッファの大きさを据える。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED、他は据えて DI_OK @test(sake::guests dinputdata::the_default_host_matches_windows)
    #[must_use]
    pub const fn set_buffer(&mut self, front: Front, size: u32) -> u32 {
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return DIERR_ACQUIRED;
        }
        self.buffer = size;
        DI_OK
    }

    /// 軸の形式を据える。キーボードは成功も S_FALSE。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED、他は据えて `done` @test(sake::guests dinputdata::the_default_host_matches_windows)
    #[must_use]
    pub const fn set_absolute(&mut self, front: Front, absolute: bool, done: u32) -> u32 {
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return DIERR_ACQUIRED;
        }
        self.absolute = Some(absolute);
        done
    }

    /// 据えた形式を忘れる。オブジェクトの割り当てに失敗した SetDataFormat は前の形式も残さない
    /// (guest/dinputformat.golden の n.bad と n.kept)。
    pub const fn forget_format(&mut self) {
        self.format = None;
    }

    /// 取得していた間の動き `moved` を足して、今の合計を返す。
    #[must_use]
    pub const fn carry(&mut self, moved: Travel) -> Travel {
        self.carried = self.carried.and(moved);
        self.carried
    }

    /// データの形式を据える (形式は caller が確かめた)。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED、他は据えて DI_OK @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_device_steps)
    #[flux_rs::spec(fn(&mut Self, Front, Layout) -> u32)]
    #[must_use]
    pub const fn set_format(&mut self, front: Front, layout: Layout) -> u32 {
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return DIERR_ACQUIRED;
        }
        self.format = Some(layout);
        self.absolute = None;
        DI_OK
    }

    /// 協調レベルを据える。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED、他は据えて DI_OK @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_device_steps)
    #[flux_rs::spec(fn(&mut Self, Front, Level) -> u32)]
    #[must_use]
    pub const fn set_level(&mut self, front: Front, level: Level) -> u32 {
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return DIERR_ACQUIRED;
        }
        self.level = level;
        DI_OK
    }

    /// 取得する。`keys` は今までに届いたキーの出来事の数。
    ///
    /// # 契約
    /// - 後: 形式を据えていなければ DIERR_INVALIDPARAM、既に取得していれば S_FALSE でどちらも何も変えない。DISCL_FOREGROUND のウィンドウが前面でなければ、失った取得も忘れて DIERR_OTHERAPPHASPRIO。他は取得して DI_OK @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(dinput_device_steps)
    #[flux_rs::spec(fn(&mut Self, Front, u64) -> Acquired)]
    #[must_use]
    pub fn acquire(&mut self, front: Front, keys: u64) -> Acquired {
        if self.format.is_none() {
            return Acquired { result: DIERR_INVALIDPARAM, foreground: false };
        }
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return Acquired { result: S_FALSE, foreground: false };
        }
        let losses = match (self.level, front.losses) {
            (Level::Unset | Level::Background, _) => None,
            (Level::Foreground(hwnd) | Level::Exclusive(hwnd), Some(losses)) if front.hwnd == Some(hwnd) => Some(losses),
            (Level::Foreground(_) | Level::Exclusive(_), _) => {
                self.hold = Hold::Idle;
                return Acquired { result: DIERR_OTHERAPPHASPRIO, foreground: false };
            }
        };
        self.hold = Hold::Held { since: keys, losses };
        Acquired { result: DI_OK, foreground: losses.is_some() }
    }

    /// 取得をやめる。
    ///
    /// # 契約
    /// - 後: 取得していない。取得していれば DI_OK、取得していないか失っていれば S_FALSE @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(dinput_device_steps)
    #[flux_rs::spec(fn(&mut Self, Front) -> u32)]
    #[must_use]
    pub const fn unacquire(&mut self, front: Front) -> u32 {
        let held = matches!(self.standing(front), Standing::Acquired { .. });
        self.hold = Hold::Idle;
        if held { DI_OK } else { S_FALSE }
    }

    /// Poll の答え。キーボードとマウスは取得していれば読むものが無い (DirectInput 8 は S_FALSE の DI_NOEFFECT、dinput.dll は DI_OK)。
    ///
    /// # 契約
    /// - 後: 取得していなければ DIERR_NOTACQUIRED、失っていれば DIERR_INPUTLOST、取得していれば世代の値。形式を据えたかは見ない @test(sake::guests dinputcaps::the_default_host_matches_windows) @kani(dinput_device_steps)
    #[must_use]
    pub const fn poll(&self, front: Front, edition: Edition) -> u32 {
        match (self.standing(front), edition) {
            (Standing::Idle, _) => DIERR_NOTACQUIRED,
            (Standing::Lost, _) => DIERR_INPUTLOST,
            (Standing::Acquired { .. }, Edition::Eight) => S_FALSE,
            (Standing::Acquired { .. }, Edition::Classic) => DI_OK,
        }
    }

    /// `size` バイトの状態を読めるか。読めるなら、据えた形と、取得したときまでに届いたキーの出来事の数。
    ///
    /// # 契約
    /// - 拒む: 取得していなければ DIERR_NOTACQUIRED、失っていれば (次の取得か解放まで何度でも) DIERR_INPUTLOST、大きさが据えた形の大きさでなければ DIERR_INVALIDPARAM
    /// - 後: 据えた形と、取得したときまでに届いたキーの出来事の数 @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(dinput_device_steps)
    pub const fn readable(&self, front: Front, size: u32) -> Result<(Layout, u64), u32> {
        match (self.standing(front), self.format) {
            (Standing::Idle, _) => Err(DIERR_NOTACQUIRED),
            (Standing::Lost, _) => Err(DIERR_INPUTLOST),
            (Standing::Acquired { since }, Some(layout)) if size == layout.size() => Ok((layout, since)),
            (Standing::Acquired { .. }, Some(_) | None) => Err(DIERR_INVALIDPARAM),
        }
    }
}
