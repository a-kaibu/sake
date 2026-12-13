//! dsound の関数の表 (`DirectSoundCreate`・`DirectSoundEnumerateA`)、オブジェクトを引くことと
//! 参照の数、IDirectSound の方法。バッファの方法は [`super::buffer`]、仮想関数の表は [`super::vtables`]。

use kome::{Instant, Resource, ThreadId};

use super::{Buffer, Device, Kind, Object};
use crate::end::End;
use crate::guest::{PAGE, Va, align_up};
use crate::win::api::{Api, At, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::com::Interface;
use crate::win::{Env, Reply, Windows, state};

/// 実装している dsound の関数。
pub static APIS: [Api; 2] = [
    api!("dsound", "DirectSoundCreate", direct_sound_create, 3),
    api!("dsound", "DirectSoundEnumerateA", direct_sound_enumerate_a, 2),
];

pub(super) const DS_OK: u32 = 0;
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
pub(super) const E_NOINTERFACE: u32 = 0x8000_4002;
pub(super) const CLASS_E_NOAGGREGATION: u32 = 0x8004_0110;
pub(super) const DSERR_INVALIDCALL: u32 = 0x8878_0032;
pub(super) const DSERR_ALREADYINITIALIZED: u32 = 0x8878_0082;
pub(super) const SPEAKER_CONFIG: u32 = 0x0014_0004;

/// GUID の 16 バイト (Data1・Data2・Data3 は小さい桁から)。
///
/// # 契約
/// - 前: なし
/// - 後: Data1・Data2・Data3 を小さい桁から、Data4 をそのまま並べた 16 バイト
pub(super) const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> [u8; 16] {
    let [a0, a1, a2, a3] = data1.to_le_bytes();
    let [b0, b1] = data2.to_le_bytes();
    let [c0, c1] = data3.to_le_bytes();
    let [d0, d1, d2, d3, d4, d5, d6, d7] = data4;
    [a0, a1, a2, a3, b0, b1, c0, c1, d0, d1, d2, d3, d4, d5, d6, d7]
}

/// IID_IDirectSound。
pub(super) const IID_IDIRECTSOUND: [u8; 16] = guid(0x279A_FA83, 0x4981, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
/// IID_IDirectSoundBuffer。
pub(super) const IID_IDIRECTSOUNDBUFFER: [u8; 16] = guid(0x279A_FA85, 0x4981, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);
/// IID_IDirectSoundNotify。
pub(super) const IID_IDIRECTSOUNDNOTIFY: [u8; 16] = guid(0xB021_0783, 0x89CD, 0x11D0, [0xAF, 0x08, 0x00, 0xA0, 0xC9, 0x25, 0xCD, 0x16]);
/// IID_IUnknown。
pub(super) const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);

/// ゲストのメモリの `len` バイト。読めなければ扱わない使い方。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗か、読めない場所なら `End`
/// - 後: `addr` からの `len` バイト
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn dread(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, addr: u32, len: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let mut bytes = vec![0u8; usize::try_from(len).unwrap_or(0)];
    let _ = api;
    match env.mem(win.process, |mem| mem.read(Va::new(addr), &mut bytes))? {
        Ok(()) => Ok(Ok(bytes)),
        // 実機は読めない引数を access violation とする (membad プローブの comdd 系と同じ規則)。
        Err(fault) => Ok(Err(Reply::Raise(crate::win::access_violation(at.eip, fault)))),
    }
}

/// ゲストのメモリへ書く。書けなければ扱わない使い方。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗か、書けない場所なら `End`
/// - 後: `addr` へ `bytes` を全て書いた
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn dwrite(win: &Windows, env: &mut Env<'_>, api: &'static str, addr: u32, bytes: &[u8]) -> Result<bool, End> {
    // COM のメソッドは出力を書く前に検証して書けなければ E_INVALIDARG — DirectDraw と同じ族
    // (membad プローブの comdd.gm_out*/qi_out* — DirectSound 自体は未測定)。
    let _ = api;
    Ok(env.mem(win.process, |mem| mem.write(Va::new(addr), bytes))?.is_ok())
}

/// バイト列の `at` からの小さい端の 16 ビット。足りなければ 0 (固定長の入力を読むので届かないことはない)。
///
/// # 契約
/// - 前: なし
/// - 後: `at` からの 2 バイト。足りなければ 0
pub(super) fn u16_at(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..).and_then(|tail| tail.first_chunk::<2>()).map(|chunk| u16::from_le_bytes(*chunk)).unwrap_or(0)
}

