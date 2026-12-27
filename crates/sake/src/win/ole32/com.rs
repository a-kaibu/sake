//! COM のオブジェクト: ゲストのメモリに置く仮想関数の表 (vtable) と、オブジェクトの番地。
//!
//! 一つのインターフェイスは [`Interface`] の表で、並びは SDK のヘッダの宣言の順と同じである。
//! 実装した方法は境界の入口 ([`crate::win::GateTarget::Method`]) に、実装していない方法は実装していない
//! import と同じ入口 ([`crate::win::GateTarget::Missing`]) に結びつく。表はインターフェイスごとに一度だけ
//! ゲストのメモリに置き、オブジェクトは先頭の語がその表を指す 16 バイトの区画である。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::win::cases::Ole32Case;
use crate::win::abi::{self, Guest};
use sake_ordered::BTreeMap;

use kome::Resource;

use crate::win::ctx::{Ctx, DllState};
use crate::win::api::Api;
use crate::win::{Env, Reply, state};
use crate::guest::Va;
use crate::end::End;

pub use sake_num::{guid, with_data1};

/// IID_IUnknown。
pub const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);

/// QueryInterface の頭: 出力先 `out` を NULL にしてから、求める IID を `iid` から読む。
///
/// # 契約
/// - 拒む: 出力先に書けないか IID を読めなければ、access violation の答え
/// - 後: 出力先が NULL になった後の、`iid` の 16 バイト @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先を NULL にした後で、IID を読めない
#[flux_rs::spec(fn(&mut Ctx<D>, Va, Va) -> Result<Result<[u8; _], Reply>, End>)]
pub fn wanted_iid<D: DllState>(ctx: &mut Ctx<'_, '_, D>, iid: Va, out: Va) -> Result<Result<[u8; 16], Reply>, End> {
    match ctx.write_or_raise(out, &[0; 4])? {
        Ok(()) => ctx.read_or_raise::<[u8; 16]>(iid),
        Err(reply) => Ok(Err(reply)),
    }
}

/// 仮想関数の表の一つの位置。
#[derive(Clone, Copy, Debug)]
pub enum Slot {
    /// 実装した方法 (名前は `インターフェイス::方法`、引数の数は this を含む)。
    Api(Api),
    /// 実装していない方法 (呼ばれたら実装していない import として止まる)。
    Missing(&'static str),
}

/// 一つのインターフェイス。
#[derive(Debug)]
pub struct Interface {
    /// モジュール (小文字、拡張子なし)。
    pub module: crate::win::api::Dll,
    /// インターフェイスの名前。
    pub name: &'static str,
    /// 仮想関数の表。
    pub slots: &'static [Slot],
}

/// 同じ静的な表か。
impl PartialEq for Interface {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self, other)
    }
}

impl Eq for Interface {}

impl Interface {
    /// 名前と、表の順の方法の名前。
    #[must_use]
    pub fn methods(&self) -> (&'static str, Vec<&'static str>) {
        let full = self.slots.iter().map(|slot| match slot {
            Slot::Api(api) => api.name,
            Slot::Missing(name) => name,
        });
        (self.name, full.map(|name| name.split_once("::").map(|(_, method)| method).absent(Absent::NotFound, name)).collect())
    }

    /// 欄 `slot` の実装。欄が表の外か、実装していない欄なら `None`。
    pub(in crate::win) fn method(&'static self, slot: usize) -> Option<&'static Api> {
        match self.slots.get(slot)? {
            Slot::Api(api) => Some(api),
            Slot::Missing(_) => None,
        }
    }
}

/// ゲストのメモリの COM の領域。
#[derive(Debug, Default, Save)]
pub struct Com {
    /// ゲストに仮想関数の表を置いたインターフェイスと、その番地。
    #[save(1)]
    pub(super) vtables: Vec<(&'static Interface, u32)>,
    /// 空いた区画。
    #[save(2)]
    pub(super) free: Vec<u32>,
    /// 今の確保の領域の次に使う番地と終わり。
    #[save(3)]
    pub(super) cursor: Option<(u32, u32)>,
}

/// S_OK。
pub const S_OK: u32 = 0;
/// CLASS_E_NOAGGREGATION: 集約できないクラス。
pub const CLASS_E_NOAGGREGATION: u32 = 0x8004_0110;
/// S_FALSE。
pub const S_FALSE: u32 = 1;

/// 参照の数を数える COM のオブジェクトの表 (区画の番地から、参照の数と値へ)。区画を作る・空けるのは caller。
#[derive(Debug, Save)]
pub struct Counted<T> {
    #[save(1)]
    objects: BTreeMap<u32, (u32, T)>,
}

impl<T> Default for Counted<T> {
    fn default() -> Self {
        Self { objects: BTreeMap::new() }
    }
}

impl<T: Copy> Counted<T> {
    /// `addr` のオブジェクトの値。
    #[must_use]
    pub fn counted_value(&self, addr: u32) -> Option<T> {
        self.objects.get(&addr).map(|(_, value)| *value)
    }

