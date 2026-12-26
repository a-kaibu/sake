//! 装置の緩衝読み取り (IDirectInputDevice8::GetDeviceData) の計算。
//!
//! 取得している装置は、入力が届いたときに [`Feed`] で出来事を受ける。Windows 実機の値は guest/dinputdata.golden。

use sake_num::host_len;
use sake_save::Save;
use super::custom::Custom;
use super::layout::{Axis, Layout, Place};

/// 読み切れなかった出来事を捨てたときの GetDeviceData の戻り値 (DI_BUFFEROVERFLOW)。
pub const DI_BUFFEROVERFLOW: u32 = 1;
/// MOUSEINPUT の三つの軸と、左・右・中のボタンの、マウスのオブジェクトの番号の始め。
const FIRST_BUTTON: usize = 3;
/// 軸を置く形式の中の、ボタンの置き場の始め (`c_dfDIMouse`)。
const BUTTON_OFFSET: u32 = 12;

/// 装置のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// マウスの軸。
    Axis(Axis),
    /// マウスのボタン (0 は左、1 は右、2 は中)。
    Button(u8),
    /// キー (DIK_*)。
    Key(u8),
}

/// 装置に据えた形式。出来事の dwOfs はこの形式の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shape {
    #[save(1)]
    layout: Layout,
    #[save(2)]
    custom: Option<Custom>,
}

/// 軸の番号 (右・下・前の回転の順)。
const fn index(axis: Axis) -> usize {
    match axis {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Wheel => 2,
    }
}

impl Shape {
    /// 形 `layout` (自作なら `custom`) の形式。
    #[must_use]
    pub const fn new(layout: Layout, custom: Option<Custom>) -> Shape {
        Shape { layout, custom }
    }

    /// `source` の置き場。形式に無ければ `None` (その出来事はバッファに入らない)。
    ///
    /// # 契約
    /// - 後: `c_dfDIKeyboard` はキーの番号、`c_dfDIMouse` は軸が 0・4・8 でボタンが 12 から、軸が一つの形はその置き場、自作の形式は割り当てた置き場 @test(offsets_follow_the_format)
    ///
    /// 篩型で絞らない: どのオブジェクトでも (引くだけ)
    #[must_use]
    pub fn offset(&self, source: Source) -> Option<u32> {
        match self.layout {
            Layout::Keyboard => match source {
                Source::Key(key) => Some(u32::from(key)),
                Source::Axis(_) | Source::Button(_) => None,
            },
            Layout::Mouse => match source {
                Source::Axis(Axis::X) => Some(0),
                Source::Axis(Axis::Y) => Some(4),
                Source::Axis(Axis::Wheel) => Some(8),
                Source::Button(button) => (button < 4).then(|| BUTTON_OFFSET.saturating_add(u32::from(button))),
                Source::Key(_) => None,
            },
            Layout::Axis(chosen, place) => match source {
                Source::Axis(axis) => (chosen == axis).then_some(match place {
                    Place::Whole => 0,
                    Place::Late => 4,
                }),
                Source::Button(_) | Source::Key(_) => None,
            },
            Layout::Custom { .. } => {
                let instance = match source {
                    Source::Axis(axis) => index(axis),
                    Source::Button(button) => FIRST_BUTTON.saturating_add(usize::from(button)),
                    Source::Key(key) => usize::from(key),
                };
                self.custom.and_then(|custom| custom.offset_of(instance))
            }
            Layout::Nothing => None,
        }
    }

    /// 自作の形式が絶対の軸を求めているか (決まった形式のマウスは相対)。
    #[must_use]
    pub const fn is_absolute(&self) -> bool {
        match self.custom {
            Some(custom) => custom.is_absolute(),
            None => false,
        }
    }
}

/// 出来事の通し番号と時刻。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Stamp {
    /// 装置の間で一意の通し番号 (dwSequence)。
    #[save(1)]
    pub sequence: u32,
    /// 時刻 (GetTickCount の値)。
    #[save(2)]
    pub time: u32,
}