/// バイト列の `at` からの小さい端の 32 ビット。足りなければ 0 (固定長の入力を読むので届かないことはない)。
///
/// # 契約
/// - 前: なし
/// - 後: `at` からの 4 バイト。足りなければ 0
pub(super) fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..).and_then(|tail| tail.first_chunk::<4>()).map(|chunk| u32::from_le_bytes(*chunk)).unwrap_or(0)
}

/// 新しい COM の区画を作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: `interface` の区画を作り、参照 1 の `dobject` のオブジェクトとして覚えて、その番地を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 区画を作る途中で止まる。オブジェクトは覚えない
/// - 順序: 区画を作ってからオブジェクトを覚える
pub(super) fn dnew_object(win: &mut Windows, env: &mut Env<'_>, interface: &'static Interface, dobject: Kind) -> Result<u32, End> {
    let addr = win.com_new(env, interface)?.map_err(End::Limit)?;
    win.dsound.objects.insert(addr, Object { refs: 1, kind: dobject });
    Ok(addr)
}

/// オブジェクトの状態。DirectSound のオブジェクトでなければ扱わない使い方。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: そのオブジェクトの状態
/// - 失敗: 何も変えない
pub(super) fn dobject<'a>(win: &'a Windows, api: &'static str, this: u32) -> Result<&'a Kind, End> {
    win.dsound.objects.get(&this).map(|object| &object.kind).ok_or(unsupported(api, "DirectSound のオブジェクトでないポインタ"))
}

/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: そのオブジェクトの状態を書き換えられる形で返す (自らは変えない)
/// - 変える: win.dsound
/// - 失敗: 何も変えない
pub(super) fn dobject_mut<'a>(win: &'a mut Windows, api: &'static str, this: u32) -> Result<&'a mut Kind, End> {
    win.dsound.objects.get_mut(&this).map(|object| &mut object.kind).ok_or(unsupported(api, "DirectSound のオブジェクトでないポインタ"))
}

/// 装置のオブジェクトの番地 — IUnknown の facade なら本体に辿る (集約の内側)。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: DeviceUnknown なら本体の番地、他はそのままの番地
/// - 失敗: 何も変えない
pub(super) fn resolve_device(win: &Windows, api: &'static str, this: u32) -> Result<u32, End> {
    match dobject(win, api, this)? {
        Kind::DeviceUnknown { device } => Ok(*device),
        Kind::Device(_) | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => Ok(this),
    }
}

/// バッファのオブジェクトの番地 — IUnknown の facade なら本体に辿る。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: BufferUnknown なら本体の番地、他はそのままの番地
/// - 失敗: 何も変えない
pub(super) fn resolve_buffer(win: &Windows, api: &'static str, this: u32) -> Result<u32, End> {
    match dobject(win, api, this)? {
        Kind::BufferUnknown { buffer } => Ok(*buffer),
        Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => Ok(this),
    }
}

/// 参照を一つ増やす。増やした後の数を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を一つ増やし、増やした後の数を返す
/// - 変える: win.dsound
/// - 失敗: 何も変えない
pub(super) fn dretain(win: &mut Windows, api: &'static str, this: u32) -> Result<u32, End> {
    let object = win.dsound.objects.get_mut(&this).ok_or(unsupported(api, "DirectSound のオブジェクトでないポインタ"))?;
    object.refs = object.refs.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(object.refs)
}

