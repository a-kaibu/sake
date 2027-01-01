//! 装置の取得の規則: 協調レベル・取得・失うこと・状態を読めるか。ゲストのメモリにも窓にも触れない純粋な規則で、全ての入力を
//! Kani で確かめ、Windows 実機 (guest/dinput8.golden・guest/dinputfg.golden) と照合する。

mod changes;
mod rules;
pub use self::rules::{Level, Front, Acquired, Before, error_after_acquire, error_after_unacquire, LevelAnswer, level};
use kome::ObjectId;
use sake_save::Save;
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::guids::Instance;
use sake_winapi::args::Hwnd;
use sake_user32_core::pointer::Travel;

/// S_FALSE (取得は既に取得していた、解放は取得していなかった)。
pub const S_FALSE: u32 = 1;
/// DI_OK。
pub const DI_OK: u32 = 0;
/// E_INVALIDARG。
pub const DIERR_INVALIDPARAM: u32 = 0x8007_0057;
/// DISCL_* の組み合わせが装置に許されない (E_NOTIMPL)。
const DIERR_UNSUPPORTED: u32 = 0x8000_4001;
/// 協調レベルのウィンドウのハンドルが無い (E_HANDLE)。
pub const E_HANDLE: u32 = 0x8007_0006;
/// 前面でないので取得できない (E_ACCESSDENIED)。
const DIERR_OTHERAPPHASPRIO: u32 = 0x8007_0005;
/// 取得していない。
pub const DIERR_NOTACQUIRED: u32 = 0x8007_000C;
/// 取得していたが失った。
pub const DIERR_INPUTLOST: u32 = 0x8007_001E;
/// 据えたイベントがある (HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED))。
pub(crate) const DIERR_HASEVENT: u32 = 0x8007_0005;
/// 取得している間は変えられない。
pub const DIERR_ACQUIRED: u32 = 0x8007_00AA;


/// 取得。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Hold {
    /// 取得していない。
    Idle,
    /// 取得した。
    Held {
        /// 取得したときまでに届いたキーの出来事の数 (これより後の出来事だけが状態に出る)。
        since: u64,
        /// 前面に結び付いた取得なら、取得したときまでに協調レベルのウィンドウが活性でなくなった回数。
        losses: Option<u32>,
    },
}

/// 今の取得の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// 取得していない。
    Idle,
    /// 取得している。`since` の後のキーの出来事だけが状態に出る。
    Acquired {
        /// 取得したときまでに届いたキーの出来事の数。
        since: u64,
    },
    /// 取得した後で前面を失った。
    Lost,
}

/// 装置の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Device {
    /// 据えたデータの形式 (据えていなければ `None`)。
    format: Option<Layout>,
    /// 協調レベル。
    level: Level,
    /// 取得。
    hold: Hold,
    /// 取得している間のマウスの動きの合計 (絶対の軸の量)。
    carried: Travel,
    /// 出来事の行き先の番号 (まだ取得していなければ 0)。
    feed: u32,
    /// DIPROP_BUFFERSIZE (0 は緩衝しない)。
    buffer: u32,
    /// DIPROP_AXISMODE で据えた、軸の量が合計か。据えていなければ形式のまま。
    absolute: Option<bool>,
    /// SetEventNotification で据えたイベント。
    event: Option<ObjectId>,
    /// システムの装置か、エミュレーションの別名か。
    instance: Instance,
    /// DIPROP_FFGAIN。
    gain: u32,
}

/// DIPROP_FFGAIN の初めの値。
const FULL_GAIN: u32 = 10_000;

/// 動きの無い合計。
const STILL: Travel = Travel { x: 0, y: 0, wheel: 0 };

impl Device {
    /// 作ったばかりの装置。
    pub const NEW: Device = Device { format: None, level: Level::Unset, hold: Hold::Idle, carried: STILL, feed: 0, buffer: 0, absolute: None, event: None, instance: Instance::System, gain: FULL_GAIN };

