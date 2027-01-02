//! 拡張の有無を答える。持つのは BIG-REQUESTS・Generic Event Extension・XInputExtension・XKEYBOARD。

use super::{Client, Code, Fail, Server};
use crate::server::xinput::XINPUT;
use crate::server::xkb::{self, XKEYBOARD};
use crate::wire::Fields;

/// XInput の出来事の一番小さい番号。
pub(super) const XINPUT_EVENT: u8 = 66;

/// Generic Event Extension の要求の番号。
pub(super) const GENERIC_EVENT: u8 = 128;

/// BIG-REQUESTS の要求の番号。
pub(super) const BIG_REQUESTS: u8 = 133;
/// 持つ拡張と、`QueryExtension` の答える欄 (有るか・要求の番号・始めの出来事と誤りの番号)。
const EXTENSIONS: [(&[u8], [u8; 4]); 4] = [
    (b"BIG-REQUESTS", [1, BIG_REQUESTS, 0, 0]),
    (b"Generic Event Extension", [1, GENERIC_EVENT, 0, 0]),
    (b"XInputExtension", [1, XINPUT, XINPUT_EVENT, 129]),
    (b"XKEYBOARD", [1, XKEYBOARD, xkb::EVENT, 137]),
];
/// 長い要求の大きさの上限 (4 バイト単位、Xorg の `maxBigRequestSize`)。
pub(super) const LONGEST: u32 = 4_194_303;

impl Server {
    pub(super) fn query_extension(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let length = usize::from(fields.u16()?);
        fields.skip(2)?;
        let start = fields.clone().bytes(length)?.to_vec();
        fields.skip(length)?;
        fields.end()?;
        let found = EXTENSIONS.iter().find(|(name, _)| *name == start).map_or([0; 4], |&(_, found)| found);
        self.reply(client, 0, |out| out.raw(&found));
        Ok(())
    }

    pub(super) fn list_extensions(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        // 名前は長さの 1 バイトに続けて並ぶ。
        let names: Vec<u8> = EXTENSIONS.iter().flat_map(|(name, _)| std::iter::once(sake_num::Clamped::clamped(name.len())).chain(name.iter().copied())).collect();
        let count = sake_num::Clamped::clamped(EXTENSIONS.len());
        self.reply(client, count, |out| out.zeros(24).padded(&names));
        Ok(())
    }

    /// Generic Event Extension の要求。0 番 (`QueryVersion`) は 1.0。
    pub(super) fn generic_event(&mut self, client: Client, minor: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        if minor != 0 {
            return Err(Fail::Error(Code::Request, 0));
        }
        fields.u16()?;
        fields.u16()?;
        fields.done()?;
        self.reply(client, 0, |out| out.u16(1).u16(0));
        Ok(())
    }

    /// BIG-REQUESTS の要求。0 番 (Enable) の後は、長さの欄が 0 の要求の次の 4 バイトを長さと読む。
    pub(super) fn big_requests(&mut self, client: Client, minor: u8, fields: &Fields<'_>) -> Result<(), Fail> {
        if minor != 0 {
            return Err(Fail::Error(Code::Request, 0));
        }
        fields.done()?;
        if let Some(connection) = self.clients.get_mut(&client) {
            connection.long_requests = true;
        }
        self.reply(client, 0, |out| out.u32(LONGEST));
        Ok(())
    }
}
