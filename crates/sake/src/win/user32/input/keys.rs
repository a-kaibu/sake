//! キーの規則: 仮想キーの左右の区別、キーの状態 (押しているか・切り替え)、キーのメッセージの
//! lParam、米国の配列 (kbdus) で仮想キーと修飾から作る文字。
//!
//! キーの状態は二つある。非同期の状態 (GetAsyncKeyState) は入力が届いた時点の機器の状態で、
//! 同期の状態 (GetKeyState) はスレッドが取り出したキーとボタンのメッセージまでの状態である
//! (Windows 実機: 取り出した WM_KEYDOWN の中で GetKeyState は押した状態を返す)。

use crate::host::{Scan, Vk};

/// 押している。
const DOWN: u8 = 0x80;
/// 切り替え (同期の状態) か、前の問い合わせから押された (非同期の状態)。
const LOW: u8 = 0x01;

/// VK_LBUTTON。
pub const VK_LBUTTON: Vk = Vk(0x01);
/// VK_RBUTTON。
pub const VK_RBUTTON: Vk = Vk(0x02);
/// VK_MBUTTON。
pub const VK_MBUTTON: Vk = Vk(0x04);
/// VK_SHIFT。
pub const VK_SHIFT: Vk = Vk(0x10);
/// VK_CONTROL。
pub const VK_CONTROL: Vk = Vk(0x11);
/// VK_MENU。
pub const VK_MENU: Vk = Vk(0x12);
/// VK_CAPITAL。
const VK_CAPITAL: Vk = Vk(0x14);
/// VK_F10。
pub const VK_F10: Vk = Vk(0x79);
/// VK_PACKET。
pub const VK_PACKET: Vk = Vk(0xE7);
/// 左右の Shift・Ctrl・Alt (VK_LSHIFT から VK_RMENU)。
const SIDES: [(Vk, Vk); 3] = [(Vk(0xA0), Vk(0xA1)), (Vk(0xA2), Vk(0xA3)), (Vk(0xA4), Vk(0xA5))];

/// 右の Shift の走査コード。
const RIGHT_SHIFT_SCAN: u8 = 0x36;

/// 修飾キーの左右。メッセージの wParam は左右を区別しない仮想キーで、状態は両方を持つ。
///
/// # 契約
/// - 後: 修飾キーなら左右を区別しない仮想キーと、左右の片方 (区別しない仮想キーなら走査コードか拡張キーで決める)。他のキーはそのままで `None` @test(synchronous_key_state_follows_the_presses)
#[must_use]
pub fn sides(vk: Vk, scan: Scan) -> (Vk, Option<Vk>) {
    let generic = [VK_SHIFT, VK_CONTROL, VK_MENU];
    for (generic, (left, right)) in generic.into_iter().zip(SIDES) {
        if vk == left || vk == right {
            return (generic, Some(vk));
        }
        if vk == generic {
            let right_side = if generic == VK_SHIFT { scan.code == RIGHT_SHIFT_SCAN } else { scan.extended };
            return (generic, Some(if right_side { right } else { left }));
        }
    }
    (vk, None)
}

/// 左右の仮想キーの組。左右の無い仮想キーなら `None`。
///
/// # 契約
/// - 拒む: 左右の無い仮想キーなら `None`
/// - 後: 左右の仮想キーの組
fn pair(generic: Vk) -> Option<(Vk, Vk)> {
    [VK_SHIFT, VK_CONTROL, VK_MENU].into_iter().zip(SIDES).find(|(candidate, _)| *candidate == generic).map(|(_, pair)| pair)
}

/// SetKeyboardState に渡した 1 つのキーのバイトのうち、状態に残るもの。
///
/// # 契約
/// - 後: 押した印 (0x80) と切り替えの印 (0x01) だけを残した値 @kani(user_set_keyboard_state_bits)
///
/// 篩型で絞らない: 語はどの値でも (ビットを落とすだけ)
#[must_use]
#[flux_rs::spec(fn(u8) -> u8)]
pub(in crate::win::user32) const fn set_byte(byte: u8) -> u8 {
    byte & (DOWN | LOW)
}

