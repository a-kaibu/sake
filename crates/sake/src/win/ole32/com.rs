//! COM のオブジェクト: ゲストのメモリに置く仮想関数の表 (vtable) と、オブジェクトの番地。
//!
//! 一つのインターフェイスは [`Interface`] の表で、並びは SDK のヘッダの宣言の順と同じである。
//! 実装した方法は境界の入口 ([`crate::win::GateTarget::Method`]) に、実装していない方法は実装していない
//! import と同じ入口 ([`crate::win::GateTarget::Missing`]) に結びつく。表はインターフェイスごとに一度だけ
//! ゲストのメモリに置き、オブジェクトは先頭の語がその表を指す 16 バイトの区画である。

use crate::win::cases::Ole32Case;
use crate::win::abi::{self, Guest};
use std::collections::BTreeMap;

use kome::Resource;

use crate::win::api::Api;
use crate::win::ctx::{Ctx, DllState};
use crate::win::{Env, GateTarget, Reply, Windows, state};
use crate::end::End;
use crate::guest::{GRANULE, PageLen, Va};

/// GUID の 16 バイト (Data1・Data2・Data3 は小さい桁から)。
pub(in crate::win) const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> [u8; 16] {
    let [a0, a1, a2, a3] = data1.to_le_bytes();
    let [b0, b1] = data2.to_le_bytes();
    let [c0, c1] = data3.to_le_bytes();
    let [d0, d1, d2, d3, d4, d5, d6, d7] = data4;
    [a0, a1, a2, a3, b0, b1, c0, c1, d0, d1, d2, d3, d4, d5, d6, d7]
}

/// IID_IUnknown。
pub(in crate::win) const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);

