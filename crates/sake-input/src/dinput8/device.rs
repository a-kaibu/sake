//! 装置の取得の規則: 協調レベル・取得・失うこと・状態を読めるか。ゲストのメモリにも窓にも触れない純粋な規則で、全ての入力を
//! Kani で確かめ、Windows 実機 (guest/dinput8.golden・guest/dinputfg.golden) と照合する。

mod changes;
mod rules;
pub(crate) use self::rules::{Level, Front, Acquired, Before, error_after_acquire, error_after_unacquire, LevelAnswer, level};
use kome::ObjectId;
use sake_save::Save;
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::guids::Instance;
use sake::win::args::Hwnd;
use sake_user32::Travel;

/// S_FALSE (取得は既に取得していた、解放は取得していなかった)。
pub(crate) const S_FALSE: u32 = 1;
/// DI_OK。
pub(crate) const DI_OK: u32 = 0;
/// E_INVALIDARG。
pub(crate) const DIERR_INVALIDPARAM: u32 = 0x8007_0057;
/// DISCL_* の組み合わせが装置に許されない (E_NOTIMPL)。
const DIERR_UNSUPPORTED: u32 = 0x8000_4001;
/// 協調レベルのウィンドウのハンドルが無い (E_HANDLE)。
pub(crate) const E_HANDLE: u32 = 0x8007_0006;
/// 前面でないので取得できない (E_ACCESSDENIED)。
const DIERR_OTHERAPPHASPRIO: u32 = 0x8007_0005;
/// 取得していない。
pub(crate) const DIERR_NOTACQUIRED: u32 = 0x8007_000C;
/// 取得していたが失った。
pub(crate) const DIERR_INPUTLOST: u32 = 0x8007_001E;
/// 据えたイベントがある (HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED))。
const DIERR_HASEVENT: u32 = 0x8007_0005;
/// 取得している間は変えられない。
pub(crate) const DIERR_ACQUIRED: u32 = 0x8007_00AA;

/// DISCL_EXCLUSIVE・DISCL_NONEXCLUSIVE・DISCL_FOREGROUND・DISCL_BACKGROUND。
const EXCLUSIVE: u32 = 1;
const NONEXCLUSIVE: u32 = 2;
const FOREGROUND: u32 = 4;
const BACKGROUND: u32 = 8;
const NOWINKEY: u32 = 0x10;

/// 取得。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Hold {
    /// 取得していない。
    #[save(1)]
    Idle,
    /// 取得した。
    #[save(2)]
    Held {
        /// 取得したときまでに届いたキーの出来事の数 (これより後の出来事だけが状態に出る)。
        #[save(1)]
        since: u64,
        /// 前面に結び付いた取得なら、取得したときまでに協調レベルのウィンドウが活性でなくなった回数。
        #[save(2)]
        losses: Option<u32>,
    },
}

/// 今の取得の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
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
pub(crate) struct Device {
    /// 据えたデータの形式 (据えていなければ `None`)。
    #[save(1)]
    format: Option<Layout>,
    /// 協調レベル。
    #[save(2)]
    level: Level,
    /// 取得。
    #[save(3)]
    hold: Hold,
    /// 取得している間のマウスの動きの合計 (絶対の軸の量)。
    #[save(4, absent = STILL)]
    carried: Travel,
    /// 出来事の行き先の番号 (まだ取得していなければ 0)。
    #[save(5, absent = 0)]
    feed: u32,
    /// DIPROP_BUFFERSIZE (0 は緩衝しない)。
    #[save(6, absent = 0)]
    buffer: u32,
    /// DIPROP_AXISMODE で据えた、軸の量が合計か。据えていなければ形式のまま。
    #[save(7, absent = None)]
    absolute: Option<bool>,
    /// SetEventNotification で据えたイベント。
    #[save(8, absent = None)]
    event: Option<ObjectId>,
    /// システムの装置か、エミュレーションの別名か。
    #[save(9, absent = Instance::System)]
    instance: Instance,
    /// DIPROP_FFGAIN。
    #[save(10, absent = FULL_GAIN)]
    gain: u32,
}