/// オブジェクトと区画を外す。バッファなら通知のスレッドを起こして終わらせる。
///
/// # 契約
/// - 前: `this` は DirectSound のオブジェクト @caller
/// - 拒む: オブジェクトが無いか、区画を空けられなければ `End`
/// - 後: オブジェクトと区画が無い
/// - 変える: win.dsound, win.com, win.allocations, env
/// - 失敗: 変えうる win.dsound, win.allocations, env — オブジェクトを外した後で区画を空ける途中で止まる
fn remove_object(win: &mut Windows, env: &mut Env<'_>, this: u32) -> Result<(), End> {
    if matches!(win.dsound.objects.get(&this).map(|obj| &obj.kind), Some(Kind::Buffer(_))) {
        super::playback::advance(win, env, this)?;
    }
    let object = win.dsound.objects.remove(&this).ok_or(state("外す DirectSound のオブジェクトが無い"))?;
    if let Kind::Buffer(mut buffer) = object.kind {
        super::playback::close(&mut buffer, env, this);
        if let Some((_, wake)) = buffer.notify_service {
            env.kernel.signal(win.process, wake, kome::SignalOp::Set(1))?;
        }
        // DuplicateSoundBuffer が共有する PCM は最後のバッファで返す。
        if let Some((base, _)) = buffer.memory
            && !win.dsound.objects.values().any(|other| matches!(&other.kind, Kind::Buffer(b) if b.memory == buffer.memory))
        {
            win.release(env, Va::new(base))?;
        }
    }
    win.com_free(env, this)?;
    Ok(())
}

/// 参照を一つ手放す。0 になればオブジェクトと区画を外す。手放した後の数を返す。
///
/// Notify が生きているバッファは、見せる参照が 0 でも Notify のために残る。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: 参照を一つ減らし、0 でも Notify に支えられたバッファでなければオブジェクトを忘れて区画を空ける。減らした後の数を返す
/// - 変える: win.dsound, win.com, win.allocations, env
/// - 失敗: 変えうる win.dsound, win.allocations, env — オブジェクトを外した後で区画を空ける途中で止まる
pub(super) fn ddrop(win: &mut Windows, env: &mut Env<'_>, api: &'static str, this: u32) -> Result<u32, End> {
    let object = win.dsound.objects.get_mut(&this).ok_or(unsupported(api, "DirectSound のオブジェクトでないポインタ"))?;
    object.refs = object.refs.saturating_sub(1);
    let refs = object.refs;
    if refs != 0 {
        return Ok(refs);
    }
    if matches!(&object.kind, Kind::Buffer(buffer) if buffer.notify_hold) {
        return Ok(refs);
    }
    let mut destroy_owner = None;
    if let Kind::Notify { buffer } = &object.kind {
        let owner = *buffer;
        if let Some(owner_object) = win.dsound.objects.get_mut(&owner)
            && let Kind::Buffer(owner_buffer) = &mut owner_object.kind
        {
            if owner_buffer.notify_object == Some(this) {
                owner_buffer.notify_object = None;
            }
            owner_buffer.notify_hold = false;
            if owner_object.refs == 0 {
                destroy_owner = Some(owner);
            }
        }
    }
    remove_object(win, env, this)?;
    if let Some(owner) = destroy_owner {
        remove_object(win, env, owner)?;
    }
    Ok(refs)
}

/// DirectSoundCreate — 規定の装置の IDirectSound を作る。
///
/// 実機: 出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION。二度作ると別の
/// オブジェクト (dsound.golden の same-object=0)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 規定でない装置の GUID、作れない COM の区画、書けない出力先なら `End`
/// - 後: 出力先 NULL なら E_INVALIDARG、集約なら CLASS_E_NOAGGREGATION。そうでなければ新しい IDirectSound を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 区画を作るか書く途中で止まる
fn direct_sound_create(win: &mut Windows, env: &mut Env<'_>, _: At, [guid, out, outer]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "DirectSoundCreate";
    if guid != 0 {
        return Err(unsupported(API, "規定でない装置の GUID"));
    }
    if outer != 0 {
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let addr = dnew_object(win, env, &super::vtables::IDIRECTSOUND, Kind::Device(Device { coop_level: 0, coop_hwnd: 0 }))?;
    if !dwrite(win, env, API, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DS_OK))
}

