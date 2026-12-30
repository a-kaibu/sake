//! shell32 の COM のオブジェクト (保管所と項目) に共通の処理。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, S_OK};
use sake_shell32_core::objects::{Alias, Objects};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 答えるインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    /// IUnknown (本来のインターフェイスと別のポインタ)。
    Unknown,
    /// 本来のインターフェイス。
    Main,
}

/// QueryInterface の呼び出し。
pub(super) struct Asked {
    /// 関数の名前。
    pub api: &'static str,
    /// 呼ばれたポインタ。
    pub this: u32,
    /// 問う IID の番地。
    pub iid: Va,
    /// 出力先。
    pub out: Va,
}

/// 一つの種類のオブジェクト。
pub(super) struct Class<T> {
    /// 表。
    pub table: fn(&Shell32) -> &Objects<T>,
    /// 書き換える表。
    pub table_mut: fn(&mut Shell32) -> &mut Objects<T>,
    /// IUnknown として渡すポインタの表。
    pub unknown: &'static Interface,
    /// 作っていないポインタを断る訳。
    pub missing: Shell32Case,
}

/// 書けなければ呼び出し元の access violation にして、`bytes` を `out` へ書く。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Va, &[u8], Reply) -> Result<Reply, End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Shell32>, out: Va, bytes: &[u8], reply: Reply) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, bytes)?, reply))
}

/// UTF-16 の `units` と終わりの 0 を持つ、CoTaskMemFree で返せる新しいブロック。
pub(super) fn text_block(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, units: &[u16]) -> Result<u32, End> {
    let bytes: Vec<u8> = units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
    let length = u32::try_from(bytes.len()).map_err(|_| unsupported(api, Shell32Case::HeapExhausted))?;
    let block = ctx.heap_alloc(length)?.ok_or(unsupported(api, Shell32Case::HeapExhausted))?;
    ctx.write_or_raise(Va::new(block), &bytes)?.map_err(|_| unsupported(api, Shell32Case::HeapExhausted))?;
    Ok(block)
}

impl<T> Class<T> {
    /// ポインタ `this` のオブジェクト。
    pub(super) fn object(&self, ctx: &Ctx<'_, '_, Shell32>, api: &'static str, this: u32) -> Result<u32, End> {
        (self.table)(ctx.dll()).object_of(this).ok_or(unsupported(api, self.missing))
    }

    /// オブジェクト `object` のインターフェイス `face` のポインタ。
    pub(super) fn pointer(&self, ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, object: u32, face: Face) -> Result<u32, End> {
        if face == Face::Main {
            return Ok(object);
        }
        if let Some(unknown) = (self.table)(ctx.dll()).unknown_of(object) {
            return Ok(unknown);
        }
        let unknown = ctx.com_object(self.unknown)?;
        (self.table_mut)(ctx.dll_mut()).name_unknown(Alias { object, pointer: unknown }).ok_or(unsupported(api, self.missing))?;
        Ok(unknown)
    }

    /// QueryInterface: IID を読み、`wanted` が答えるインターフェイスを返せば参照を一つ増やしてそのポインタと S_OK、返さなければ
    /// NULL と E_NOINTERFACE を書く。
    pub(super) fn query(&self, ctx: &mut Ctx<'_, '_, Shell32>, asked: Asked, wanted: fn([u8; 16]) -> Result<Option<Face>, Shell32Case>) -> Result<Reply, End> {
        let Asked { api, this, iid, out } = asked;
        let object = self.object(ctx, api, this)?;
        let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
            Ok(iid) => iid,
            Err(reply) => return Ok(reply),
        };
        let (address, result) = match wanted(iid).map_err(|case| unsupported(api, case))? {
            Some(face) => {
                self.add_reference(ctx, api, object)?;
                (self.pointer(ctx, api, object, face)?, S_OK)
            }
            None => (0, E_NOINTERFACE),
        };
        put(ctx, out, &address.to_le_bytes(), Reply::Return(result))
    }

    /// AddRef: 増やした後の数。
    pub(super) fn add_reference(&self, ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, object: u32) -> Result<u32, End> {
        (self.table_mut)(ctx.dll_mut()).add_reference(object).ok_or(unsupported(api, self.missing))
    }

    /// Release: 残りの数。0 なら区画を空ける。
    pub(super) fn release(&self, ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, object: u32) -> Result<u32, End> {
        let (left, freed) = (self.table_mut)(ctx.dll_mut()).release(object).ok_or(unsupported(api, self.missing))?;
        for pointer in freed {
            ctx.free_com_object(pointer)?;
        }
        Ok(left)
    }
}