/// QueryInterface の頭: 出力先 `out` を NULL にしてから、求める IID を `iid` から読む。
///
/// # 契約
/// - 拒む: 出力先に書けないか IID を読めなければ、access violation の答え
/// - 後: 出力先が NULL になった後の、`iid` の 16 バイト @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を NULL にした後で、IID を読めない
///
/// 篩型で絞らない: ゲストの番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, Va, Va) -> Result<Result<[u8; _], Reply>, End>)]
pub(in crate::win) fn wanted_iid<D: DllState>(ctx: &mut Ctx<'_, '_, D>, iid: Va, out: Va) -> Result<Result<[u8; 16], Reply>, End> {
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
    /// 欄 `slot` の実装。欄が表の外か、実装していない欄なら `None`。
    pub(in crate::win) fn method(&'static self, slot: usize) -> Option<&'static Api> {
        match self.slots.get(slot)? {
            Slot::Api(api) => Some(api),
            Slot::Missing(_) => None,
        }
    }
}

/// オブジェクトの区画の大きさ。
const OBJECT: u32 = 16;

/// ゲストのメモリの COM の領域。
#[derive(Debug, Default)]
pub struct Com {
    /// ゲストに仮想関数の表を置いたインターフェイスと、その番地。
    vtables: Vec<(&'static Interface, u32)>,
    /// 空いた区画。
    free: Vec<u32>,
    /// 今の確保の領域の次に使う番地と終わり。
    cursor: Option<(u32, u32)>,
}

/// 今の領域に `len` バイトが収まるなら、先頭・次の位置・終わり (Flux は枝の合流で篩型を組めないので、判定を一つの関数に閉じる)。
///
/// # 契約
/// - 拒む: 収まらなければ (区画が無い・次の位置が表せない・終わりを超える) `None`
/// - 後: 今の領域の先頭から `len` バイトが終わりを超えずに収まるなら、先頭・次の位置・終わり @test(a_request_fits_only_up_to_the_end_of_the_area)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
fn fits_in(cursor: Option<(u32, u32)>, len: u32) -> Option<(u32, u32, u32)> {
    let (next, end) = cursor?;
    let after = next.checked_add(len)?;
    if after <= end { Some((next, after, end)) } else { None }
}

impl Windows {
    /// COM の領域から `len` バイト (16 の倍数に切り上げる) を確保する。
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32) -> Result<Result<u32, Resource>, End>)]
    fn com_bytes(&mut self, env: &mut Env<'_>, len: u32) -> Result<Result<u32, Resource>, End> {
        let len = len.div_ceil(OBJECT).checked_mul(OBJECT).ok_or(state("COM の区画の大きさ"))?;
        if let Some((next, after, end)) = fits_in(self.own.ole32.com.cursor, len) {
            self.own.ole32.com.cursor = Some((after, end));
            return Ok(Ok(next));
        }
        if len > GRANULE {
            return Err(state("COM の区画が確保の粒度より大きい"));
        }
        let base = match self.allocate(env, PageLen::GRANULE, crate::win::kernel32::vm::Origin::Com)? {
            Ok(base) => base,
            Err(resource) => return Ok(Err(resource)),
        };
        let end = base.get().checked_add(GRANULE).ok_or(state("COM の領域の終わり"))?;
        self.own.ole32.com.cursor = Some((base.get().checked_add(len).ok_or(state("COM の区画"))?, end));
        Ok(Ok(base.get()))
    }

    /// インターフェイスの仮想関数の表を (無ければ置いて) 返す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, &Interface) -> Result<Result<u32, Resource>, End>)]
    fn vtable(&mut self, env: &mut Env<'_>, interface: &'static Interface) -> Result<Result<u32, Resource>, End> {
        if let Some((_, addr)) = self.own.ole32.com.vtables.iter().find(|(placed, _)| *placed == interface) {
            return Ok(Ok(*addr));
        }
        let mut words = Vec::with_capacity(interface.slots.len().saturating_mul(4));
        for (at, slot) in interface.slots.iter().enumerate() {
            let target = match slot {
                Slot::Api(_) => GateTarget::Method(interface, at),
                Slot::Missing(name) => GateTarget::Missing { module: format!("{}.dll", interface.module.name()), symbol: (*name).to_owned() },
            };
            let gate = self.gate_address(target).ok_or(End::Limit(Resource::Objects))?;
            words.extend_from_slice(&gate.to_le_bytes());
        }
        let len = u32::try_from(words.len()).map_err(|_| state("仮想関数の表の大きさ"))?;
        let addr = match self.com_bytes(env, len)? {
            Ok(addr) => addr,
            Err(resource) => return Ok(Err(resource)),
        };
        if abi::write_bytes(self.core.process, env, Va::new(addr), &words).or_fault()?.is_err() {
            return Err(state("仮想関数の表を書けない"));
        }
        self.own.ole32.com.vtables.push((interface, addr));
        Ok(Ok(addr))
    }

    /// `interface` のオブジェクトの区画を作り、その番地 (ゲストに渡すポインタ) を返す。
    #[flux_rs::spec(fn(&mut Self, &mut Env, &Interface) -> Result<Result<u32, Resource>, End>)]
    pub(crate) fn com_new(&mut self, env: &mut Env<'_>, interface: &'static Interface) -> Result<Result<u32, Resource>, End> {
        let vtable = match self.vtable(env, interface)? {
            Ok(vtable) => vtable,
            Err(resource) => return Ok(Err(resource)),
        };
        let addr = match self.own.ole32.com.free.pop() {
            Some(addr) => addr,
            None => match self.com_bytes(env, OBJECT)? {
                Ok(addr) => addr,
                Err(resource) => return Ok(Err(resource)),
            },
        };
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&vtable.to_le_bytes());
        if abi::write_bytes(self.core.process, env, Va::new(addr), &bytes).or_fault()?.is_err() {
            return Err(state("COM のオブジェクトを書けない"));
        }
        Ok(Ok(addr))
    }

    /// オブジェクトの区画を空ける (先頭の語を 0 にして、古いポインタからの呼び出しを捕まえる)。
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32) -> Result<(), End>)]
    pub(crate) fn com_free(&mut self, env: &mut Env<'_>, addr: u32) -> Result<(), End> {
        if abi::write_bytes(self.core.process, env, Va::new(addr), &[0u8; 16]).or_fault()?.is_err() {
            return Err(state("COM のオブジェクトを消せない"));
        }
        self.own.ole32.com.free.push(addr);
        Ok(())
    }
}