/// DirectSoundEnumerateA — 規定の装置一つだけを知らせる。
///
/// 列挙する一つの音の出力装置。
#[derive(Debug)]
struct EnumDevice {
    /// 装置の GUID。既定の装置では NULL。
    guid: Option<[u8; 16]>,
    /// 説明 (cp932)。終端の 0 は呼ぶときに足す。
    desc: &'static [u8],
    /// モジュールの名 (実機は endpoint の GUID)。終端の 0 は呼ぶときに足す。
    module: &'static [u8],
}

/// このマシンの実機が列挙する装置 (dsound.golden の enumcb-*)。
const ENUM_DEVICES: [EnumDevice; 5] = [
    EnumDevice { guid: None, desc: b"\x83\x76\x83\x89\x83\x43\x83\x7d\x83\x8a\x20\x83\x54\x83\x45\x83\x93\x83\x68\x20\x83\x68\x83\x89\x83\x43\x83\x6f\x81\x5b", module: b"" },
    EnumDevice { guid: Some(guid(0x2571_fc66, 0x5cb5, 0x4d97, [0xa4, 0x3c, 0xd0, 0x76, 0x01, 0xd2, 0x07, 0xb6])), desc: b"\x6d\x61\x69\x6e\x20\x28\x4e\x56\x49\x44\x49\x41\x20\x48\x69\x67\x68\x20\x44\x65\x66\x69\x6e\x69\x74\x69\x6f\x6e\x20\x41\x75\x64\x69\x6f\x29", module: b"\x7b\x30\x2e\x30\x2e\x30\x2e\x30\x30\x30\x30\x30\x30\x30\x30\x7d\x2e\x7b\x32\x35\x37\x31\x66\x63\x36\x36\x2d\x35\x63\x62\x35\x2d\x34\x64\x39\x37\x2d\x61\x34\x33\x63\x2d\x64\x30\x37\x36\x30\x31\x64\x32\x30\x37\x62\x36\x7d" },
    EnumDevice { guid: Some(guid(0x4f03_083e, 0xa3c1, 0x4a9f, [0x80, 0xe4, 0x36, 0x4a, 0x21, 0xcc, 0xb5, 0xcc])), desc: b"\x83\x58\x83\x73\x81\x5b\x83\x4a\x81\x5b\x20\x28\x53\x74\x65\x61\x6d\x20\x53\x74\x72\x65\x61\x6d\x69\x6e\x67\x20\x4d\x69\x63\x72\x6f\x70\x68\x6f\x6e\x65\x29", module: b"\x7b\x30\x2e\x30\x2e\x30\x2e\x30\x30\x30\x30\x30\x30\x30\x30\x7d\x2e\x7b\x34\x66\x30\x33\x30\x38\x33\x65\x2d\x61\x33\x63\x31\x2d\x34\x61\x39\x66\x2d\x38\x30\x65\x34\x2d\x33\x36\x34\x61\x32\x31\x63\x63\x62\x35\x63\x63\x7d" },
    EnumDevice { guid: Some(guid(0x5fb9_3532, 0xa765, 0x4cac, [0x9d, 0x14, 0x58, 0x65, 0x29, 0x1d, 0x8a, 0x10])), desc: b"\x83\x58\x83\x73\x81\x5b\x83\x4a\x81\x5b\x20\x28\x53\x74\x65\x61\x6d\x20\x53\x74\x72\x65\x61\x6d\x69\x6e\x67\x20\x53\x70\x65\x61\x6b\x65\x72\x73\x29", module: b"\x7b\x30\x2e\x30\x2e\x30\x2e\x30\x30\x30\x30\x30\x30\x30\x30\x7d\x2e\x7b\x35\x66\x62\x39\x33\x35\x33\x32\x2d\x61\x37\x36\x35\x2d\x34\x63\x61\x63\x2d\x39\x64\x31\x34\x2d\x35\x38\x36\x35\x32\x39\x31\x64\x38\x61\x31\x30\x7d" },
    EnumDevice { guid: Some(guid(0xe8b3_fafb, 0x42b4, 0x418f, [0xbe, 0x4a, 0x82, 0xda, 0x44, 0xd4, 0x8a, 0x1f])), desc: b"left speaker (NVIDIA High Definition Audio)", module: b"{0.0.0.00000000}.{e8b3fafb-42b4-418f-be4a-82da44d48a1f}" },
];