/// DIPROP_FFGAIN の初めの値。
const FULL_GAIN: u32 = 10_000;

/// 動きの無い合計。
const STILL: Travel = Travel { x: 0, y: 0, wheel: 0 };

impl Device {
    /// 作ったばかりの装置。
    pub(crate) const NEW: Device = Device { format: None, level: Level::Unset, hold: Hold::Idle, carried: STILL, feed: 0, buffer: 0, absolute: None, event: None, instance: Instance::System, gain: FULL_GAIN };

    /// 装置の GUID が `instance` の、作ったばかりの装置。
    pub(crate) const fn new(instance: Instance) -> Device {
        Device { instance, ..Self::NEW }
    }

    /// DIPROP_FFGAIN。
    pub(crate) const fn gain(&self) -> u32 {
        self.gain
    }

    /// DIPROP_FFGAIN を据える。
    pub(crate) const fn set_gain(&mut self, gain: u32) {
        self.gain = gain;
    }

    /// 取得しているか。
    pub(crate) const fn holds(&self, front: Front) -> bool {
        matches!(self.standing(front), Standing::Acquired { .. })
    }

    /// システムの装置か別名か。
    pub(crate) const fn instance(&self) -> Instance {
        self.instance
    }

    /// 前面に結び付いた協調レベルのウィンドウ。
    ///
    /// # 契約
    /// - 拒む: DISCL_FOREGROUND の協調レベルでなければ `None`
    /// - 後: DISCL_FOREGROUND のウィンドウ @kani(dinput_device_steps)
    pub(crate) const fn window(&self) -> Option<Hwnd> {
        match self.level {
            Level::Foreground(hwnd) => Some(hwnd),
            Level::Unset | Level::Background => None,
        }
    }

    /// 前面が `front` の今の取得の状態。
    ///
    /// # 契約
    /// - 後: 取得していなければ `Idle`、前面に結び付いた取得の後で協調レベルのウィンドウが活性でなくなったか無くなっていれば `Lost`、他は `Acquired` @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(dinput_device_steps)
    pub(crate) const fn standing(&self, front: Front) -> Standing {
        match self.hold {
            Hold::Idle => Standing::Idle,
            Hold::Held { losses: Some(losses), .. } if !matches!(front.losses, Some(now) if now == losses) => Standing::Lost,
            Hold::Held { since, .. } => Standing::Acquired { since },
        }
    }

    /// 据えた形式 (据えていなければ `None`)。
    pub(crate) const fn format(&self) -> Option<Layout> {
        self.format
    }

    /// 出来事の行き先の番号 (まだ取得していなければ 0)。
    pub(crate) const fn feed(&self) -> u32 {
        self.feed
    }

    /// 出来事の行き先の番号を覚える。
    pub(crate) const fn listen(&mut self, feed: u32) {
        self.feed = feed;
    }

    /// DIPROP_BUFFERSIZE。
    pub(crate) const fn buffer(&self) -> u32 {
        self.buffer
    }

    /// DIPROP_AXISMODE で据えた軸の形式。
    pub(crate) const fn absolute(&self) -> Option<bool> {
        self.absolute
    }

    /// SetEventNotification で据えたイベント。
    pub(crate) const fn event(&self) -> Option<ObjectId> {
        self.event
    }

    /// 取得している間の動きの合計。
    pub(crate) const fn carried(&self) -> Travel {
        self.carried
    }

    /// 前面に結び付いた取得の、ウィンドウと、取得したときまでに活性でなくなった回数。
    pub(crate) const fn watched(&self) -> Option<(Hwnd, u32)> {
        match (self.level, self.hold) {
            (Level::Foreground(hwnd), Hold::Held { losses: Some(losses), .. }) => Some((hwnd, losses)),
            (Level::Foreground(_) | Level::Unset | Level::Background, _) => None,
        }
    }
}