    /// 区画 `addr` の新しいオブジェクトを参照 1 で覚える。
    #[flux_rs::spec(fn(&mut Self, u32, T))]
    pub fn counted_insert(&mut self, addr: u32, value: T) {
        self.objects.insert(addr, (1, value));
    }

    /// オブジェクトが一つも無いか。
    ///
    /// # 契約
    /// - 後: 参照の残るオブジェクトが無ければ真 @test(sake::guests wmimods::the_default_host_matches_windows)
    pub(in crate::win) const fn counted_none(&self) -> bool {
        self.objects.is_empty()
    }

    /// `addr` のオブジェクトの値を `value` に置き換える (参照の数は変えない)。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ `state` の失敗
    /// - 後: `addr` の値は `value` @test(sake::guests olestream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, T) -> Result<(), End>)]
    pub fn counted_put(&mut self, addr: u32, value: T) -> Result<(), End> {
        let (_, old) = self.objects.get_mut(&addr).ok_or(state("参照を数えるオブジェクトが無い"))?;
        *old = value;
        Ok(())
    }

    /// 参照を一つ増やす。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ `state` の失敗。数があふれれば `Limit(Objects)`
    /// - 後: 増やした後の数 @test(sake::guests asmps10::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, End>)]
    pub fn counted_add(&mut self, addr: u32) -> Result<u32, End> {
        let (refs, _) = self.objects.get_mut(&addr).ok_or(state("参照を数えるオブジェクトが無い"))?;
        *refs = added(*refs).ok_or(End::Limit(Resource::Objects))?;
        Ok(*refs)
    }

    /// 参照を一つ減らし、0 になったら表から外す。区画を空けるのは caller。
    ///
    /// # 契約
    /// - 拒む: 表に無いか参照が 0 なら `state` の失敗
    /// - 後: 残りの数と、0 になったなら外した値 @test(sake::guests olepicture::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(u32, Option<T>), End>)]
    pub fn counted_release(&mut self, addr: u32) -> Result<(u32, Option<T>), End> {
        let (refs, value) = self.objects.get_mut(&addr).ok_or(state("参照を数えるオブジェクトが無い"))?;
        match released(*refs).ok_or(state("参照の数が 0 のオブジェクト"))? {
            Released::Left(left) => {
                *refs = left.get();
                Ok((left.get(), None))
            }
            Released::Last => {
                let value = *value;
                self.objects.remove(&addr);
                Ok((0, Some(value)))
            }
        }
    }
}

/// 参照を一つ減らした後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Released {
    /// まだ参照が残る (残りの数)。
    Left(core::num::NonZeroU32),
    /// 最後の参照だった: オブジェクトを消す。
    Last,
}

/// `refs` 個の参照に一つ足した後 (IUnknown::AddRef の数え方)。
///
/// # 契約
/// - 拒む: u32 の上限を越えるなら `None`
/// - 後: 一つ増えた数。[`released`] で元に戻る @test(sake::guests dinput8::the_default_host_matches_windows) @kani(ole_reference_added)
#[must_use]
pub const fn added(refs: u32) -> Option<u32> {
    refs.checked_add(1)
}

/// `refs` 個の参照から一つ減らした後 (IUnknown::Release の数え方)。
///
/// # 契約
/// - 後: 0 なら None、1 なら最後、他は一つ減らした残り @test(sake::guests olepicture::the_default_host_matches_windows)
#[must_use]
pub const fn released(refs: u32) -> Option<Released> {
    match refs.checked_sub(1) {
        None => None,
        Some(left) => match core::num::NonZeroU32::new(left) {
            Some(left) => Some(Released::Left(left)),
            None => Some(Released::Last),
        },
    }
}

/// ゲストへ書く。書けなければ扱わない使い方。
#[flux_rs::spec(fn(kome::ProcessId, &mut Env, &str, u32, &[u8]) -> Result<(), End>)]
pub fn com_out(process: kome::ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    if addr == 0 || abi::write_bytes(process, env, Va::new(addr), bytes).or_fault()?.is_err() {
        return Err(crate::win::api::unsupported(api, Ole32Case::NullOrUnwritableOut));
    }
    Ok(())
}
