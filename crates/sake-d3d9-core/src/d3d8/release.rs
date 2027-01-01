//! IUnknown::Release。
//!
//! 実機 (guest/d3d8full.golden): 全画面の装置が消える Release は、窓と画面の大きさを戻してから参照の数を返す。全画面で Present した装置は、戻す前に最後のエラーを 0 にする。

use core::marker::PhantomData;

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::cases::D3d8Case;
use super::resource::stopped;
use super::switch::{ScreenCall, Switch};
use crate::common::lives::{Cleanup, Objects, keeper, release};
use crate::common::table::{Counting, Object, Table};

/// 全画面の装置の覆っている窓と、戻すときの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Full {
    /// 覆っている窓。
    pub window: u32,
    /// 覆う前の様式。
    pub style: u32,
    /// 覆う前の拡張の様式。
    pub ex_style: u32,
    /// 全画面にする前の画面の大きさ。
    pub home: [u32; 2],
    /// 全画面で Present したか。
    pub presented: bool,
    /// 画面の更新の速さ ([`mode_refresh`](super::settle::mode_refresh))。
    pub refresh: u32,
}

/// Release の借りる状態。
pub struct Releasable<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// 全画面の装置の窓。
    pub full: &'a mut BTreeMap<u32, Full>,
}

/// Release の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leaving {
    /// 消えた物の領域と区画を順に返す。
    Reclaim(Cleanup<Va>),
    /// 全画面の装置が消えたので、窓と画面を戻してから `refs` を返す。
    Restore {
        /// user32 の入口の呼び出し。
        call: ScreenCall,
        /// 呼ぶ前に最後のエラーを 0 にするか。
        clear: bool,
    },
}

impl Ask for Leaving {
    type Reply = ();
}

/// 返し終えた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Left {
    /// 答える参照の数。
    pub refs: u32,
    /// 残りの切り替え。
    pub switch: Switch,
    /// 次の呼び出しの前に最後のエラーを 0 にするか。
    pub clear: bool,
}

impl Left {
    /// 戻す窓があれば戻し、無ければ参照の数を返す。
    fn go(mut self) -> Step<Leaving, Left> {
        match self.switch.call() {
            Some(call) => Step::Ask(Leaving::Restore { call, clear: core::mem::take(&mut self.clear) }, self),
            None => Step::Done(Answer::new(self.refs)),
        }
    }
}

/// どのインターフェイスの Release も。
pub struct Release<K>(PhantomData<K>);

impl<K: Counting<Vec<u8>> + 'static> Operation for Release<K> {
    type Args = (ComObject,);
    type State<'a> = Releasable<'a, K>;
    type Ask = Leaving;
    type Next = Left;

    /// IUnknown::Release。
    ///
    /// # 契約
    /// - 拒む: Direct3D 8 のオブジェクトでないか、アプリの持つ参照が無ければ止まる
    /// - 後: 参照を一つ減らし、消えた物を返す頼み。全画面の装置が消えたら、その後で窓を戻す頼み @test(tests::the_last_release_of_a_full_screen_device_restores_it)
    /// - 失敗: 変えうる objects — 幾つかを消した後で止まる
    fn start(state: Releasable<'_, K>, (this,): (ComObject,)) -> Result<Step<Leaving, Left>, Halt> {
        let Releasable { objects, full } = state;
        let held = objects.get(&keeper(objects, this.0)).is_some_and(Object::is_held);
        if !held {
            return Err(Halt::Refused(D3d8Case::NotDirect3dObject.into()));
        }
        let (refs, cleanup) = release(objects, this.0).map_err(stopped)?;
        let gone = full.keys().copied().find(|device| objects.life(*device).is_none());
        let restored = gone.and_then(|device| full.remove(&device));
        let switch = Switch::new(restored, restored.map(|full| full.home), None);
        let left = Left { refs, switch, clear: restored.is_some_and(|full| full.presented) };
        Ok(if cleanup.is_empty() { left.go() } else { Step::Ask(Leaving::Reclaim(cleanup), left) })
    }

    fn resume(_: Releasable<'_, K>, left: Left, (): ()) -> Result<Step<Leaving, Left>, Halt> {
        Ok(left.go())
    }
}

#[cfg(test)]
mod tests;