/// 256 個のキーの状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys([u8; 256]);

impl Default for Keys {
    fn default() -> Keys {
        Keys([0; 256])
    }
}

impl Keys {
    /// 256 バイトの状態 (GetKeyboardState・ToAsciiEx の形) からの状態。
    ///
    /// # 契約
    /// - 後: 仮想キーごとのバイトが `bytes` の状態 @test(sake::guests keyboard::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn([u8; 256]) -> Keys)]
    pub const fn from_bytes(bytes: [u8; 256]) -> Self {
        Keys(bytes)
    }

    /// SetKeyboardState に渡した 256 バイトの状態。押した印と切り替えの印だけを残す (Windows 実機 guest/kbstate.golden)。
    ///
    /// # 契約
    /// - 後: 仮想キーごとのバイトが `bytes` の 0x80 と 0x01 のビットだけの状態 @kani(user_set_keyboard_state_bits) @test(sake::guests kbstate::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn([u8; 256]) -> Keys)]
    pub fn set_from(bytes: [u8; 256]) -> Self {
        Keys(bytes.map(set_byte))
    }

    /// 256 バイトの状態 (GetKeyboardState の形)。
    ///
    /// # 契約
    /// - 後: 仮想キーごとのバイト @test(sake::guests keyboard::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(&Self) -> [u8; 256])]
    pub const fn bytes(&self) -> [u8; 256] {
        self.0
    }

    /// # 契約
    /// - 後: 仮想キーの状態のバイト (範囲の外は 0)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, Vk) -> u8)]
    fn get(&self, vk: Vk) -> u8 {
        self.0.get(usize::from(vk.0)).copied().unwrap_or(0)
    }

    /// # 契約
    /// - 拒む: 範囲の外の仮想キーなら `None`
    /// - 後: 書き換えられる仮想キーの状態のバイトを貸す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Vk) -> Option<&mut u8>)]
    fn slot(&mut self, vk: Vk) -> Option<&mut u8> {
        self.0.get_mut(usize::from(vk.0))
    }

    /// 押しているか。
    ///
    /// # 契約
    /// - 後: 押しているか @test(synchronous_key_state_follows_the_presses)
    #[must_use]
    pub fn down(&self, vk: Vk) -> bool {
        self.get(vk) & DOWN != 0
    }

    /// 同期の状態を変える: 押したら切り替えを反転する (離していたときだけ)。左右のあるキーは、
    /// 左右の片方と、どちらかを押しているかの両方を変える。
    ///
    /// # 契約
    /// - 後: 同期の状態を変える。押したら (離していたときだけ) 切り替えを反転する。左右のあるキーは片方と、どちらかを押しているかの両方を変える @test(synchronous_key_state_follows_the_presses)
    /// - 変える: self
    pub fn press_sync(&mut self, generic: Vk, side: Option<Vk>, down: bool) {
        if let Some(side) = side {
            self.set_sync(side, down);
            let either = pair(generic).is_some_and(|(left, right)| self.down(left) || self.down(right));
            self.set_sync(generic, either);
        } else {
            self.set_sync(generic, down);
        }
    }

    /// # 契約
    /// - 後: 仮想キーの同期の状態を押したか離したかにし、離していたキーを押したら切り替えを反転する
    /// - 変える: self
    fn set_sync(&mut self, vk: Vk, down: bool) {
        if let Some(slot) = self.slot(vk) {
            if down && *slot & DOWN == 0 {
                *slot ^= LOW;
            }
            *slot = if down { *slot | DOWN } else { *slot & !DOWN };
        }
    }

