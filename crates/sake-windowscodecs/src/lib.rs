//! WIC (Windows Imaging Component): windowscodecs.dll。
//!
//! 工場 ([`factory`])・パレット ([`palette`])・ビットマップと据え付け ([`bitmap`])・画素の形式の変換 ([`converter`])・切り抜きと
//! 向きの変換 ([`transform`])・絵のファイルのデコーダー ([`decoder`])。作るのは ole32 の `CoCreateInstance` で、画素の計算は sake-image が持つ。返す値は Windows 実機の出力
//! (guest/wic*.golden) で確かめる。絵の源 (IWICBitmapSource) は互いを指し、画素は CopyPixels のときに源をたどって読む ([`source`])。

#[cfg(flux)]
extern crate flux_core;

pub mod bitmap;
pub mod cases;
pub mod converter;
pub mod decoder;
pub mod factory;
mod file;
pub mod flat;
mod flow;
mod format;
mod loads;
pub mod frame;
pub mod info;
pub mod names;
pub mod palette;
mod needs;
mod objects;
pub mod proxies;
pub mod reader;
mod rules;
pub mod scaler;
mod source;
pub mod shorts;
pub mod stream;
pub mod transform;

use std::collections::BTreeMap;

use kome::IoId;

use sake::end::End;
use sake::win::companions::Deed;
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::leaf::{Aggregation, Class, Continues, Hooks, Maker, Nexts, Reads, enter};
use sake::win::ole32::com::{Counted, guid};
use sake::win::ole32::shared::SharedObjects;
use sake::win::{Reply, state};

/// windowscodecs.dll の状態。
#[derive(Debug, Default)]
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
    reads: BTreeMap<IoId, file::Reading>,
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
    /// メソッドが戻るのを待つ続き。
    nexts: Nexts<proxies::Counting>,
}

/// 読んだ部品の表。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Listed {
    /// まだ読んでいない。
    #[default]
    Nothing,
    /// CanConvert が、知っている形式の間の変換器を探した。
    Converters,
    /// 知らない形式を探して、全てを読んだ。
    Everything,
}

sake::win::leaf::leaf!(Windowscodecs, Windowscodecs, reads READS, classes &CLASSES, hooks Hooks { apartments_ended: Some(loads::apartments_ended), ..Hooks::NONE });

/// ファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| file::read_through(&mut enter(loans, process, at)?, finished),
    forget: |loans, process, io| {
        let (codecs, _) = Windowscodecs::lend(loans, process).ok_or(state("windowscodecs の状態"))?;
        codecs.reads.remove(&io);
        Ok(())
    },
};

/// CLSID_WICImagingFactory1 {CACAF262-9370-4615-A13B-9F5539DA4C0A}。
const CLSID_IMAGING_FACTORY1: [u8; 16] = guid(0xCACA_F262, 0x9370, 0x4615, [0xA1, 0x3B, 0x9F, 0x55, 0x39, 0xDA, 0x4C, 0x0A]);
/// CLSID_WICImagingFactory2 {317D06E8-5F24-433D-BDF7-79CE68D8ABC2}。
const CLSID_IMAGING_FACTORY2: [u8; 16] = guid(0x317D_06E8, 0x5F24, 0x433D, [0xBD, 0xF7, 0x79, 0xCE, 0x68, 0xD8, 0xAB, 0xC2]);

/// CoCreateInstance で作れるクラス。
static CLASSES: [Class; 1] = [Class {
    ids: &[CLSID_IMAGING_FACTORY1, CLSID_IMAGING_FACTORY2],
    deed: Deed::ImagingClass,
    aggregation: Aggregation::Ignored,
    make: Maker(|loans, process, at, api, iid| factory::activate(&mut enter(loans, process, at)?, api, iid)),
}];

impl Continues for Windowscodecs {
    type Next = proxies::Counting;

    fn nexts(&mut self) -> &mut Nexts<proxies::Counting> {
        &mut self.nexts
    }

    fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, next: proxies::Counting, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        proxies::counted(ctx, next, result, contents)
    }
}

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 3] = [&flat::APIS, &proxies::APIS, &shorts::APIS];

impl sake::win::ctx::SetsLastError for Windowscodecs {}
