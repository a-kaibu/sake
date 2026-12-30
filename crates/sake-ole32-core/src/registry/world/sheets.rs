//! 模型の流れ。

use sake_ordered::BTreeMap;
use sake_winapi::guest::Va;

use crate::registry::{StreamAsk, StreamTold, Streams};

/// 一つの流れの中身と位置。
#[derive(Default)]
struct Sheet {
    bytes: Vec<u8>,
    at: usize,
}

/// 参照が一つずつの流れ。
#[derive(Default)]
pub(crate) struct Sheets {
    sheets: BTreeMap<u32, Sheet>,
    last: u32,
}

impl Streams for Sheets {
    fn owns(&self, stream: Va) -> bool {
        self.sheets.contains_key(&stream.get())
    }
}

impl Sheets {
    fn sheet(&mut self, stream: Va) -> &mut Sheet {
        self.sheets.get_mut(&stream.get()).unwrap()
    }

    /// 空の流れを作る。
    pub(crate) fn open(&mut self) -> Va {
        self.last = self.last.checked_add(0x1000).unwrap();
        self.sheets.insert(self.last, Sheet::default());
        Va::new(self.last)
    }

    /// 流れの位置。放した流れは `None`。
    pub(crate) fn position(&self, stream: Va) -> Option<usize> {
        self.sheets.get(&stream.get()).map(|sheet| sheet.at)
    }

    /// 位置を始まりへ戻す。
    pub(crate) fn rewind(&mut self, stream: Va) {
        self.sheet(stream).at = 0;
    }

    /// 流れの中身。
    pub(crate) fn bytes(&mut self, stream: Va) -> Vec<u8> {
        self.sheet(stream).bytes.clone()
    }

    /// 流れの中身を `bytes` にし、位置を始まりにする。
    pub(crate) fn put(&mut self, stream: Va, bytes: Vec<u8>) {
        *self.sheet(stream) = Sheet { bytes, at: 0 };
    }

    /// 流れへの頼みを済ませる。
    pub(super) fn serve(&mut self, ask: StreamAsk) -> StreamTold {
        match ask {
            StreamAsk::Open => return StreamTold::Opened(self.open()),
            StreamAsk::Write { stream, bytes } => {
                let sheet = self.sheet(stream);
                sheet.bytes.truncate(sheet.at);
                sheet.bytes.extend(bytes);
                sheet.at = sheet.bytes.len();
            }
            StreamAsk::Read { stream, count } => {
                let sheet = self.sheet(stream);
                let bytes: Vec<u8> = sheet.bytes.iter().skip(sheet.at).take(usize::try_from(count).unwrap()).copied().collect();
                sheet.at = sheet.at.checked_add(bytes.len()).unwrap();
                return StreamTold::Read(bytes);
            }
            StreamAsk::Rewind(stream) => self.rewind(stream),
            StreamAsk::Release(stream) => {
                self.sheets.remove(&stream.get()).unwrap();
            }
        }
        StreamTold::Finished
    }
}