    /// 非同期の状態を変える: 押したら「前の問い合わせから押された」を立てる。
    ///
    /// # 契約
    /// - 後: 非同期の状態を変える。押したら「前の問い合わせから押された」を立てる。左右のあるキーは片方と両方を変える @test(asynchronous_key_state_reports_presses_once)
    /// - 変える: self
    pub fn press_async(&mut self, generic: Vk, side: Option<Vk>, down: bool) {
        let set = |keys: &mut Keys, vk: Vk, down: bool| {
            if let Some(slot) = keys.slot(vk) {
                *slot = if down { *slot | DOWN | LOW } else { *slot & !DOWN };
            }
        };
        if let Some(side) = side {
            set(self, side, down);
            let either = pair(generic).is_some_and(|(left, right)| self.down(left) || self.down(right));
            set(self, generic, either);
        } else {
            set(self, generic, down);
        }
    }

    /// GetKeyState の値: 押していれば 0xFF80 (SHORT の負の値) に切り替えを足す。EAX は SHORT を
    /// 符号拡張した 32 ビット。
    ///
    /// # 契約
    /// - 後: GetKeyState の値 (押していれば 0xFFFFFF80 に切り替えを足す) @test(synchronous_key_state_follows_the_presses)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, Vk) -> u32)]
    pub fn key_state(&self, vk: Vk) -> u32 {
        let state = self.get(vk);
        let high = if state & DOWN != 0 { 0xFFFF_FF80 } else { 0 };
        high | u32::from(state & LOW)
    }

    /// GetAsyncKeyState の値: 押していれば 0x8000、前の問い合わせから押されたなら 1。問い合わせで
    /// 「押された」を消す。EAX は SHORT を符号拡張した 32 ビット。
    ///
    /// # 契約
    /// - 後: GetAsyncKeyState の値 (押していれば 0xFFFF8000、前の問い合わせから押されたなら 1 を足す)。「押された」を消す @test(asynchronous_key_state_reports_presses_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Vk) -> u32)]
    pub fn async_state(&mut self, vk: Vk) -> u32 {
        let state = self.get(vk);
        if let Some(slot) = self.slot(vk) {
            *slot &= !LOW;
        }
        let high = if state & DOWN != 0 { 0xFFFF_8000 } else { 0 };
        high | u32::from(state & LOW)
    }

    /// 切り替えが立っているか (Caps Lock)。
    ///
    /// # 契約
    /// - 後: 切り替えが立っているか
    fn toggled(&self, vk: Vk) -> bool {
        self.get(vk) & LOW != 0
    }
}

/// キーのメッセージの lParam: 繰り返し 1、走査コード、拡張キー、Alt (文脈)、前の状態、遷移。
///
/// # 契約
/// - 後: キーのメッセージの lParam (繰り返し 1、走査コード、拡張キー、Alt、前の状態、遷移) @test(key_lparam_has_the_windows_layout)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Scan, bool, bool, bool) -> u32)]
pub fn key_lparam(scan: Scan, alt: bool, was_down: bool, down: bool) -> u32 {
    let mut lparam = 1 | u32::from(scan.code) << 16;
    if scan.extended {
        lparam |= 1 << 24;
    }
    if alt {
        lparam |= 1 << 29;
    }
    if was_down || !down {
        lparam |= 1 << 30;
    }
    if !down {
        lparam |= 1 << 31;
    }
    lparam
}

/// lParam の繰り返しの数に一つ足す (列の最後の同じキーの WM_KEYDOWN へまとめる)。
///
/// # 契約
/// - 後: lParam の繰り返しの数に一つ足す (0xFFFF で止まり、他のビットは変えない) @test(key_lparam_has_the_windows_layout)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub fn repeat(lparam: u32) -> u32 {
    let count = (lparam & 0xFFFF).saturating_add(1).min(0xFFFF);
    (lparam & !0xFFFF) | count
}