/// S_OK。
pub(in crate::win) const S_OK: u32 = 0;
/// S_FALSE。
pub(in crate::win) const S_FALSE: u32 = 1;

/// 参照の数を数える COM のオブジェクトの表 (区画の番地から、参照の数と値へ)。区画を作る・空けるのは caller。
#[derive(Debug)]
pub struct Counted<T> {
    objects: BTreeMap<u32, (u32, T)>,
}

impl<T> Default for Counted<T> {
    fn default() -> Self {
        Self { objects: BTreeMap::new() }
    }
}

impl<T: Copy> Counted<T> {
    /// `addr` のオブジェクトの値。
    pub(in crate::win) fn counted_value(&self, addr: u32) -> Option<T> {
        self.objects.get(&addr).map(|(_, value)| *value)
    }

    /// 区画 `addr` の新しいオブジェクトを参照 1 で覚える。
    #[flux_rs::spec(fn(&mut Self, u32, T))]
    pub(in crate::win) fn counted_insert(&mut self, addr: u32, value: T) {
        self.objects.insert(addr, (1, value));
    }

    /// オブジェクトが一つも無いか。
    ///
    /// # 契約
    /// - 後: 参照の残るオブジェクトが無ければ真 @test(sake::guests wmimods::the_default_host_matches_windows)
    pub(in crate::win) fn counted_none(&self) -> bool {
        self.objects.is_empty()
    }

    /// `addr` のオブジェクトの値を `value` に置き換える (参照の数は変えない)。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ `state` の失敗
    /// - 後: `addr` の値は `value` @test(sake::guests olestream::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, T) -> Result<(), End>)]
    pub(in crate::win) fn counted_put(&mut self, addr: u32, value: T) -> Result<(), End> {
        let (_, old) = self.objects.get_mut(&addr).ok_or(state("参照を数えるオブジェクトが無い"))?;
        *old = value;
        Ok(())
    }

    /// 参照を一つ増やす。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ `state` の失敗。数があふれれば `Limit(Objects)`
    /// - 後: 増やした後の数 @test(sake::guests asmps10::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, End>)]
    pub(in crate::win) fn counted_add(&mut self, addr: u32) -> Result<u32, End> {
        let (refs, _) = self.objects.get_mut(&addr).ok_or(state("参照を数えるオブジェクトが無い"))?;
        *refs = added(*refs).ok_or(End::Limit(Resource::Objects))?;
        Ok(*refs)
    }