/// 終端の 0 を足したバイト列。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: `bytes` に 0 を足した列
fn nulstr(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out.push(0);
    out
}

/// `index` 番目の音の出力装置で列挙の呼び返しを呼ぶ。
///
/// # 契約
/// - 前: `index` は ENUM_DEVICES の範囲
/// - 拒む: `index` が範囲の外なら `End` (前を破ったときだけ)
/// - 後: GUID・説明・モジュール・ctx で呼び返しを呼び、続きは次の装置
/// - 変える: なし
/// - 失敗: 何も変えない
fn call_enumerate_device(target: u32, ctx: u32, index: usize) -> Result<Reply, End> {
    let device = ENUM_DEVICES.get(index).ok_or(crate::win::state("列挙の音の装置の番号"))?;
    let guid_arg = match device.guid {
        Some(bytes) => Arg::Block(bytes.to_vec()),
        None => Arg::Value(0),
    };
    let args = vec![guid_arg, Arg::Block(nulstr(device.desc)), Arg::Block(nulstr(device.module)), Arg::Value(ctx)];
    Ok(Reply::Call(Callback { target, args, then: Then::DsoundEnum { target, ctx, next: index.wrapping_add(1) } }))
}

/// DirectSoundEnumerateA — callback が NULL なら E_INVALIDARG。さもなければ実機の装置を順に返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 列挙の表が壊れていれば `End`
/// - 後: callback が NULL なら E_INVALIDARG。最初の装置で呼び返しを呼ぶ @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn direct_sound_enumerate_a(_win: &mut Windows, _env: &mut Env<'_>, _: At, [callback, ctx]: [u32; 2]) -> Result<Reply, End> {
    if callback == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    call_enumerate_device(callback, ctx, 0)
}

/// 列挙の呼び返しが戻った後。0 ならそこで止め、0 でなければ次の装置。最後まで呼べば DS_OK。
///
/// # 契約
/// - 前: なし
/// - 拒む: `next` が表の外なら `End` (前を破ったときだけ)
/// - 後: 結果が 0 なら DS_OK、さもなければ次の装置を呼ぶか最後なら DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub fn enumerate_returned(_win: &mut Windows, _env: &mut Env<'_>, thread: ThreadId, target: u32, ctx: u32, next: usize, result: u32) -> Result<Reply, End> {
    let _ = thread;
    if result == 0 || next >= ENUM_DEVICES.len() {
        return Ok(Reply::Return(DS_OK));
    }
    call_enumerate_device(target, ctx, next)
}

