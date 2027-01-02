//! `XISelectEvents`。ウィンドウごと・接続ごと・装置ごとの、選んだ出来事。

use std::collections::BTreeMap as Map;

use sake_num::{Absent, OrAbsent as _};

use crate::server::{Client, Code, Fail, Server, WindowId};
use crate::wire::Fields;

/// 全ての装置。
pub(super) const ALL: u16 = 0;
/// 全ての中核の装置。
pub(super) const ALL_MASTERS: u16 = 1;

/// 選んだ出来事の旗。番号 `n` の出来事はビット `n`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::server) struct Mask(u64);

impl Mask {
    /// `events` の番号の出来事。
    const fn of(events: &[u32]) -> Mask {
        let mut bits = 0_u64;
        let mut rest = events;
        while let Some((first, after)) = rest.split_first() {
            bits |= 1_u64.wrapping_shl(*first);
            rest = after;
        }
        Mask(bits)
    }

    /// 番号 `kind` の出来事を選んでいるか。
    pub(in crate::server) fn has(self, kind: u16) -> bool {
        self.any_of(Mask(1_u64.wrapping_shl(u32::from(kind))))
    }

    const fn any_of(self, other: Mask) -> bool {
        self.0 & other.0 != 0
    }

    const fn all_of(self, other: Mask) -> bool {
        self.0 & other.0 == other.0
    }
}

/// `HierarchyChanged` は全ての装置でだけ選べる。
const HIERARCHY: Mask = Mask::of(&[11]);
/// 生の入力の出来事は根でだけ選べる。
const RAW: Mask = Mask::of(&[13, 14, 15, 16, 17, 22, 23, 24]);
/// 触れる出来事。始め・動き・持ち主・終わりのどれかを選ぶなら、持ち主の他は揃える。
const TOUCH: Mask = Mask::of(&[18, 19, 20, 21]);
const TOUCH_NEEDED: Mask = Mask::of(&[18, 19, 20]);
const PINCH: Mask = Mask::of(&[27, 28, 29]);
const SWIPE: Mask = Mask::of(&[30, 31, 32]);
/// 一つのウィンドウで一つの接続だけが選べる出来事 (始めの番号)。
const EXCLUSIVE: [Mask; 3] = [Mask::of(&[18]), Mask::of(&[27]), Mask::of(&[30])];
/// 知っている出来事の一番大きい番号 (`GestureSwipeEnd`)。
const LAST: u32 = 32;

/// ウィンドウの、接続と装置ごとの選び。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::server) struct Selections(Map<(Client, u16), Mask>);

impl Selections {
    /// 装置 `device` の出来事 `event` を選んだ接続。中核の装置は、全ての中核の装置への選びも受ける。
    pub(super) fn listeners(&self, device: u16, master: bool, event: u32) -> Vec<Client> {
        let wanted = Mask::of(&[event]);
        let mut found = Vec::new();
        for (&(client, chosen), mask) in &self.0 {
            let covers = chosen == device || chosen == ALL || (master && chosen == ALL_MASTERS);
            if covers && mask.any_of(wanted) && found.last() != Some(&client) {
                found.push(client);
            }
        }
        found
    }

    /// `client` の選びを全て捨てる。
    pub(in crate::server) fn forget(&mut self, client: Client) {
        self.0.retain(|&(owner, _), _| owner != client);
    }

    /// 他の接続が、同じ装置で一つしか選べない出来事を選んでいるか。
    fn conflicts(&self, client: Client, device: u16, mask: Mask) -> bool {
        let taken = |wanted: Mask| mask.any_of(wanted) && self.0.iter().any(|(&(owner, chosen), other)| owner != client && chosen == device && other.any_of(wanted));
        EXCLUSIVE.into_iter().any(taken)
    }
}

/// 一つの装置への選び。
struct Chosen {
    device: u16,
    /// 旗の欄が無ければ、選びを捨てる。
    mask: Mask,
}

impl Server {
    pub(super) fn xi_select_events(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let count = fields.u16()?;
        fields.skip(2)?;
        if count == 0 {
            return Err(Fail::Error(Code::Value, 0));
        }
        self.window(window)?;
        let root = window == crate::server::ROOT;
        let mut chosen = Vec::new();
        for _ in 0..count {
            chosen.push(self.chosen(client, window, root, fields)?);
        }
        fields.done()?;
        let Some(found) = self.windows.get_mut(window) else { return Err(Fail::Error(Code::Window, window.0)) };
        for Chosen { device, mask } in chosen {
            if mask == Mask::default() {
                found.xinput.0.remove(&(client, device));
            } else {
                found.xinput.0.insert((client, device), mask);
            }
        }
        Ok(())
    }

    /// 一つの選びを読んで確かめる。
    fn chosen(&self, client: Client, window: WindowId, root: bool, fields: &mut Fields<'_>) -> Result<Chosen, Fail> {
        let device = fields.u16()?;
        let length = usize::from(fields.u16()?).saturating_mul(4);
        let bytes = fields.bytes(length)?.to_vec();
        if device > ALL_MASTERS && !super::devices::exists(device) {
            return Err(Fail::Error(Code::Device, u32::from(device)));
        }
        let (mask, unknown) = read_mask(&bytes);
        // 知らない旗は、他の誤りより後に調べる。
        checked(device, root, length, mask)?;
        let Some(found) = self.windows.get(window) else { return Err(Fail::Error(Code::Window, window.0)) };
        if found.xinput.conflicts(client, device, mask) {
            return Err(Fail::Error(Code::Access, 0));
        }
        if let Some(event) = unknown {
            return Err(Fail::Error(Code::Value, event));
        }
        Ok(Chosen { device, mask })
    }
}

/// 旗の欄を読む。知らない旗があれば、その一番小さい番号も返す。
pub(super) fn read_mask(bytes: &[u8]) -> (Mask, Option<u32>) {
    let mut mask = 0_u64;
    let mut unknown = None;
    for (at, &byte) in bytes.iter().enumerate() {
        for bit in 0..8_u32 {
            if byte & 1_u8.wrapping_shl(bit) == 0 {
                continue;
            }
            let event = sake_num::len32(at).absent(Absent::PastEnd, u32::MAX).saturating_mul(8).saturating_add(bit);
            if event > LAST {
                unknown = unknown.or(Some(event));
            } else {
                mask |= 1_u64.wrapping_shl(event);
            }
        }
    }
    (Mask(mask), unknown)
}

/// 旗の組み合わせの決まり。誤りの値は、問題の出来事の番号。
fn checked(device: u16, root: bool, length: usize, mask: Mask) -> Result<(), Fail> {
    let value = |number: u32| Err(Fail::Error(Code::Value, number));
    if device != ALL && mask.any_of(HIERARCHY) {
        return value(11);
    }
    if !root && mask.any_of(RAW) {
        return value(13);
    }
    if mask.any_of(TOUCH) && !mask.all_of(TOUCH_NEEDED) {
        return value(18);
    }
    if mask.any_of(PINCH) && !mask.all_of(PINCH) {
        return value(27);
    }
    // スワイプの終わりは 2 語目にある。
    let short = length == 4 && mask.any_of(SWIPE);
    if short || (length >= 8 && mask.any_of(SWIPE) && !mask.all_of(SWIPE)) {
        return value(30);
    }
    Ok(())
}