/// DIDEVICEOBJECTDATA の中身 (uAppData は常に -1)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Item {
    /// dwOfs。
    #[save(1)]
    pub offset: u32,
    /// dwData。
    #[save(2)]
    pub data: u32,
    /// dwTimeStamp と dwSequence。
    #[save(3)]
    pub stamp: Stamp,
}

/// 読み取りの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    /// 前の読み取りの後で出来事を捨てたか。
    pub overflowed: bool,
    /// 読んだ出来事 (古い順)。
    pub items: Vec<Item>,
}

/// 大きさ (DIPROP_BUFFERSIZE) が決まったバッファ。持てる出来事は大きさより一つ少なく、古いものから捨てる。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Buffer {
    #[save(1)]
    size: u32,
    #[save(2)]
    items: Vec<Item>,
    #[save(3)]
    overflow: bool,
}

impl Buffer {
    /// 大きさ `size` の空のバッファ。
    #[must_use]
    pub const fn new(size: u32) -> Buffer {
        Buffer { size, items: Vec::new(), overflow: false }
    }

    /// 大きさ (0 は緩衝しない)。
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// 出来事を一つ入れる。
    ///
    /// # 契約
    /// - 後: 緩衝しなければ何もしない。他は新しい方から `size - 1` 個を持ち、捨てたら次の読み取りで知らせる @test(the_buffer_keeps_the_newest) @test(sake::guests dinputdata::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 出来事はどれでも (入れるだけ)
    pub fn push(&mut self, item: Item) {
        let Some(room) = self.size.checked_sub(1) else { return };
        self.items.push(item);
        let over = self.items.len().saturating_sub(host_len(room));
        if over > 0 {
            self.items.drain(..over);
            self.overflow = true;
        }
    }

    /// 多くて `want` 個を読む。`peek` なら残す。
    ///
    /// # 契約
    /// - 後: 古い順に多くて `want` 個。捨てた知らせは、何個読んでも、残しても、一度だけ @test(reading_clears_the_overflow_once) @test(sake::guests dinputdata::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (短い方で止める)
    pub fn read(&mut self, want: u32, peek: bool) -> Read {
        let count = self.items.len().min(host_len(want));
        let overflowed = self.overflow;
        self.overflow = false;
        let items = if peek { self.items.iter().take(count).copied().collect() } else { self.items.drain(..count).collect() };
        Read { overflowed, items }
    }
}

/// 装置に届いた出来事の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// 通し番号も使わず、知らせもしない。
    Ignored,
    /// 装置の状態を変えない (通し番号は使う)。
    Unchanged,
    /// 装置の状態を変える (SetEventNotification のイベントを立てる)。
    Changed,
}

/// 取得している装置が受ける出来事の行き先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Feed {
    #[save(1)]
    shape: Shape,
    #[save(2)]
    buffer: Buffer,
    /// 取得してから押したと知らせたキー (番号のビット)。
    #[save(3)]
    held: [u64; 4],
    /// 軸の量が取得の間の合計か (DIPROPAXISMODE_ABS)。
    #[save(4)]
    absolute: bool,
    /// 軸ごとの取得の間の動きの合計。
    #[save(5)]
    total: [i32; 3],
    /// 取得してから最後に届いた、SendInput の絶対の位置 (0 から 65535)。
    #[save(6)]
    last: Option<[i32; 2]>,
    /// 絶対の位置の間の動きの合計 (DirectInput 8 の状態に足す)。
    #[save(7)]
    placed: [i32; 2],
}

impl Feed {
    /// 取得したばかりの装置の行き先。`total` は前に取得していた間の動き、`buffer` は前からのバッファ。
    #[must_use]
    pub const fn new(shape: Shape, buffer: Buffer, absolute: bool, total: [i32; 3]) -> Feed {
        Feed { shape, buffer, held: [0; 4], absolute, total, last: None, placed: [0; 2] }
    }