    /// 装置の GUID が `instance` の、作ったばかりの装置。
    #[must_use]
    pub const fn new(instance: Instance) -> Device {
        Device { instance, ..Self::NEW }
    }

    /// DIPROP_FFGAIN。
    #[must_use]
    pub const fn gain(&self) -> u32 {
        self.gain
    }

    /// DIPROP_FFGAIN を据える。
    pub const fn set_gain(&mut self, gain: u32) {
        self.gain = gain;
    }

    /// 取得しているか。
    #[must_use]
    pub const fn holds(&self, front: Front) -> bool {
        matches!(self.standing(front), Standing::Acquired { .. })
    }

    /// システムの装置か別名か。
    #[must_use]
    pub const fn instance(&self) -> Instance {
        self.instance
    }

    /// 前面に結び付いた協調レベルのウィンドウ。
    ///
    /// # 契約
    /// - 拒む: DISCL_FOREGROUND の協調レベルでなければ `None`
    /// - 後: DISCL_FOREGROUND のウィンドウ @kani(dinput_device_steps)
    #[must_use]
    pub const fn window(&self) -> Option<Hwnd> {
        match self.level {
            Level::Foreground(hwnd) | Level::Exclusive(hwnd) => Some(hwnd),
            Level::Unset | Level::Background => None,
        }
    }

    /// 排他の協調レベルか。
    ///
    /// # 契約
    /// - 後: DISCL_EXCLUSIVE の協調レベルのときだけ真 @test(sake::guests dinputexcl::the_default_host_matches_windows)
    #[must_use]
    pub const fn exclusive(&self) -> bool {
        matches!(self.level, Level::Exclusive(_))
    }

    /// 前面が `front` の今の取得の状態。
    ///
    /// # 契約
    /// - 後: 取得していなければ `Idle`、前面に結び付いた取得の後で協調レベルのウィンドウが活性でなくなったか無くなっていれば `Lost`、他は `Acquired` @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(dinput_device_steps)
    #[must_use]
    pub const fn standing(&self, front: Front) -> Standing {
        match self.hold {
            Hold::Idle => Standing::Idle,
            Hold::Held { losses: Some(losses), .. } if !matches!(front.losses, Some(now) if now == losses) => Standing::Lost,
            Hold::Held { since, .. } => Standing::Acquired { since },
        }
    }

    /// 据えた形式 (据えていなければ `None`)。
    #[must_use]
    pub const fn format(&self) -> Option<Layout> {
        self.format
    }

    /// 出来事の行き先の番号 (まだ取得していなければ 0)。
    #[must_use]
    pub const fn feed(&self) -> u32 {
        self.feed
    }

    /// 出来事の行き先の番号を覚える。
    pub const fn listen(&mut self, feed: u32) {
        self.feed = feed;
    }

    /// DIPROP_BUFFERSIZE。
    #[must_use]
    pub const fn buffer(&self) -> u32 {
        self.buffer
    }

    /// DIPROP_AXISMODE で据えた軸の形式。
    #[must_use]
    pub const fn absolute(&self) -> Option<bool> {
        self.absolute
    }

    /// SetEventNotification で据えたイベント。
    #[must_use]
    pub const fn event(&self) -> Option<ObjectId> {
        self.event
    }

    /// 取得している間の動きの合計。
    #[must_use]
    pub const fn carried(&self) -> Travel {
        self.carried
    }

    /// 前面に結び付いた取得の、ウィンドウと、取得したときまでに活性でなくなった回数。
    #[must_use]
    pub const fn watched(&self) -> Option<(Hwnd, u32)> {
        match (self.level, self.hold) {
            (Level::Foreground(hwnd) | Level::Exclusive(hwnd), Hold::Held { losses: Some(losses), .. }) => Some((hwnd, losses)),
            (Level::Foreground(_) | Level::Exclusive(_) | Level::Unset | Level::Background, _) => None,
        }
    }
}

#[cfg(test)]
mod tests;