/// QueryInterface — 実機の行列 (dsound.golden):
/// - 装置に IID_IDirectSound は同じポインタ、IID_IUnknown は**別のポインタ** (qi-unk-same=0)
/// - 他は全て E_NOINTERFACE
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでない、読めない IID、書けない出力先、作れない IUnknown なら `End`
/// - 後: 実機の行列どおり IID_IDirectSound は本体、IID_IUnknown は別の facade、他は NULL と E_NOINTERFACE @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 参照を増やすか facade を作るか書く途中で止まる
pub(super) fn query_interface(win: &mut Windows, env: &mut Env<'_>, at: At, [this, iid, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectSound::QueryInterface";
    let wanted = match dread(win, env, at, API, iid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    match dobject(win, API, this)? {
        Kind::Device(_) => {
            if wanted == IID_IDIRECTSOUND {
                dretain(win, API, this)?;
                if !dwrite(win, env, API, out, &this.to_le_bytes())? {
                    return Ok(Reply::Return(E_INVALIDARG));
                }
                Ok(Reply::Return(DS_OK))
            } else if wanted == IID_IUNKNOWN {
                let addr = dnew_object(win, env, &super::vtables::IDIRECTSOUND_UNKNOWN, Kind::DeviceUnknown { device: this })?;
                if !dwrite(win, env, API, out, &addr.to_le_bytes())? {
                    return Ok(Reply::Return(E_INVALIDARG));
                }
                Ok(Reply::Return(DS_OK))
            } else {
                if !dwrite(win, env, API, out, &0u32.to_le_bytes())? {
                    return Ok(Reply::Return(E_INVALIDARG));
                }
                Ok(Reply::Return(E_NOINTERFACE))
            }
        }
        Kind::DeviceUnknown { device } => {
            let device = *device;
            if wanted == IID_IUNKNOWN {
                dretain(win, API, this)?;
                if !dwrite(win, env, API, out, &this.to_le_bytes())? {
                    return Ok(Reply::Return(E_INVALIDARG));
                }
                Ok(Reply::Return(DS_OK))
            } else if wanted == IID_IDIRECTSOUND {
                dretain(win, API, device)?;
                if !dwrite(win, env, API, out, &device.to_le_bytes())? {
                    return Ok(Reply::Return(E_INVALIDARG));
                }
                Ok(Reply::Return(DS_OK))
            } else {
                if !dwrite(win, env, API, out, &0u32.to_le_bytes())? {
                    return Ok(Reply::Return(E_INVALIDARG));
                }
                Ok(Reply::Return(E_NOINTERFACE))
            }
        }
        Kind::Buffer(_) | Kind::BufferUnknown { .. } => super::buffer::query_interface_buffer(win, env, at, this, iid, out),
        Kind::Notify { .. } | Kind::NotifyUnknown { .. } => super::notify::query_interface_notify(win, env, at, this, iid, out),
    }
}

/// AddRef — 参照を一つ増やして増やした後の数を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでないか参照があふれるなら `End`
/// - 後: 参照を一つ増やして増やした後の数を返す
/// - 変える: win
/// - 失敗: 何も変えない
pub(super) fn add_ref(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    Ok(Reply::Return(dretain(win, "IDirectSound::AddRef", this)?))
}

/// Release — 参照を一つ手放して手放した後の数を返す。0 ならオブジェクトを外す。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 ならオブジェクトと区画を外す @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — オブジェクトを外した後で区画を空ける途中で止まる
pub(super) fn release(win: &mut Windows, env: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    Ok(Reply::Return(ddrop(win, env, "IDirectSound::Release", this)?))
}

/// SetCooperativeLevel — 実機: NULL の窓は E_INVALIDARG、レベル 1-4 は DS_OK で覚える、
/// 他は E_INVALIDARG。据え直せる (dsound.golden の coop-back-2)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置でないオブジェクトなら `End`
/// - 後: NULL の窓かレベル 1-4 の外なら E_INVALIDARG。1-4 は覚えて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
pub(super) fn set_cooperative_level(win: &mut Windows, env: &mut Env<'_>, at: At, [this, hwnd, level]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectSound::SetCooperativeLevel";
    let _ = env;
    if hwnd == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !(1..=4).contains(&level) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let target = resolve_device(win, API, this)?;
    let Kind::Device(device) = dobject_mut(win, API, target)? else { return Err(unsupported(API, "装置でないオブジェクトの協調レベル")) };
    device.coop_level = level;
    device.coop_hwnd = hwnd;
    Ok(Reply::Return(DS_OK))
}

/// GetCaps — 実機: size 0x60・flags 0xf1f・最小 100・最大 200000 (dsound.golden)。
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでない、読めない大きさ、DSCAPS より小さい構造、書けない出力先なら `End`
/// - 後: 実機の装置の能力 (size 0x60・flags 0xf1f・100 から 200000) を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むか書く途中で止まる
pub(super) fn get_caps(win: &mut Windows, env: &mut Env<'_>, at: At, [this, caps]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectSound::GetCaps";
    resolve_device(win, API, this)?;
    let size_bytes = match dread(win, env, at, API, caps, 4)? {
        Ok(size_bytes) => size_bytes,
        Err(reply) => return Ok(reply),
    };
    let size = u32_at(&size_bytes, 0);
    if usize::try_from(size).map(|s| s < 0x60).unwrap_or(true) {
        return Err(unsupported(API, "DSCAPS より小さい大きさ"));
    }
    let mut bytes = Vec::with_capacity(0x60);
    for value in [0x60u32, 0xf1f, 100, 200000] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.resize(0x60, 0);
    if !dwrite(win, env, API, caps, &bytes)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DS_OK))
}

