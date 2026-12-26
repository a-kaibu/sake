//! ホットキーの登録と、押したキーとの照合 (RegisterHotKey・UnregisterHotKey)。
//!
//! 全て Windows 実機 (guest/smallwin.golden) で測った。
//! - 同じ送り先と番号の登録は重ねて持ち、前の組も効く。取り消しは、その送り先と番号の登録をまとめて消す。
//! - 修飾と仮想キーの組が同じ登録は、誰のものでも二つは持てない。
//! - 修飾がちょうど一致するときだけ届く。WM_HOTKEY の lParam は下の語が修飾 (MOD_NOREPEAT を除く)、上の語が仮想キー。
//! - 届けたキーの押下はウィンドウへ行かない。離しは行くが、lParam の「前は押していた」の印が無い。

#[cfg(test)]
mod tests;

use sake_save::Save;

/// MOD_ALT。
pub const MOD_ALT: u32 = 0x0001;
/// MOD_CONTROL。
pub const MOD_CONTROL: u32 = 0x0002;
/// MOD_SHIFT。
pub const MOD_SHIFT: u32 = 0x0004;
/// MOD_WIN。
pub const MOD_WIN: u32 = 0x0008;
/// MOD_NOREPEAT。
pub const MOD_NOREPEAT: u32 = 0x4000;
/// 修飾キーの印の全て。
const KEYS: u32 = MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN;

/// キーのメッセージの lParam の「前は押していた」の印。
const PREVIOUSLY_DOWN: u32 = 1 << 30;

/// 修飾と仮想キーの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Chord {
    /// MOD_* の印。
    #[save(1)]
    pub modifiers: u32,
    /// 仮想キー。
    #[save(2)]
    pub vk: u32,
}

impl Chord {
    /// 同じキーの組か (MOD_NOREPEAT は組に含めない)。
    const fn same(self, other: Self) -> bool {
        self.modifiers & KEYS == other.modifiers & KEYS && self.vk == other.vk
    }
}

/// 一つの登録。`T` は送り先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Entry<T> {
    #[save(1)]
    target: T,
    #[save(2)]
    id: u32,
    #[save(3)]
    chord: Chord,
}

/// 届けるホットキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strike<T> {
    /// 送り先。
    pub target: T,
    /// WM_HOTKEY の wParam。
    pub id: u32,
    /// WM_HOTKEY の lParam。
    pub lparam: u32,
}

/// 押下の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed<T> {
    /// ホットキーでない。
    Passed,
    /// ホットキーの押下で、届ける。
    Struck(Strike<T>),
    /// ホットキーの押し続けで、MOD_NOREPEAT なので何も届けない。
    Held,
}

/// 組がもう登録されている (ERROR_HOTKEY_ALREADY_REGISTERED)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken;

/// 消す登録が無い (ERROR_HOTKEY_NOT_REGISTERED)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unregistered;

/// 登録と、押下を届けたまま離していないキー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct HotKeys<T> {
    #[save(1)]
    entries: Vec<Entry<T>>,
    #[save(2)]
    swallowed: Vec<u32>,
}

/// 押している修飾キー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modifying {
    /// Shift。
    pub shift: bool,
    /// Ctrl。
    pub control: bool,
    /// Alt。
    pub alt: bool,
    /// 左右どちらかの Windows キー。
    pub win: bool,
}

impl Modifying {
    /// 押している修飾キーの MOD_* の印の組。
    #[must_use]
    pub fn flags(self) -> u32 {
        let mut flags = 0;
        for (down, flag) in [(self.shift, MOD_SHIFT), (self.control, MOD_CONTROL), (self.alt, MOD_ALT), (self.win, MOD_WIN)] {
            if down {
                flags |= flag;
            }
        }
        flags
    }
}

/// RegisterHotKey の受ける MOD_* の印だけか。
#[must_use]
pub const fn known_modifiers(modifiers: u32) -> bool {
    modifiers & !(KEYS | MOD_NOREPEAT) == 0
}

/// キーの離しのメッセージの lParam。`swallowed` は押下をホットキーが取ったキーで、「前は押していた」の印を付けない。
#[must_use]
pub const fn release_lparam(lparam: u32, swallowed: bool) -> u32 {
    if swallowed { lparam & !PREVIOUSLY_DOWN } else { lparam }
}

impl<T> Default for HotKeys<T> {
    fn default() -> Self {
        Self { entries: Vec::new(), swallowed: Vec::new() }
    }
}

impl<T: Copy + PartialEq> HotKeys<T> {
    /// `target` の番号 `id` に `chord` を登録する。
    ///
    /// # Errors
    /// 同じキーの組の登録があれば [`Taken`] で、何も変えない。
    pub fn register(&mut self, target: T, id: u32, chord: Chord) -> Result<(), Taken> {
        for entry in &self.entries {
            if entry.chord.same(chord) {
                return Err(Taken);
            }
        }
        self.entries.push(Entry { target, id, chord });
        Ok(())
    }

    /// `target` の番号 `id` の登録を全て消す。
    ///
    /// # Errors
    /// 一つも無ければ [`Unregistered`]。
    pub fn unregister(&mut self, target: T, id: u32) -> Result<(), Unregistered> {
        let mut kept = Vec::new();
        for entry in &self.entries {
            if entry.target != target || entry.id != id {
                kept.push(*entry);
            }
        }
        if kept.len() == self.entries.len() {
            return Err(Unregistered);
        }
        self.entries = kept;
        Ok(())
    }

    /// `gone` が真の送り先の登録を全て消す (ウィンドウを壊した)。
    pub fn forget(&mut self, gone: impl Fn(T) -> bool) {
        let mut kept = Vec::new();
        for entry in &self.entries {
            if !gone(entry.target) {
                kept.push(*entry);
            }
        }
        self.entries = kept;
    }

    /// 修飾 `modifiers` を押して仮想キー `vk` を押した。`repeated` は、押したままの繰り返し。
    pub fn press(&mut self, chord: Chord, repeated: bool) -> Pressed<T> {
        let vk = chord.vk;
        let mut found = None;
        for entry in &self.entries {
            if entry.chord.same(chord) {
                found = Some(*entry);
            }
        }
        let Some(entry) = found else { return Pressed::Passed };
        if !self.swallowed.contains(&vk) {
            self.swallowed.push(vk);
        }
        if repeated && entry.chord.modifiers & MOD_NOREPEAT != 0 {
            return Pressed::Held;
        }
        Pressed::Struck(Strike { target: entry.target, id: entry.id, lparam: (entry.chord.modifiers & KEYS) | (vk & 0xFFFF) << 16 })
    }

    /// 仮想キー `vk` を離した。押下を届けたキーなら真 (離しのメッセージに「前は押していた」の印を付けない)。
    pub fn release(&mut self, vk: u32) -> bool {
        let mut kept = Vec::new();
        for held in &self.swallowed {
            if *held != vk {
                kept.push(*held);
            }
        }
        let was = kept.len() != self.swallowed.len();
        self.swallowed = kept;
        was
    }
}
