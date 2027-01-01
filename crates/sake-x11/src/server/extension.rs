//! 拡張。持つのは、長い要求を送れるようにする BIG-REQUESTS だけ。

use super::{Client, Code, Fail, Server};
use crate::wire::Fields;

/// BIG-REQUESTS の要求の番号。
pub(super) const BIG_REQUESTS: u8 = 133;
/// 長い要求の大きさの上限 (4 バイト単位、Xorg の `maxBigRequestSize`)。
pub(super) const LONGEST: u32 = 4_194_303;

impl Server {
    pub(super) fn query_extension(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let length = usize::from(fields.u16()?);
        fields.skip(2)?;
        let start = fields.clone().bytes(length)?.to_vec();
        fields.skip(length)?;
        fields.end()?;
        // 有るか・要求の番号・始めの出来事と誤りの番号。
        let found: [u8; 4] = if start == b"BIG-REQUESTS" { [1, BIG_REQUESTS, 0, 0] } else { [0; 4] };
        self.reply(client, 0, |out| out.raw(&found));
        Ok(())
    }

    pub(super) fn list_extensions(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        // 名前は長さの 1 バイトに続けて並ぶ。
        self.reply(client, 1, |out| out.zeros(24).u8(12).raw(b"BIG-REQUESTS").zeros(3));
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