/// # 契約
/// - 前: 一次バッファだけがメモリを持たない
/// - 後: 新規作成・複製ともに、再生と通知を持たない先頭位置のバッファ
fn new_buffer(flags: u32, bytes: u32, format: (u32, u16, u16, u16), memory: Option<(u32, u32)>) -> Buffer {
    let (rate, channels, bits, align) = format;
    Buffer {
        primary: memory.is_none(),
        flags,
        bytes,
        rate,
        channels,
        bits,
        align,
        memory,
        volume: 0,
        pan: 0,
        freq: 0,
        playing: None,
        output: None,
        pos: 0,
        notifications: Vec::new(),
        notify_cursor: 0,
        notify_total: 0,
        notify_scan_time: Instant::from_nanos(0),
        notify_was_playing: false,
        notify_looping: false,
        notify_object: None,
        notify_hold: false,
        notify_service: None,
    }
}

/// CreateSoundBuffer — 実機の行列 (dsound.golden):
/// - 一次: flags PRIMARY(1)・bytes 0・形式 NULL でだけ作れる。形式や大きさや制御を足すと E_INVALIDARG
/// - 二次: 形式が要る・大きさ 0 は E_INVALIDARG・制御のフラグは通る
/// - 協調レベルを据えなくても作れる (csb-nocoop)
///
/// # 契約
/// - 前: なし
/// - 拒む: DirectSound のオブジェクトでない、読めない記述か形式、PCM でない形式、大きすぎるバッファ、書けない出力先なら `End`
/// - 後: 実機の行列どおり一次・二次バッファを作る。不正な組合せは出力に NULL を書いて E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — メモリやオブジェクトを作るか書く途中で止まる
pub(super) fn create_sound_buffer(win: &mut Windows, env: &mut Env<'_>, at: At, [this, desc, out, outer]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirectSound::CreateSoundBuffer";
    resolve_device(win, API, this)?;
    if outer != 0 {
        return Ok(Reply::Return(CLASS_E_NOAGGREGATION));
    }
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let head = match dread(win, env, at, API, desc, 0x14)? {
        Ok(head) => head,
        Err(reply) => return Ok(reply),
    };
    let size = u32_at(&head, 0);
    if size != 0x14 {
        return Err(unsupported(API, "0x14 でない DSBUFFERDESC の大きさ"));
    }
    let flags = u32_at(&head, 4);
    let bytes = u32_at(&head, 8);
    let wfx = u32_at(&head, 16);
    let primary = flags & 1 != 0;
    let invalid = if primary {
        wfx != 0 || bytes != 0 || flags != 1
    } else {
        wfx == 0 || bytes == 0
    };
    if invalid {
        if !dwrite(win, env, API, out, &0u32.to_le_bytes())? {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let (rate, channels, bits, align) = if primary {
        (0, 0, 0, 0)
    } else {
        let format = match dread(win, env, at, API, wfx, 18)? {
            Ok(format) => format,
            Err(reply) => return Ok(reply),
        };
        let tag = u16_at(&format, 0);
        if tag != 1 {
            return Err(unsupported(API, "PCM でない形式"));
        }
        let channels = u16_at(&format, 2);
        let rate = u32_at(&format, 4);
        let align = u16_at(&format, 12);
        let bits = u16_at(&format, 14);
        (rate, channels, bits, align)
    };
    // データの確保 — 一次バッファは持たない
    let memory = if primary {
        None
    } else {
        let reserved = align_up(bytes, PAGE).ok_or(unsupported(API, "大きすぎる音のバッファ"))?;
        let base = win.allocate(env, reserved, crate::win::vm::Origin::SoundBuffer)?.map_err(End::Limit)?;
        Some((base.get(), bytes))
    };
    let buffer = new_buffer(flags, bytes, (rate, channels, bits, align), memory);
    let addr = dnew_object(win, env, &super::vtables::IDIRECTSOUNDBUFFER, Kind::Buffer(buffer))?;
    if !dwrite(win, env, API, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DS_OK))
}


/// Compact — 実機は何もせず DS_OK (dsound.golden の compact)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置でなければ `End`
/// - 後: DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn compact(win: &mut Windows, _: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    resolve_device(win, "IDirectSound::Compact", this)?;
    Ok(Reply::Return(DS_OK))
}

