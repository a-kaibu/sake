//! 自作のデータの形式 (DIDATAFORMAT): 形式のオブジェクトを装置のオブジェクトへ割り当て、状態を並べる
//! (guest/dinputformat.golden)。
//!
//! 装置のオブジェクトはインスタンスの番号で指す。マウスは 0 から 2 が X・Y・ホイールの相対の軸、3 から 7 がボタン。
//! キーボードは DIK の番号のボタン。形式のオブジェクトは並びの順に、まだ使っていない合うオブジェクトのうち番号の一番小さいものを
//! 取る。状態は番号の大きいオブジェクトから書くので、重なったバイトには番号の小さいオブジェクトの値が残る。

use sake_save::Save;

use super::guids::{AXES, BUTTON, KEY};

/// 装置のオブジェクトの番号の数。
const INSTANCES: usize = 256;
/// 置き場の無いオブジェクト。
const UNUSED: u32 = u32::MAX;
/// DIDFT_OPTIONAL。
const OPTIONAL: u32 = 0x8000_0000;
/// DIDFT_FFACTUATOR・DIDFT_FFEFFECTTRIGGER・DIDFT_VENDORDEFINED・DIDFT_ALIAS・DIDFT_OUTPUT。どれも装置に無い属性。
const ATTRIBUTES: u32 = 0x1F00_0000;
/// DIDFT_ANYINSTANCE の番号の部分。
const ANY_INSTANCE: u32 = 0xFFFF;
/// DIDFT_RELAXIS。
const RELATIVE_AXIS: u32 = 1;
/// DIDFT_PSHBUTTON。
const PUSH_BUTTON: u32 = 4;
/// DIDOI_ASPECTMASK と DIDOI_ASPECTPOSITION。軸は位置だけを持つ。
const ASPECT: u32 = 0x300;
const POSITION: u32 = 0x100;
/// DIDF_ABSAXIS と DIDF_RELAXIS。
const ABSOLUTE: u32 = 1;
const RELATIVE: u32 = 2;
/// キーボードにあるキーの DIK の番号の表 (ビット i が番号 i)。
const KEYS: [u32; 8] = [0xFFFF_FFFE, 0xFFFF_FFFF, 0x01CF_FFFF, 0x4008_0000, 0x3201_0000, 0x01A5_4017, 0xF80F_ABA0, 0x0000_3FE8];
/// マウスの軸の数と、ボタンまで含めたオブジェクトの数。
const MOUSE_AXES: usize = 3;
const MOUSE_OBJECTS: usize = 8;

/// 装置の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// システムのキーボード。
    Keyboard,
    /// システムのマウス。
    Mouse,
}

/// 装置のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Object {
    guid: [u8; 16],
    kind: u32,
}

impl Object {
    const fn is_axis(self) -> bool {
        self.kind == RELATIVE_AXIS
    }
}

/// `gear` の番号 `instance` のオブジェクト。
fn object(gear: Kind, instance: usize) -> Option<Object> {
    match gear {
        Kind::Keyboard => {
            let word = KEYS.get(instance / 32)?;
            let bit = u32::try_from(instance % 32).ok()?;
            (word.checked_shr(bit)? & 1 == 1).then_some(Object { guid: KEY, kind: PUSH_BUTTON })
        }
        Kind::Mouse if instance < MOUSE_AXES => AXES.get(instance).map(|&guid| Object { guid, kind: RELATIVE_AXIS }),
        Kind::Mouse => (instance < MOUSE_OBJECTS).then_some(Object { guid: BUTTON, kind: PUSH_BUTTON }),
    }
}

/// 形式の一つのオブジェクト (DIOBJECTDATAFORMAT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 種類の GUID (`None` は NULL)。
    pub guid: Option<[u8; 16]>,
    /// dwOfs。
    pub offset: u32,
    /// dwType。
    pub kind: u32,
    /// dwFlags。
    pub flags: u32,
}

impl Part {
    /// 番号 `instance` のオブジェクト `object` がこの指定に合うか。
    fn accepts(self, instance: usize, object: Object) -> bool {
        let number = (self.kind >> 8) & ANY_INSTANCE;
        self.guid.is_none_or(|guid| guid == object.guid)
            && self.kind & object.kind != 0
            && self.kind & ATTRIBUTES == 0
            && (number == ANY_INSTANCE || u32::try_from(instance).is_ok_and(|instance| instance == number))
            && (!object.is_axis() || self.flags & ASPECT == 0 || self.flags & ASPECT == POSITION)
    }
}

