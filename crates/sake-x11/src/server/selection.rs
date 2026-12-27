//! 選択 (クリップボードなど) の持ち主。名前ごとに一つのウィンドウが持つ。

use sake_ordered::BTreeMap as Map;

use super::id::WindowId;
use super::{Client, Fail, Server};
use crate::atom::Atom;
use crate::wire::Fields;

/// 時刻の半周。これより先は過去とみなす。
const HALF: u32 = 0x8000_0000;

/// `time` が `than` より後か。時刻は 32 ビットを巡る。
const fn later(time: u32, than: u32) -> bool {
    let ahead = time.wrapping_sub(than);
    ahead != 0 && ahead <= HALF
}

#[derive(Clone, Copy, Debug)]
struct Selection {
    /// 持ち主のウィンドウと、持ち主にした接続。無ければ `None`。
    owner: Option<(WindowId, Client)>,
    /// 持ち主を最後に変えた時刻。持ち主が消えても残る。
    since: u32,
}

#[derive(Debug, Default)]
pub(super) struct Selections(Map<Atom, Selection>);

impl Selections {
    /// `gone` の持つ選択を、持ち主の無い選択にする。
    pub(super) fn drop_window(&mut self, gone: WindowId) {
        for selection in self.0.values_mut() {
            if selection.owner.is_some_and(|(window, _)| window == gone) {
                selection.owner = None;
            }
        }
    }

    /// `client` が持ち主にした選択を、持ち主の無い選択にする。
    pub(super) fn drop_client(&mut self, client: Client) {
        for selection in self.0.values_mut() {
            if selection.owner.is_some_and(|(_, owner)| owner == client) {
                selection.owner = None;
            }
        }
    }
}

impl Server {
    pub(super) fn set_selection_owner(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = fields.u32()?;
        let atom = Atom(fields.u32()?);
        let time = fields.u32()?;
        fields.done()?;
        // 0 は CurrentTime。
        let time = if time == 0 { self.time } else { time };
        // 先の時刻の要求は、他の欄を調べずに捨てる。
        if later(time, self.time) {
            return Ok(());
        }
        let window = (window != 0).then_some(WindowId(window));
        if let Some(window) = window {
            self.window(window)?;
        }
        self.atom(atom)?;
        let before = self.selections.0.get(&atom).copied();
        if before.is_some_and(|before| later(before.since, time)) {
            return Ok(());
        }
        if let Some((old, holder)) = before.and_then(|before| before.owner)
            && (window.is_none() || holder != client)
        {
            self.event(holder, 29, 0, |out| out.u32(time).u32(old.0).u32(atom.0));
        }
        self.selections.0.insert(atom, Selection { owner: window.map(|window| (window, client)), since: time });
        Ok(())
    }

    pub(super) fn get_selection_owner(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let atom = Atom(fields.u32()?);
        fields.done()?;
        self.atom(atom)?;
        let owner = self.selections.0.get(&atom).and_then(|selection| selection.owner).map(|(window, _)| window);
        self.reply(client, 0, |out| out.u32(WindowId::or_none(owner)));
        Ok(())
    }
}
