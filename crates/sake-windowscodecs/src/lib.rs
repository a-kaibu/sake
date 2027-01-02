//! WIC (Windows Imaging Component): windowscodecs.dll。
//!
//! 工場 ([`factory`])・パレット ([`palette`])・ビットマップと据え付け ([`bitmap`])・画素の形式の変換 ([`converter`])・切り抜きと
//! 向きの変換 ([`transform`])・絵のファイルのデコーダー ([`decoder`])。作るのは ole32 の `CoCreateInstance` で、画素の計算は sake-image が持つ。返す値は Windows 実機の出力
//! (guest/wic*.golden) で確かめる。絵の源 (IWICBitmapSource) は互いを指し、画素は CopyPixels のときに源をたどって読む ([`source`])。

#[cfg(flux)]
extern crate flux_core;

pub mod bitmap;
pub mod cases;
pub mod color;
pub mod converter;
pub mod decoder;
pub mod encoder;
pub mod factory;
mod file;
pub mod flat;
mod flow;
mod foreign;
use sake_winapi::guest::Guest;
use sake_winapi::word::Word;
use sake_windowscodecs_core::format;
mod loads;
pub mod frame;
pub mod info;
pub mod names;
pub mod palette;
mod needs;
mod objects;
pub mod proxies;
pub mod reader;
mod hresult;
mod incoming;
pub mod scaler;
mod source;
pub mod shorts;
pub mod stream;
pub mod transform;
mod disk;

use sake_save::Save;
use sake_windowscodecs_core::incoming::sniffing::Sniffing;
use sake_windowscodecs_core::listed::Listed;
use sake_ordered::BTreeMap;

use kome::IoId;

use sake::end::End;
use sake::win::companions::Deed;
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::leaf::{Aggregation, Class, Continues, Hooks, Maker, Reads, enter};
use sake::win::ole32::com::{Counted, guid};
use sake::win::ole32::shared::SharedObjects;
use sake::win::{Reply, state};

/// windowscodecs.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Windowscodecs {
    /// 作った物。
    objects: SharedObjects<objects::Face, objects::Object>,
    /// 流れ (番号から)。参照の数は、流れを持つ IWICStream とデコーダーの数。
    flows: Counted<flow::Flow>,
    /// 次の流れの番号。
    next_flow: u32,
    /// ファイルの流れの中身 (流れの番号から)。
    held: BTreeMap<u32, flow::Held>,
    /// 読んでいるファイル (要求から)。
    reads: BTreeMap<IoId, file::Purpose>,
    /// 書くだけのファイルの流れのファイル (流れの番号から)。
    outputs: BTreeMap<u32, sake::svc::files::FileKey>,
    /// 書き終えるのを待つ呼び出し (要求から)。
    writes: BTreeMap<IoId, disk::Writing>,
    /// これまでに探したデコーダー。
    sought: decoder::Sought,
    /// メタデータの塊を読むか、塊の名前を探したことがあるか (windowscodecs が降りても忘れない)。初めては最後のエラーを 0 にする。
    stirred: bool,
    /// 初めて使うときに読み込むものを、もう使ったか。
    once: loads::Once,
    /// COM を初期化してから、覚え書きの塊のどのクラスを作ったか。
    readers: loads::Readers,
    /// 次のデコーダーの、読み終えた所を表す番号。
    next_reader: u32,
    /// PNG の画素を広げる置き場の数。
    rooms: decoder::Rooms,
    /// 作った画素の形式の情報 (GUID から)。参照を一つずつ持ち続ける。
    infos: BTreeMap<[u8; 16], u32>,
    /// 部品の表のどこまでを読んだか。初めて読む呼び出しは最後のエラーを 0 にする。
    listed: Listed,
    /// WICCreateImagingFactory_Proxy で工場を作ったことがあるか。あれば、WICConvertBitmapSource はいつも最後のエラーを 0 にする。
    greeted: bool,
    /// ゲームの流れの名乗りを読む大きさを決める、これまで。
    sniffing: Sniffing,
    /// エンコーダーで初めて使うときに最後のエラーを変えるものを、もう使ったか。
    noticed: sake_windowscodecs_core::encoder::calls::Noticed,
}

sake::win::leaf::leaf!(Windowscodecs, Windowscodecs, continues Next, reads READS, interfaces &objects::INTERFACES, classes &CLASSES, hooks Hooks { apartments_ended: Some(loads::apartments_ended), ..Hooks::NONE });

/// ファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| {
        let mut ctx: Ctx<'_, '_, Windowscodecs> = enter(loans, process, at)?;
        if ctx.dll().writes.contains_key(&finished.io) {
            return disk::settled(&mut ctx, finished);
        }
        file::read_through(&mut ctx, finished)
    },
    resumed: Some(disk::resumed),
    forget: |loans, win, io| {
        let (codecs, _, _) = Windowscodecs::lend(loans, win.process()).ok_or(state("windowscodecs の状態"))?;
        codecs.reads.remove(&io);
        codecs.writes.remove(&io);
        Ok(())
    },
};

/// CLSID_WICImagingFactory1 {CACAF262-9370-4615-A13B-9F5539DA4C0A}。
const CLSID_IMAGING_FACTORY1: [u8; 16] = guid(0xCACAF262_9370_4615_A13B_9F5539DA4C0A);
/// CLSID_WICImagingFactory2 {317D06E8-5F24-433D-BDF7-79CE68D8ABC2}。
const CLSID_IMAGING_FACTORY2: [u8; 16] = guid(0x317D06E8_5F24_433D_BDF7_79CE68D8ABC2);

/// CoCreateInstance で作れるクラス。
static CLASSES: [Class; 1] = [Class {
    ids: &[CLSID_IMAGING_FACTORY1, CLSID_IMAGING_FACTORY2],
    deed: Deed::ImagingClass,
    aggregation: Aggregation::Ignored,
    make: Maker(|loans, process, at, api, iid| factory::activate(&mut enter(loans, process, at)?, api, iid)),
}];

/// 呼んだ手続きが戻った後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// ゲストの作った源の方法。
    Source(foreign::Step),
    /// ゲームの流れの方法。作り途中のデコーダー。
    Opening(sake_windowscodecs_core::incoming::creating::Next),
    /// ゲームの流れの方法。写し途中の状態。
    Copying(sake_windowscodecs_core::incoming::copying::Next),
}

impl Continues for Windowscodecs {
    fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Next::Source(step) => match foreign::returned(ctx, step, result, contents) {
                Ok(reply) | Err(objects::Halt::Answer(reply)) => Ok(reply),
                Err(objects::Halt::End(end)) => Err(end),
            },
            Next::Opening(next) => match incoming::returned(ctx, next, result, contents) {
                Ok(reply) | Err(objects::Halt::Answer(reply)) => Ok(reply),
                Err(objects::Halt::End(end)) => Err(end),
            },
            Next::Copying(next) => match incoming::copy::returned(ctx, next, result, contents) {
                Ok(reply) | Err(objects::Halt::Answer(reply)) => Ok(reply),
                Err(objects::Halt::End(end)) => Err(end),
            },
        }
    }
}

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[&flat::APIS, &proxies::APIS, &shorts::APIS];

impl sake::win::ctx::SetsLastError for Windowscodecs {}

/// WIC の状態と、呼んだプログラムのメモリと、番地の幅。
pub(crate) fn reached<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> (&'a mut Windowscodecs, Guest<'a>, Word) {
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    (windowscodecs, Guest::new(env, process), word)
}
