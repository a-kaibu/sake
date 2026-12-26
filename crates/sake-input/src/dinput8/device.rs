//! 装置の取得の規則: 協調レベル・取得・失うこと・状態を読めるか。ゲストのメモリにも窓にも触れない純粋な規則で、全ての入力を
//! Kani で確かめ、Windows 実機 (guest/dinput8.golden・guest/dinputfg.golden) と照合する。

use kome::ObjectId;
use sake_save::Save;
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::guids::Instance;
use super::object::Edition;
use sake::win::error::WinError;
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

/// 協調レベル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Level {
    /// まだ据えていない (前面でなくても取得できる)。
    #[save(1)]
    Unset,
    /// DISCL_NONEXCLUSIVE | DISCL_BACKGROUND。
    #[save(2)]
    Background,
    /// DISCL_NONEXCLUSIVE | DISCL_FOREGROUND とそのウィンドウ。
    #[save(3)]
    Foreground(#[save(1)] Hwnd),
}

/// 前面のウィンドウと、装置の協調レベルのウィンドウが活性でなくなった回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Front {
    /// このプロセスの前面のウィンドウ。
    pub(crate) hwnd: Option<Hwnd>,
    /// 協調レベルのウィンドウに WM_ACTIVATE (WA_INACTIVE) が届いた回数。協調レベルにウィンドウが無いか、もう無ければ `None`。
    pub(crate) losses: Option<u32>,
}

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

/// 取得の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Acquired {
    /// 返す値。
    pub(crate) result: u32,
    /// 前面のウィンドウに結び付けて (DISCL_FOREGROUND) 取得したか。
    pub(crate) foreground: bool,
}

/// 取得の前の、最後のエラーに効く様子 (DLL ごとに違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Before {
    /// dinput.dll。
    Classic {
        /// 他の dinput.dll の装置を取得しているか。
        others: bool,
    },
    /// dinput8.dll。
    Eight {
        /// このプロセスで初めての取得か。
        first: bool,
    },
}

/// 成功した取得の後の最後のエラー (`None` は変えない)。`foreground` は [`Acquired::foreground`]。
///
/// # 契約
/// - 拒む: 無し
/// - 後: dinput.dll は、他の装置を取得していなくて DISCL_FOREGROUND なら 0、他は ERROR_INVALID_HANDLE。dinput8.dll は、DISCL_FOREGROUND かプロセスで初めての取得なら 0、他は変えない @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_last_errors)
///
/// 篩型で絞らない: どの組でも (場合を分けるだけ)
pub(crate) const fn error_after_acquire(before: Before, foreground: bool) -> Option<WinError> {
    match (before, foreground) {
        (Before::Classic { others: false } | Before::Eight { .. }, true) | (Before::Eight { first: true }, false) => Some(WinError::SUCCESS),
        (Before::Classic { .. }, _) => Some(WinError::INVALID_HANDLE),
        (Before::Eight { first: false }, false) => None,
    }
}

/// 解放の答え `result` の後の最後のエラー (`None` は変えない)。
///
/// # 契約
/// - 拒む: 無し
/// - 後: dinput.dll の、取得していた装置の解放だけが ERROR_INVALID_HANDLE にする @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @kani(dinput_last_errors)
///
/// 篩型で絞らない: 答えはどの値でも (比べるだけ)
pub(crate) const fn error_after_unacquire(edition: Edition, result: u32) -> Option<WinError> {
    match edition {
        Edition::Classic if result == DI_OK => Some(WinError::INVALID_HANDLE),
        Edition::Classic | Edition::Eight => None,
    }
}

/// SetCooperativeLevel の旗とウィンドウの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LevelAnswer {
    /// 据えてよい協調レベル。
    Set(Level),
    /// 失敗の値。
    Fail(u32),
    /// Windows で測っていない。
    Unmeasured,
}