/// 米国の配列の、Shift の無い文字と Shift の文字 (記号のキー)。
const SYMBOLS: [(u8, u8, u8); 12] = [
    (0xBA, b';', b':'),
    (0xBB, b'=', b'+'),
    (0xBC, b',', b'<'),
    (0xBD, b'-', b'_'),
    (0xBE, b'.', b'>'),
    (0xBF, b'/', b'?'),
    (0xC0, b'`', b'~'),
    (0xDB, b'[', b'{'),
    (0xDC, b'\\', b'|'),
    (0xDD, b']', b'}'),
    (0xDE, b'\'', b'"'),
    (0xE2, b'\\', b'|'),
];
/// 数字のキーの Shift の文字 ('0' から '9')。
const SHIFTED_DIGITS: [u8; 10] = *b")!@#$%^&*(";
/// テンキーの演算子 (VK_MULTIPLY・VK_ADD・VK_SUBTRACT・VK_DECIMAL・VK_DIVIDE)。
const NUMPAD_OPERATORS: [(u8, u8); 5] = [(0x6A, b'*'), (0x6B, b'+'), (0x6D, b'-'), (0x6E, b'.'), (0x6F, b'/')];

/// 米国の配列 (kbdus) で、仮想キーと同期のキーの状態から作る文字。文字にならなければ `None`。
/// Ctrl と Alt を同時に押していれば文字にしない (kbdus に AltGr の文字は無い)。Ctrl と Shift を同時に押して文字になるのは
/// 英字と 2・6・- だけ (guest/keynames.golden の chars.0003)。
///
/// # 契約
/// - 拒む: 文字にならない (Ctrl と Alt を同時に押す、文字の無いキーや組み合わせ) なら `None`
/// - 後: 米国の配列 (kbdus) で、仮想キーと同期のキーの状態から作る文字 @test(letters_follow_shift_caps_and_ctrl) @test(sake::guests keynames::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Vk, &Keys) -> Option<u8>)]
pub fn us_char(vk: Vk, keys: &Keys) -> Option<u8> {
    let shift = keys.down(VK_SHIFT);
    let ctrl = keys.down(VK_CONTROL);
    if ctrl && keys.down(VK_MENU) {
        return None;
    }
    let code = vk.0;
    match code {
        b'A'..=b'Z' => {
            if ctrl {
                return Some(code.wrapping_sub(b'A').wrapping_add(1));
            }
            let upper = shift != keys.toggled(VK_CAPITAL);
            Some(if upper { code } else { code.to_ascii_lowercase() })
        }
        b'0'..=b'9' => match (ctrl, shift) {
            (false, false) => Some(code),
            (false, true) => SHIFTED_DIGITS.get(usize::from(code.wrapping_sub(b'0'))).copied(),
            (true, true) if code == b'2' => Some(0x00),
            (true, true) if code == b'6' => Some(0x1E),
            (true, _) => None,
        },
        0x60..=0x69 => (!ctrl && !shift).then_some(code.wrapping_sub(0x60).wrapping_add(b'0')),
        0x03 | 0x08 | 0x0D | 0x1B | 0x20 if ctrl && shift => None,
        0x08 => Some(if ctrl { 0x7F } else { 0x08 }),
        0x09 => (!ctrl).then_some(b'\t'),
        0x0D => Some(if ctrl { b'\n' } else { b'\r' }),
        0x03 | 0x1B | 0x20 => Some(code),
        _ => {
            if let Some((_, operator)) = NUMPAD_OPERATORS.iter().find(|(key, _)| *key == code) {
                return (!ctrl).then_some(*operator);
            }
            let (_, plain, shifted) = SYMBOLS.iter().find(|(key, _, _)| *key == code)?;
            if ctrl {
                return match (code, shift) {
                    (0xDB, false) => Some(0x1B),
                    (0xDC | 0xE2, false) => Some(0x1C),
                    (0xDD, false) => Some(0x1D),
                    (0xBD, true) => Some(0x1F),
                    _ => None,
                };
            }
            Some(if shift { *shifted } else { *plain })
        }
    }
}