    /// 参照を一つ減らし、0 になったら表から外す。区画を空けるのは caller。
    ///
    /// # 契約
    /// - 拒む: 表に無いか参照が 0 なら `state` の失敗
    /// - 後: 残りの数と、0 になったなら外した値 @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(u32, Option<T>), End>)]
    pub(in crate::win) fn counted_release(&mut self, addr: u32) -> Result<(u32, Option<T>), End> {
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
pub(in crate::win) enum Released {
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
///
/// 篩型で絞らない: 数はどの値でも (上限を越えるなら `None`)
pub(in crate::win) const fn added(refs: u32) -> Option<u32> {
    refs.checked_add(1)
}

/// `refs` 個の参照から一つ減らした後 (IUnknown::Release の数え方)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 0 なら None、1 なら最後、他は一つ減らした残り @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(in crate::win) const fn released(refs: u32) -> Option<Released> {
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
pub(in crate::win) fn com_out(process: kome::ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<(), End> {
    if addr == 0 || abi::write_bytes(process, env, Va::new(addr), bytes).or_fault()?.is_err() {
        return Err(crate::win::api::unsupported(api, Ole32Case::NullOrUnwritableOut));
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::{Interface, Slot, fits_in};

    /// 実装しているインターフェイス。
    const INTERFACES: &[&Interface] = &[
        &crate::win::dsound::vtables::IDIRECTSOUND,
        &crate::win::dsound::vtables::IDIRECTSOUND_UNKNOWN,
        &crate::win::dsound::vtables::IDIRECTSOUNDBUFFER,
        &crate::win::dsound::vtables::IDIRECTSOUNDBUFFER_UNKNOWN,
        &crate::win::dsound::vtables::IDIRECTSOUNDNOTIFY,
        &crate::win::dsound::vtables::IDIRECTSOUNDNOTIFY_UNKNOWN,
        &crate::win::dsound::vtables::IDIRECTSOUND8,
        &crate::win::dsound::vtables::IDIRECTSOUNDBUFFER8,
        &crate::win::ddraw::vtables::IDIRECTDRAW7,
        &crate::win::ddraw::vtables::IDIRECT3D7,
        &crate::win::ddraw::vtables::IDIRECT3DDEVICE7,
        &crate::win::ddraw::vtables::IDIRECT3DVERTEXBUFFER7,
        &crate::win::ddraw::vtables::IDIRECTDRAW,
        &crate::win::ddraw::vtables::IDIRECTDRAW4,
        &crate::win::ddraw::vtables::IDIRECTDRAW2,
        &crate::win::ddraw::vtables::IDIRECTDRAWSURFACE1,
        &crate::win::ddraw::vtables::IDIRECTDRAWSURFACE2,
        &crate::win::ddraw::vtables::IDIRECTDRAWSURFACE3,
        &crate::win::ddraw::vtables::IDIRECTDRAWSURFACE4,
        &crate::win::ddraw::vtables::IDIRECTDRAWSURFACE7,
        &crate::win::ddraw::vtables::IDIRECTDRAWPALETTE,
        &crate::win::ddraw::vtables::IDIRECTDRAWCLIPPER,
        &crate::win::ddraw::vtables::IDIRECT3D,
        &crate::win::ddraw::vtables::IDIRECT3D2,
        &crate::win::ddraw::vtables::IDIRECT3D3,
        &crate::win::ddraw::vtables::IDIRECT3DTEXTURE,
        &crate::win::ddraw::vtables::IDIRECT3DTEXTURE2,
        &crate::win::ddraw::vtables::IDIRECTDRAWGAMMACONTROL,
        &crate::win::dxgi::vtables::IDXGIFACTORY2,
        &crate::win::dxgi::vtables::IDXGIADAPTER2,
        &crate::win::dxgi::vtables::IDXGIOUTPUT,
        &crate::win::dxgi::vtables::IDXGISWAPCHAIN3,
        &crate::win::dxgi::vtables::IDXGIDEVICE3,
        &crate::win::dxgi::vtables::IDXGIRESOURCE1,
        &crate::win::dxgi::vtables::IDXGISURFACE2,
        &crate::win::d3d11::vtables::ID3D11DEVICECONTEXT2,
        &crate::win::d3d11::vtables::IUNKNOWN,
        &crate::win::d3d11::vtables::ID3D11DEVICE3,
        &crate::win::d3d11::vtables::ID3D11BUFFER,
        &crate::win::d3d11::vtables::ID3D11TEXTURE1D,
        &crate::win::d3d11::vtables::ID3D11TEXTURE2D,
        &crate::win::d3d11::vtables::ID3D11TEXTURE3D,
        &crate::win::d3d11::vtables::ID3D11SHADERRESOURCEVIEW,
        &crate::win::d3d11::vtables::ID3D11RENDERTARGETVIEW,
        &crate::win::d3d11::vtables::ID3D11DEPTHSTENCILVIEW,
        &crate::win::d3d11::vtables::ID3D11UNORDEREDACCESSVIEW,
        &crate::win::d3d11::vtables::ID3D11BLENDSTATE1,
        &crate::win::d3d11::vtables::ID3D11RASTERIZERSTATE1,
        &crate::win::d3d11::vtables::ID3D11DEPTHSTENCILSTATE,
        &crate::win::d3d11::vtables::ID3D11SAMPLERSTATE,
        &crate::win::d3d11::vtables::ID3D11QUERY,
        &crate::win::d3d11::vtables::ID3D11INPUTLAYOUT,
        &crate::win::d3d11::vtables::ID3D11VERTEXSHADER,
        &crate::win::d3d11::vtables::ID3D11PIXELSHADER,
        &crate::win::d3d11::vtables::ID3DUSERDEFINEDANNOTATION,
        &crate::win::d3d11::vtables::ID3D10BUFFER,
        &crate::win::ole32::stream::ISTREAM,
        &crate::win::shlwapi::memstream::MEMORY_STREAM,
        &crate::win::ole32::malloc::IMALLOC,
        &crate::win::ole32::taskbar::ITASKBARLIST4,
        &crate::win::ole32::wmi::vtables::IWBEMLOCATOR,
        &crate::win::ole32::wmi::vtables::IWBEMSERVICES,
        &crate::win::ole32::wmi::vtables::IENUMWBEMCLASSOBJECT,
        &crate::win::ole32::wmi::vtables::IWBEMCLASSOBJECT,
        &crate::win::winmm::wasapi::vtables::IMMDEVICEENUMERATOR,
        &crate::win::winmm::wasapi::vtables::IMMDEVICECOLLECTION,
        &crate::win::winmm::wasapi::vtables::IMMDEVICE,
        &crate::win::winmm::wasapi::vtables::IMMENDPOINT,
        &crate::win::winmm::wasapi::vtables::IPROPERTYSTORE,
        &crate::win::winmm::wasapi::vtables::IAUDIOCLIENT,
        &crate::win::winmm::wasapi::vtables::IAUDIORENDERCLIENT,
        &crate::win::winmm::wasapi::vtables::IUNKNOWN,
        &crate::win::oleaut32::picture::IPICTURE,
        &crate::win::d3d8::vtables::IDIRECT3D8,
        &crate::win::d3d8::vtables::IDIRECT3DDEVICE8,
        &crate::win::d3d8::vtables::IDIRECT3DSWAPCHAIN8,
        &crate::win::d3d8::vtables::IDIRECT3DTEXTURE8,
        &crate::win::d3d8::vtables::IDIRECT3DVOLUMETEXTURE8,
        &crate::win::d3d8::vtables::IDIRECT3DCUBETEXTURE8,
        &crate::win::d3d8::vtables::IDIRECT3DVERTEXBUFFER8,
        &crate::win::d3d8::vtables::IDIRECT3DINDEXBUFFER8,
        &crate::win::d3d8::vtables::IDIRECT3DSURFACE8,
        &crate::win::d3d8::vtables::IDIRECT3DVOLUME8,
        &crate::win::d3d9::vtables::IDIRECT3D9,
        &crate::win::d3d9::vtables::IDIRECT3DDEVICE9,
        &crate::win::d3d9::vtables::IDIRECT3DTEXTURE9,
        &crate::win::d3d9::vtables::IDIRECT3DSURFACE9,
        &crate::win::d3d9::vtables::IDIRECT3DVERTEXBUFFER9,
        &crate::win::d3d9::vtables::IDIRECT3DINDEXBUFFER9,
        &crate::win::d3d9::vtables::IDIRECT3DVERTEXDECLARATION9,
        &crate::win::d3d9::vtables::IDIRECT3DPIXELSHADER9,
        &crate::win::d3d9::vtables::IDIRECT3DVERTEXSHADER9,
        &crate::win::d3d9::vtables::IDIRECT3DSTATEBLOCK9,
        &crate::win::d3d9::vtables::IDIRECT3DSWAPCHAIN9,
        &crate::win::d3d9::vtables::IDIRECT3DQUERY9,
        &crate::win::d3d9::vtables::IDIRECT3DSHADERVALIDATOR9,
        &crate::win::d2d1::vtables::ID2D1FACTORY2,
        &crate::win::d2d1::vtables::ID2D1MULTITHREAD,
        &crate::win::d2d1::vtables::ID2D1RECTANGLEGEOMETRY,
        &crate::win::d2d1::vtables::ID2D1ROUNDEDRECTANGLEGEOMETRY,
        &crate::win::d2d1::vtables::ID2D1ELLIPSEGEOMETRY,
        &crate::win::d2d1::vtables::ID2D1GEOMETRYGROUP,
        &crate::win::d2d1::vtables::ID2D1TRANSFORMEDGEOMETRY,
        &crate::win::d2d1::vtables::ID2D1PATHGEOMETRY1,
        &crate::win::d2d1::vtables::ID2D1GEOMETRYSINK,
        &crate::win::d2d1::vtables::ID2D1STROKESTYLE1,
        &crate::win::d2d1::vtables::ID2D1DRAWINGSTATEBLOCK1,
        &crate::win::d2d1::vtables::ID2D1HWNDRENDERTARGET,
        &crate::win::d2d1::vtables::ID2D1BITMAPRENDERTARGET,
        &crate::win::d2d1::vtables::ID2D1BITMAP,
        &crate::win::d2d1::vtables::ID2D1SOLIDCOLORBRUSH,
        &crate::win::d2d1::vtables::ID2D1LINEARGRADIENTBRUSH,
        &crate::win::d2d1::vtables::ID2D1GRADIENTSTOPCOLLECTION,
        &crate::win::d2d1::vtables::ID2D1DEVICECONTEXT,
        &crate::win::d2d1::vtables::ID2D1GDIINTEROPRENDERTARGET,
        &crate::win::d2d1::vtables::ID2D1DEVICE,
        &crate::win::dinput8::vtables::IDIRECTINPUT8A,
        &crate::win::dinput8::vtables::IDIRECTINPUT8W,
        &crate::win::dinput8::vtables::IDIRECTINPUT8_UNKNOWN,
        &crate::win::dinput8::vtables::IDIRECTINPUTDEVICE8A,
        &crate::win::dinput8::vtables::IDIRECTINPUTDEVICE8W,
        &crate::win::dinput8::vtables::IDIRECTINPUTDEVICE8_UNKNOWN,
        &crate::win::dinput::vtables::IDIRECTINPUTA,
        &crate::win::dinput::vtables::IDIRECTINPUTW,
        &crate::win::dinput::vtables::IDIRECTINPUT_UNKNOWN,
        &crate::win::dinput::vtables::IDIRECTINPUTDEVICEA,
        &crate::win::dinput::vtables::IDIRECTINPUTDEVICEW,
        &crate::win::dinput::vtables::IDIRECTINPUTDEVICE_UNKNOWN,
        &crate::win::quartz::graph::IGRAPHBUILDER,
        &crate::win::quartz::graph::IMEDIACONTROL,
        &crate::win::quartz::graph::IMEDIAEVENT,
        &crate::win::quartz::graph::IBASICAUDIO,
        &crate::win::quartz::graph::FILTERGRAPH_UNKNOWN,
        &crate::win::d3d12::vtables::ID3D12DEBUG,
        &crate::win::d3d12::vtables::ID3D12DEBUG1,
        &crate::win::d3d12::vtables::ID3D12DEBUG2,
        &crate::win::d3d12::vtables::ID3D12TOOLS,
        &crate::win::d3d12::vtables::ID3D12DEVICEREMOVEDEXTENDEDDATASETTINGS,
        &crate::win::d3d12::vtables::ID3D12SDKCONFIGURATION,
        &crate::win::d3d12::vtables::ID3D12DEVICEFACTORY,
        &crate::win::d3d12::vtables::ID3D12DEVICECONFIGURATION,
        &crate::win::d3d12::vtables::ID3D12DEVICE_UNKNOWN,
        &crate::win::d3d12::vtables::ID3D12DEVICE,
        &crate::win::d3d12::vtables::ID3D12ROOTSIGNATUREDESERIALIZER,
        &crate::win::d3d12::vtables::ID3D12VERSIONEDROOTSIGNATUREDESERIALIZER,
        &crate::win::d3dcompiler::vtables::ID3DBLOB,
        &crate::win::d3dcompiler::vtables::ID3D11SHADERREFLECTION,
        &crate::win::d3dcompiler::vtables::ID3D11SHADERREFLECTIONCONSTANTBUFFER,
        &crate::win::d3dcompiler::vtables::ID3D11SHADERREFLECTIONVARIABLE,
        &crate::win::d3dcompiler::vtables::ID3D11SHADERREFLECTIONTYPE,
        &crate::win::windowscodecs::factory::IWICIMAGINGFACTORY,
        &crate::win::windowscodecs::factory::IWICIMAGINGFACTORY2,
        &crate::win::windowscodecs::factory::WIC_UNKNOWN,
        &crate::win::windowscodecs::palette::IWICPALETTE,
        &crate::win::windowscodecs::bitmap::IWICBITMAP,
        &crate::win::windowscodecs::bitmap::IWICBITMAPLOCK,
        &crate::win::windowscodecs::converter::IWICFORMATCONVERTER,
        &crate::win::windowscodecs::transform::IWICBITMAPCLIPPER,
        &crate::win::windowscodecs::transform::IWICBITMAPFLIPROTATOR,
        &crate::win::windowscodecs::scaler::IWICBITMAPSCALER,
        &crate::win::windowscodecs::stream::IWICSTREAM,
        &crate::win::windowscodecs::decoder::IWICBITMAPDECODER,
        &crate::win::windowscodecs::frame::IWICBITMAPFRAMEDECODE,
        &crate::win::windowscodecs::reader::IWICMETADATAQUERYREADER,
        &crate::win::windowscodecs::names::IENUMSTRING,
        &crate::win::windowscodecs::info::IWICCOMPONENTINFO,
        &crate::win::windowscodecs::info::IWICPIXELFORMATINFO2,
        &crate::win::dwrite::vtables::IDWRITEFACTORY7,
        &crate::win::dwrite::vtables::IDWRITETEXTFORMAT3,
        &crate::win::dwrite::vtables::IDWRITERENDERINGPARAMS3,
        &crate::win::dwrite::vtables::IDWRITENUMBERSUBSTITUTION,
        &crate::win::dwrite::vtables::IDWRITEFACTORY_UNKNOWN,
        &crate::win::dwrite::vtables::IDWRITETEXTFORMAT_UNKNOWN,
        &crate::win::dwrite::fontvtables::IDWRITEFONTCOLLECTION3,
        &crate::win::dwrite::fontvtables::IDWRITEFONTFAMILY2,
        &crate::win::dwrite::fontvtables::IDWRITEFONTLIST2,
        &crate::win::dwrite::fontvtables::IDWRITEFONT3,
        &crate::win::dwrite::fontvtables::IDWRITEFONTFACE7,
        &crate::win::dwrite::fontvtables::IDWRITEFONTFACEREFERENCE,
        &crate::win::dwrite::fontvtables::IDWRITEFONTFILE,
        &crate::win::dwrite::fontvtables::IDWRITELOCALFONTFILELOADER,
        &crate::win::dwrite::fontvtables::IDWRITELOCALIZEDSTRINGS,
        &crate::win::dwrite::fontvtables::IDWRITEFONTFAMILY_UNKNOWN,
        &crate::win::dwrite::fontvtables::IDWRITELOCALIZEDSTRINGS_UNKNOWN,
        &crate::win::dwrite::fontvtables::IDWRITELOCALFONTFILELOADER_UNKNOWN,
        &crate::win::dwrite::layoutvtables::IDWRITETEXTLAYOUT4,
        &crate::win::dwrite::layoutvtables::IDWRITETEXTLAYOUT_UNKNOWN,
        &crate::win::dwrite::fontvtables::IDWRITEFONTFALLBACK1,
        &crate::win::dwrite::fontvtables::IDWRITEFONTFALLBACK_UNKNOWN,
    ];

    /// 収まるのは、区画があり、次の位置に足しても表せて、終わりを超えないときだけ (ちょうど終わりまでは収まる)。
    #[test]
    fn a_request_fits_only_up_to_the_end_of_the_area() {
        assert_eq!(fits_in(None, 16), None);
        assert_eq!(fits_in(Some((0x100, 0x200)), 0x100), Some((0x100, 0x200, 0x200)));
        assert_eq!(fits_in(Some((0x100, 0x200)), 0x10), Some((0x100, 0x110, 0x200)));
        assert_eq!(fits_in(Some((0x100, 0x200)), 0x101), None);
        assert_eq!(fits_in(Some((u32::MAX - 1, u32::MAX)), 16), None);
    }

    #[test]
    fn every_dll_has_functions_or_interfaces() {
        for &dll in crate::win::api::Dll::ALL {
            let Some(functions) = dll.within() else { continue };
            let interfaces = INTERFACES.iter().any(|interface| interface.module == dll);
            assert!(!functions.is_empty() || interfaces, "{} の関数もインターフェイスも表に無い", dll.name());
        }
    }

    /// インターフェイスと方法の宣言を SDK の順に写したゲストのヘッダ。
    const HEADERS: [&str; 8] = [
        include_str!("../../../../../guest/ddraw.h"),
        include_str!("../../../../../guest/d3d8.h"),
        include_str!("../../../../../guest/d3d9.h"),
        include_str!("../../../../../guest/dxgi.h"),
        include_str!("../../../../../guest/d3d11.h"),
        include_str!("../../../../../guest/wmi.h"),
        include_str!("../../../../../guest/wasapi.h"),
        include_str!("../../../../../guest/d2d.h"),
    ];

    /// 比べるための名前 (小文字、下線なし)。
    fn normal(name: &str) -> String {
        name.replace('_', "").to_ascii_lowercase()
    }

    /// 行 `line` が関数の表 (`UNKNOWN(..)`・`METHOD(名前, ..)`) か番号の列挙 (`頭_名前,`) に足す方法。列挙の頭は最初の名前が決める。
    fn declared<'h>(line: &'h str, head: &mut Option<&'h str>) -> Vec<String> {
        if line.starts_with("UNKNOWN(") {
            return ["queryinterface", "addref", "release"].map(str::to_owned).to_vec();
        }
        if let Some(method) = line.strip_prefix("METHOD(") {
            return vec![normal(method.split(',').next().unwrap())];
        }
        let Some(name) = line.strip_suffix(',') else { return Vec::new() };
        *head = head.or_else(|| name.strip_suffix("QUERY_INTERFACE"));
        head.map_or_else(Vec::new, |head| vec![normal(name.strip_prefix(head).unwrap_or(name))])
    }

    /// 仮想関数の表の並びは SDK の宣言の順と同じ。ずれると、ゲストの呼んだ方法と違う方法が動く。
    #[test]
    fn com_vtables() {
        let slots = |interface: &Interface| -> Vec<String> {
            interface.slots.iter().map(|slot| match slot { Slot::Api(api) => api.name, Slot::Missing(name) => name }).map(|name| normal(name.split_once("::").unwrap().1)).collect()
        };
        let tables: Vec<(&str, Vec<String>)> = INTERFACES.iter().map(|interface| (interface.name, slots(interface))).collect();
        for header in HEADERS {
            let (mut methods, mut head, mut compared) = (Vec::new(), None, 0_u32);
            for line in header.lines().map(str::trim) {
                if line == "typedef struct {" || line == "enum {" {
                    (methods, head) = (Vec::new(), None);
                } else if line.starts_with('}') && let Some((_, name)) = line.split_once("/* ") {
                    let name = name.trim_end_matches(" */");
                    let mut same = tables.iter().filter(|(table, _)| *table == name).peekable();
                    assert!(same.peek().is_some() || methods.is_empty(), "{name} の表が無い");
                    for (_, table) in same {
                        assert_eq!(table.get(..methods.len()), Some(methods.as_slice()), "{name}");
                        compared += 1;
                    }
                } else {
                    methods.extend(declared(line, &mut head));
                }
            }
            assert_ne!(compared, 0);
        }
    }
}