    /// バッファ。
    #[must_use]
    pub const fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// バッファ (読み取り)。
    pub const fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffer
    }

    /// SendInput の絶対の位置の移動で DirectInput 8 の装置が数えた動き。
    #[must_use]
    pub const fn placed(&self) -> [i32; 2] {
        self.placed
    }

    fn push(&mut self, source: Source, data: u32, stamp: Stamp) {
        if let Some(offset) = self.shape.offset(source) {
            self.buffer.push(Item { offset, data, stamp });
        }
    }

    /// キーを押したか離した。
    ///
    /// # 契約
    /// - 後: 押したと知らせていないキーを押すか、知らせたキーを離したときだけ出来事を入れて [`Arrival::Changed`]、他は [`Arrival::Unchanged`] @test(keys_report_only_changes) @test(sake::guests dinputdata::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: キーはどの値でも (ビットを引くだけ)
    pub fn key(&mut self, key: u8, down: bool, stamp: Stamp) -> Arrival {
        let Some(word) = self.held.get_mut(usize::from(key / 64)) else { return Arrival::Ignored };
        let bit = 1_u64 << (key % 64);
        if (*word & bit != 0) == down {
            return Arrival::Unchanged;
        }
        *word ^= bit;
        self.push(Source::Key(key), pressed(down), stamp);
        Arrival::Changed
    }

    /// ボタンが変わった。
    pub fn button(&mut self, button: u8, down: bool, stamp: Stamp) -> Arrival {
        self.push(Source::Button(button), pressed(down), stamp);
        Arrival::Changed
    }

    /// 軸が動いた (0 の軸は出来事を入れない)。
    ///
    /// # 契約
    /// - 後: 合計に足し、0 でない軸ごとに、相対なら動き、絶対なら合計を入れる。同じ通し番号。0 でない軸があれば [`Arrival::Changed`] @test(a_move_shares_one_stamp) @test(sake::guests dinputdata::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 動きはどの値でも (32 ビットで回る)
    pub fn moved(&mut self, by: [i32; 3], stamp: Stamp) -> Arrival {
        let [x, y, wheel] = by;
        let [total_x, total_y, total_wheel] = self.total;
        self.total = [total_x.wrapping_add(x), total_y.wrapping_add(y), total_wheel.wrapping_add(wheel)];
        let [total_x, total_y, total_wheel] = self.total;
        self.axis(Axis::X, x, total_x, stamp);
        self.axis(Axis::Y, y, total_y, stamp);
        self.axis(Axis::Wheel, wheel, total_wheel, stamp);
        if x == 0 && y == 0 && wheel == 0 { Arrival::Unchanged } else { Arrival::Changed }
    }

    /// 軸 `axis` が `delta` 動いて合計が `total` になった (0 の動きは出来事を入れない)。
    fn axis(&mut self, axis: Axis, delta: i32, total: i32, stamp: Stamp) {
        if delta != 0 {
            let value = if self.absolute { total } else { delta };
            self.push(Source::Axis(axis), value.cast_unsigned(), stamp);
        }
    }

    /// SendInput の絶対の位置 `at` (0 から 65535) が届いた (DirectInput 8 の装置)。取得してから初めての位置は動きにしない。
    ///
    /// # 契約
    /// - 後: 前の位置からの差を [`Feed::moved`] と同じに入れ、[`Feed::placed`] に足す。初めての位置は [`Arrival::Ignored`] @test(absolute_positions_give_differences) @test(sake::guests dinputdata::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    pub fn place(&mut self, at: [i32; 2], stamp: Stamp) -> Arrival {
        let Some(last) = self.last.replace(at) else { return Arrival::Ignored };
        let ([at_x, at_y], [last_x, last_y], [placed_x, placed_y]) = (at, last, self.placed);
        let [x, y] = [at_x.wrapping_sub(last_x), at_y.wrapping_sub(last_y)];
        self.placed = [placed_x.wrapping_add(x), placed_y.wrapping_add(y)];
        self.moved([x, y, 0], stamp)
    }
}

/// ボタンとキーの dwData。
const fn pressed(down: bool) -> u32 {
    if down { 0x80 } else { 0 }
}

#[cfg(test)]
mod tests;
