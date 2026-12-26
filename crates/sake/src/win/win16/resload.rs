//! 資源を大域ヒープの塊に読み込む (FindResource・LoadResource・LockResource・FreeResource)。

use sake_ordered::BTreeMap;
use sake_save::Save;

use super::gate::{Call16, Reply16};
use crate::end::End;
use crate::guest::Va;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

/// ファイルの中の資源の中身の、置いたイメージの中の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Stored {
    /// イメージの基底からの位置。
    #[save(1)]
    pub(super) rva: u32,
    /// バイト数。
    #[save(2)]
    pub(super) len: u32,
}

/// 読み込んでいる資源の塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Loaded {
    /// 塊のハンドル。
    #[save(1)]
    handle: u32,
    /// 読み込んで返していない回数。
    #[save(2)]
    users: u32,
}

/// 資源の中身の場所と、読み込んでいる塊。
#[derive(Debug, Default, Save)]
pub(super) struct Loadable {
    /// HRSRC の指す位置 (イメージの基底から) ごとの、ファイルのままの中身。
    #[save(1)]
    stored: BTreeMap<u32, Stored>,
    /// HRSRC の指す位置ごとの、読み込んだ塊。
    #[save(2)]
    loaded: BTreeMap<u32, Loaded>,
}

impl Loadable {
    /// 中身の場所が `stored` の、何も読み込んでいないもの。
    #[flux_rs::spec(fn(BTreeMap<u32, Stored>) -> Loadable)]
    pub(super) const fn new(stored: BTreeMap<u32, Stored>) -> Loadable {
        Loadable { stored, loaded: BTreeMap::new() }
    }
}

/// 資源を読み込んだ塊のハンドル。読み込んでいれば同じ塊で、返す回数が増える。取れなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、FindResource の答えでない HRSRC か、kome の失敗なら `End`
/// - 後: ファイルのままの中身を写した動かせる塊 @test(sake::win16gui resources_are_loaded_into_global_blocks)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 塊を取った後で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn load(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let [_, info] = call.args[..] else { return Err(state("引数の数")) };
    let base = win.core.image_base;
    let rva = win.wide_handle(info).checked_sub(base).ok_or(state("資源の番地"))?;
    let system = win.win16.running_mut()?;
    if let Some(loaded) = system.resources.loaded.get_mut(&rva) {
        loaded.users = loaded.users.saturating_add(1);
        return Ok(Reply16::Return(loaded.handle));
    }
    let stored = *system.resources.stored.get(&rva).ok_or(state("FindResource の答えでない資源"))?;
    let handle = win.global_take(env, stored.len, true)?;
    if handle == 0 {
        return Ok(Reply16::Return(0));
    }
    let len = usize::try_from(stored.len).map_err(|_| state("資源の長さ"))?;
    let from = Va::new(base.wrapping_add(stored.rva));
    let bytes = abi::read_vec(win.core.process, env, from, len).or_fault()?.map_err(|_| state("資源を読めない"))?;
    let system = win.win16.running_mut()?;
    let to = system.global.get(handle).ok_or(state("取ったばかりの塊"))?.base;
    system.resources.loaded.insert(rva, Loaded { handle, users: 1 });
    abi::write_bytes(win.core.process, env, to, &bytes).or_fault()?.map_err(|_| state("取ったばかりの塊へ書けない"))?;
    Ok(Reply16::Return(handle))
}

/// 読み込んだ資源を返す。答えは返せれば 0、読み込んだ資源でなければ渡されたハンドル。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 返していない回数を減らし、無くなれば塊を空ける @test(sake::win16gui resources_are_loaded_into_global_blocks)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 表から外した後で止まる
///
/// 篩型で絞らない: 引数はプログラムが積んだまま (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Call16) -> Result<Reply16, End>)]
pub(super) fn free(win: &mut Windows, env: &mut Env<'_>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    let system = win.win16.running_mut()?;
    let Some((&rva, loaded)) = system.resources.loaded.iter_mut().find(|(_, loaded)| loaded.handle == handle) else { return Ok(Reply16::Return(handle)) };
    loaded.users = loaded.users.saturating_sub(1);
    if loaded.users == 0 {
        system.resources.loaded.remove(&rva);
        win.global_drop(env, handle)?;
    }
    Ok(Reply16::Return(0))
}