/// SetCooperativeLevel(`hwnd`, `flags`) の答え (取得している装置は別に断る)。
///
/// # 契約
/// - 拒む: DISCL_EXCLUSIVE と DISCL_FOREGROUND の組は `Unmeasured`
/// - 後: 排他の二つの旗のちょうど一つと、前面の二つの旗のちょうど一つと、DISCL_NOWINKEY の有無だけでなければ DIERR_INVALIDPARAM。DISCL_NONEXCLUSIVE | DISCL_BACKGROUND の他の NULL のウィンドウは E_HANDLE。DISCL_BACKGROUND と DISCL_EXCLUSIVE か DISCL_NOWINKEY の組は E_NOTIMPL。他はその協調レベルで、DISCL_NOWINKEY は装置の状態にもウィンドウに届くキーにも出ない (止めるのはシェルのキーで、ゲストから見えない) @test(sake::guests dinputlevel::the_default_host_matches_windows) @kani(dinput_cooperative_level)
///
/// 篩型で絞らない: 旗とハンドルはどの値でも (比べるだけ)
pub(crate) const fn level(hwnd: Hwnd, flags: u32) -> LevelAnswer {
    if flags & !(EXCLUSIVE | NONEXCLUSIVE | FOREGROUND | BACKGROUND | NOWINKEY) != 0 {
        return LevelAnswer::Fail(DIERR_INVALIDPARAM);
    }
    match (flags & (EXCLUSIVE | NONEXCLUSIVE), flags & (FOREGROUND | BACKGROUND)) {
        (NONEXCLUSIVE, BACKGROUND) if flags & NOWINKEY == 0 => LevelAnswer::Set(Level::Background),
        (NONEXCLUSIVE, BACKGROUND) => LevelAnswer::Fail(DIERR_UNSUPPORTED),
        (EXCLUSIVE | NONEXCLUSIVE, FOREGROUND | BACKGROUND) if hwnd.0 == 0 => LevelAnswer::Fail(E_HANDLE),
        (NONEXCLUSIVE, FOREGROUND) => LevelAnswer::Set(Level::Foreground(hwnd)),
        (EXCLUSIVE, BACKGROUND) => LevelAnswer::Fail(DIERR_UNSUPPORTED),
        (EXCLUSIVE, FOREGROUND) => LevelAnswer::Unmeasured,
        _ => LevelAnswer::Fail(DIERR_INVALIDPARAM),
    }
}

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
    ///
    /// 篩型で絞らない: 回数はどの値でも (比べるだけ)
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

    /// イベントを据える (`None` は外す)。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED。据えたイベントがあるのに別に据えようとすれば何も変えずに DIERR_HASEVENT、他は据えて DI_OK @test(sake::guests dinputnotify::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    pub(crate) const fn set_event(&mut self, front: Front, event: Option<ObjectId>) -> u32 {
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return DIERR_ACQUIRED;
        }
        if event.is_some() && self.event.is_some() {
            return DIERR_HASEVENT;
        }
        self.event = event;
        DI_OK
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

    /// バッファの大きさを据える。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED、他は据えて DI_OK @test(sake::guests dinputdata::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    pub(crate) const fn set_buffer(&mut self, front: Front, size: u32) -> u32 {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    pub(crate) const fn set_absolute(&mut self, front: Front, absolute: bool, done: u32) -> u32 {
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return DIERR_ACQUIRED;
        }
        self.absolute = Some(absolute);
        done
    }

    /// 据えた形式を忘れる。オブジェクトの割り当てに失敗した SetDataFormat は前の形式も残さない
    /// (guest/dinputformat.golden の n.bad と n.kept)。
    pub(crate) const fn forget_format(&mut self) {
        self.format = None;
    }

    /// 取得していた間の動き `moved` を足して、今の合計を返す。
    pub(crate) const fn carry(&mut self, moved: Travel) -> Travel {
        self.carried = self.carried.and(moved);
        self.carried
    }

    /// データの形式を据える (形式は caller が確かめた)。
    ///
    /// # 契約
    /// - 後: 取得していれば何も変えずに DIERR_ACQUIRED、他は据えて DI_OK @test(sake::guests dinput8::the_default_host_matches_windows) @kani(dinput_device_steps)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 回数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, Front, Layout) -> u32)]
    pub(crate) const fn set_format(&mut self, front: Front, layout: Layout) -> u32 {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 回数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, Front, Level) -> u32)]
    pub(crate) const fn set_level(&mut self, front: Front, level: Level) -> u32 {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 回数と数はどの値でも (比べて覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Front, u64) -> Acquired)]
    pub(crate) fn acquire(&mut self, front: Front, keys: u64) -> Acquired {
        if self.format.is_none() {
            return Acquired { result: DIERR_INVALIDPARAM, foreground: false };
        }
        if matches!(self.standing(front), Standing::Acquired { .. }) {
            return Acquired { result: S_FALSE, foreground: false };
        }
        let losses = match (self.level, front.losses) {
            (Level::Unset | Level::Background, _) => None,
            (Level::Foreground(hwnd), Some(losses)) if front.hwnd == Some(hwnd) => Some(losses),
            (Level::Foreground(_), _) => {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 回数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, Front) -> u32)]
    pub(crate) const fn unacquire(&mut self, front: Front) -> u32 {
        let held = matches!(self.standing(front), Standing::Acquired { .. });
        self.hold = Hold::Idle;
        if held { DI_OK } else { S_FALSE }
    }

    /// Poll の答え。キーボードとマウスは取得していれば読むものが無い (DirectInput 8 は S_FALSE の DI_NOEFFECT、dinput.dll は DI_OK)。
    ///
    /// # 契約
    /// - 後: 取得していなければ DIERR_NOTACQUIRED、失っていれば DIERR_INPUTLOST、取得していれば世代の値。形式を据えたかは見ない @test(sake::guests dinputcaps::the_default_host_matches_windows) @kani(dinput_device_steps)
    ///
    /// 篩型で絞らない: 回数はどの値でも (比べるだけ)
    pub(crate) const fn poll(&self, front: Front, edition: Edition) -> u32 {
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
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    pub(crate) const fn readable(&self, front: Front, size: u32) -> Result<(Layout, u64), u32> {
        match (self.standing(front), self.format) {
            (Standing::Idle, _) => Err(DIERR_NOTACQUIRED),
            (Standing::Lost, _) => Err(DIERR_INPUTLOST),
            (Standing::Acquired { since }, Some(layout)) if size == layout.size() => Ok((layout, since)),
            (Standing::Acquired { .. }, Some(_) | None) => Err(DIERR_INVALIDPARAM),
        }
    }
}