/// 装置のオブジェクトの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// 軸の量。
    Axis(i32),
    /// ボタンかキー (押していれば 0x80)。
    Button(u8),
}

/// 据えた形式: 状態の大きさと、装置のオブジェクトごとの置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Custom {
    #[save(1)]
    size: u32,
    #[save(2)]
    absolute: bool,
    #[save(3)]
    offsets: [u32; INSTANCES],
}

/// 形式を割り当てている途中。
#[derive(Clone, Copy, Debug)]
pub struct Assignment {
    gear: Kind,
    custom: Custom,
}

impl Assignment {
    /// 頭の dwFlags と dwDataSize。受けない値なら `None` (DIERR_INVALIDPARAM)。
    ///
    /// # 契約
    /// - 後: flags が 0・1・2 で大きさが 4 の倍数なら `Some`。2 の他は絶対の軸 @test(assigns_in_order)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[must_use]
    pub const fn new(gear: Kind, flags: u32, size: u32) -> Option<Self> {
        if (flags != 0 && flags != ABSOLUTE && flags != RELATIVE) || !size.is_multiple_of(4) {
            return None;
        }
        Some(Self { gear, custom: Custom { size, absolute: flags != RELATIVE, offsets: [UNUSED; INSTANCES] } })
    }

    /// 次のオブジェクト `part` を割り当てる。受けなければ `None` (DIERR_INVALIDPARAM)。
    ///
    /// # 契約
    /// - 後: 置き場がデータの外、合うオブジェクトが無い必須の指定、4 の倍数でないかはみ出す軸の置き場なら `None`。
    ///   合うオブジェクトが無ければ、無くてもよい指定は何も置かない @test(assigns_in_order)
    ///
    /// 篩型で絞らない: 指定はどの値でも (比べるだけ)
    #[must_use]
    pub fn take(mut self, part: Part) -> Option<Self> {
        if part.offset >= self.custom.size {
            return None;
        }
        let gear = self.gear;
        let found = self.custom.offsets.iter_mut().enumerate().find_map(|(instance, slot)| {
            let object = object(gear, instance)?;
            (*slot == UNUSED && part.accepts(instance, object)).then_some((object, slot))
        });
        match found {
            Some((object, slot)) => {
                let fits = part.offset.is_multiple_of(4) && part.offset.checked_add(4).is_some_and(|end| end <= self.custom.size);
                if object.is_axis() && !fits {
                    return None;
                }
                *slot = part.offset;
                Some(self)
            }
            None => (part.kind & OPTIONAL != 0).then_some(self),
        }
    }

    /// 割り当てた形式。
    #[must_use]
    pub const fn finish(self) -> Custom {
        self.custom
    }
}

impl Custom {
    /// 状態のバイト数 (dwDataSize)。
    #[must_use]
    pub const fn size(&self) -> u32 {
        self.size
    }

    /// 軸が絶対の量か。
    #[must_use]
    pub const fn is_absolute(&self) -> bool {
        self.absolute
    }

    /// 番号 `instance` のオブジェクトの置き場 (形式が置かないオブジェクトは `None`)。
    ///
    /// # 契約
    /// - 後: 割り当てた置き場 @test(sake::guests dinputdata::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn offset_of(&self, instance: usize) -> Option<u32> {
        self.offsets.get(instance).copied().filter(|&offset| offset != UNUSED)
    }

    /// 0 で埋めた状態 `state` (長さは [`Self::size`]) に、番号ごとの値 `value` を置く。
    ///
    /// # 契約
    /// - 後: 置き場のあるオブジェクトの値を番号の大きい順に書き、他のバイトは変えない @test(writes_stay_inside_the_state)
    /// - 変える: state
    ///
    /// 篩型で絞らない: 長さはどの値でも (はみ出す分は書かない)
    pub fn write(&self, state: &mut [u8], value: impl Fn(usize) -> Value) {
        for (instance, &offset) in self.offsets.iter().enumerate().rev() {
            if offset == UNUSED {
                continue;
            }
            let Some(start) = usize::try_from(offset).ok() else { continue };
            let Some(rest) = state.get_mut(start..) else { continue };
            match value(instance) {
                Value::Axis(amount) => {
                    if let Some(place) = rest.first_chunk_mut::<4>() {
                        *place = amount.to_le_bytes();
                    }
                }
                Value::Button(byte) => {
                    if let Some(place) = rest.first_mut() {
                        *place = byte;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