/// Initialize — 既に初期化された装置では DSERR_ALREADYINITIALIZED。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置でなければ `End`
/// - 後: 作成済みの装置なので DSERR_ALREADYINITIALIZED @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn initialize(win: &mut Windows, _: &mut Env<'_>, _: At, [this, _guid]: [u32; 2]) -> Result<Reply, End> {
    resolve_device(win, "IDirectSound::Initialize", this)?;
    Ok(Reply::Return(DSERR_ALREADYINITIALIZED))
}

/// GetSpeakerConfig — 実機のこの環境の値 0x00140004。SetSpeakerConfig で変わらない。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置でない、出力が NULL、書けない出力先なら `End` または E_INVALIDARG
/// - 後: 0x00140004 を書いて DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_speaker_config(win: &mut Windows, env: &mut Env<'_>, _: At, [this, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirectSound::GetSpeakerConfig";
    resolve_device(win, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if !dwrite(win, env, API, out, &SPEAKER_CONFIG.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DS_OK))
}

/// SetSpeakerConfig — 実機: 0 は DS_OK だが値は変わらず、0xffffffff は E_INVALIDARG。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置でなければ `End`
/// - 後: 0 なら DS_OK (値は変えない)、0xffffffff なら E_INVALIDARG @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn set_speaker_config(win: &mut Windows, _: &mut Env<'_>, _: At, [this, value]: [u32; 2]) -> Result<Reply, End> {
    resolve_device(win, "IDirectSound::SetSpeakerConfig", this)?;
    Ok(Reply::Return(if value == 0 { DS_OK } else { E_INVALIDARG }))
}

/// DuplicateSoundBuffer — 実機: 二次バッファを別のオブジェクトとして複写する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置・バッファでない、読めない/書けない出力先なら `End`
/// - 後: NULL のバッファは出力 NULL と E_INVALIDARG。バッファは別ポインタに複写して DS_OK @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — オブジェクトを作るか書く途中で止まる
pub(super) fn duplicate_sound_buffer(win: &mut Windows, env: &mut Env<'_>, _: At, [this, buf, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirectSound::DuplicateSoundBuffer";
    resolve_device(win, API, this)?;
    if out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if buf == 0 {
        if !dwrite(win, env, API, out, &0u32.to_le_bytes())? {
            return Ok(Reply::Return(E_INVALIDARG));
        }
        return Ok(Reply::Return(E_INVALIDARG));
    }
    // 実機は登録の無いバッファの引数を E_INVALIDARG で graceful に失敗させる (COM の引数の規則)。
    if win.dsound.objects.get(&buf).is_none() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let target = resolve_buffer(win, API, buf)?;
    let Kind::Buffer(buffer) = dobject(win, API, target)? else { return Err(unsupported(API, "バッファでないオブジェクトの複写")) };
    // PCM のみ共有し、複製に元の通知先・再生位置・出力を継承させない。
    let format = (buffer.rate, buffer.channels, buffer.bits, buffer.align);
    let copied = Buffer {
        volume: buffer.volume,
        pan: buffer.pan,
        freq: buffer.freq,
        ..new_buffer(buffer.flags, buffer.bytes, format, buffer.memory)
    };
    let addr = dnew_object(win, env, &super::vtables::IDIRECTSOUNDBUFFER, Kind::Buffer(copied))?;
    if !dwrite(win, env, API, out, &addr.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DS_OK))
}
