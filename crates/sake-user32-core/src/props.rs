//! ウィンドウごとのプロパティ (`SetProp`) の表。
//!
//! Windows 実機 (guest/atoms.golden・propwide.golden) で測った並びの規則: 同じアトムは一つで、外した所には並びの最後のプロパティが入る
//! (列挙の順に現れる)。多くのウィンドウはプロパティを持たないので、持つウィンドウだけをキーにした表に覚える。

pub mod calls;
pub mod walk;
#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

/// ウィンドウの一つのプロパティ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Prop {
    /// 区別するアトム。
    pub atom: u16,
    /// データ。
    pub data: u32,
    /// 名前で付けたことがある (壊すときにグローバルのアトムの参照の数を一つ減らす)。
    pub named: bool,
}

/// プロパティを持つウィンドウと、その並び (空の並びは置かない)。
#[derive(Debug, Default, Save)]
pub struct WindowProps(BTreeMap<Hwnd, Vec<Prop>>);

impl WindowProps {
    /// `hwnd` のプロパティの並び。
    ///
    /// # 契約
    /// - 後: 付けた順 (外した所には最後のものが入る)。付けていないウィンドウは空 @test(the_props_follow_the_window_lists)
    #[must_use]
    pub fn of(&self, hwnd: Hwnd) -> &[Prop] {
        self.0.get(&hwnd).map(Vec::as_slice).absent(Absent::NotFound, &[])
    }

    /// `hwnd` の、アトム `atom` のプロパティ。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: そのプロパティ @test(the_props_follow_the_window_lists)
    #[must_use]
    pub fn find(&self, hwnd: Hwnd, atom: u16) -> Option<Prop> {
        self.of(hwnd).iter().find(|prop| prop.atom == atom).copied()
    }

    /// `hwnd` に `prop` を付ける。
    ///
    /// # 契約
    /// - 後: 同じアトムがあればデータを置き換え、名前で付けた印はどちらかにあれば残る。無ければ並びの最後に足す @test(the_props_follow_the_window_lists)
    pub fn set(&mut self, hwnd: Hwnd, prop: Prop) {
        let list = self.0.entry(hwnd).or_default();
        match list.iter_mut().find(|held| held.atom == prop.atom) {
            Some(held) => *held = Prop { named: held.named || prop.named, ..prop },
            None => list.push(prop),
        }
    }

    /// `hwnd` のアトム `atom` のプロパティを外す。空いた所には最後のプロパティが入る。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None` で何も変えない
    /// - 後: 外したプロパティ @test(the_props_follow_the_window_lists)
    pub fn remove(&mut self, hwnd: Hwnd, atom: u16) -> Option<Prop> {
        let list = self.0.get_mut(&hwnd)?;
        let removed = taken(list, atom)?;
        if list.is_empty() {
            self.0.remove(&hwnd);
        }
        Some(removed)
    }

    /// システムが名前を使わずに置く印 `atom` を、`data` があれば置き直し、無ければ外す。ゲストが名前で付けた同じアトムのプロパティは残る。
    ///
    /// # 契約
    /// - 後: 名前で付けていない `atom` のプロパティは、`data` があればその一つだけ (並びの最後)、無ければ無い @test(the_props_follow_the_window_lists)
    pub fn mark(&mut self, hwnd: Hwnd, atom: u16, data: Option<u32>) {
        let list = self.0.entry(hwnd).or_default();
        list.retain(|prop| prop.atom != atom || prop.named);
        if let Some(data) = data {
            list.push(Prop { atom, data, named: false });
        }
        if list.is_empty() {
            self.0.remove(&hwnd);
        }
    }

    /// 壊したウィンドウ `hwnd` のプロパティを表から外して渡す。名前で付けたものは、呼び出し側がアトムの参照を手放す。
    ///
    /// # 契約
    /// - 後: `hwnd` の並び (無ければ空) を返し、表から外す @test(the_props_follow_the_window_lists)
    #[must_use]
    pub fn forget(&mut self, hwnd: Hwnd) -> Vec<Prop> {
        self.0.remove(&hwnd).absent_default(Absent::NotFound)
    }
}

/// `props` のアトム `atom` のプロパティを外す。空いた所には最後のプロパティが入る。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 外したプロパティ。残りは、外した所に最後のものが入り、他は動かない @kani(user_prop_taken) @test(the_props_follow_the_window_lists)
#[flux_rs::spec(fn(&mut Vec<Prop>, u16) -> Option<Prop>)]
fn taken(props: &mut Vec<Prop>, atom: u16) -> Option<Prop> {
    let index = props.iter().position(|prop| prop.atom == atom)?;
    Some(props.swap_remove(index))
}
