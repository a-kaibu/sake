//! 繰り返す recvmsg の一回。選んだバッファに、見出し・名前・補助の内容・本体を置く。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Framing, HEADER_BYTES, Received};

use super::{Arrived, CONTROL_TRUNCATED, Header, TRUNCATED};
use crate::calls::files::failure;
use crate::calls::{Failure, Service};
use crate::errno::Errno;
use crate::input::Input;

/// 受ける先と場所の長さ。
#[derive(Clone, Copy, Debug)]
pub(in crate::calls) struct Framed {
    /// 受け付けで読んだ場所の長さ。
    pub(in crate::calls) framing: Framing,
    /// 選んだバッファの番地。
    pub(in crate::calls) buffer: u64,
    /// バッファの使う長さ。
    pub(in crate::calls) length: u32,
}

/// 一回の答え。
#[derive(Clone, Copy, Debug)]
pub(in crate::calls) struct Shot {
    /// 完了の答え (見出しと場所と本体の長さ)。
    pub(in crate::calls) result: u64,
    /// ソケットの受けが 0 以下を答えたので、繰り返しを終える。
    pub(in crate::calls) last: bool,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `framed` のバッファへ一回受ける。
    ///
    /// # 契約
    /// - 拒む: 見出しと場所が入らなければ EFAULT、ソケットの受けの理由、書けなければ EFAULT
    /// - 後: 見出しの後に名前と補助の内容と本体を置いた @test(uring::rings_choose_provided_buffers_like_linux)
    pub(in crate::calls) fn receive_framed(&mut self, fd: i32, Framed { framing, buffer, length }: Framed, flags: u32) -> Result<Shot, Failure> {
        let room = framing.payload(length)?;
        let kind = self.disk.files.socket_kind(fd).map_err(failure)?;
        let name = buffer.saturating_add(HEADER_BYTES.into());
        let control = name.saturating_add(framing.name().into());
        let header = Header {
            name: if framing.name() == 0 { 0 } else { name },
            name_length: framing.name(),
            pieces: vec![(buffer.saturating_add(framing.before_payload()), room.into())],
            control,
            control_length: framing.control(),
        };
        let Arrived { got, from, truncated, carried, returned } = self.receive_parts((fd, kind), &header, flags)?;
        let (control_used, cut) = self.hand_over(&header, carried, returned != 0)?;
        let told = if truncated { TRUNCATED } else { 0 } | if cut { CONTROL_TRUNCATED } else { 0 } | returned;
        let received = Received {
            name: u32::try_from(from.len()).map_err(|_| Errno::Invalid)?,
            control: u32::try_from(control_used).map_err(|_| Errno::Invalid)?,
            payload: u32::try_from(got).map_err(|_| Errno::Invalid)?,
            flags: told,
        };
        let most = usize::try_from(framing.name()).map_err(|_| Errno::Invalid)?;
        let shown = from.get(..from.len().min(most)).ok_or(Errno::BadAddress)?;
        for (at, bytes) in [(buffer, received.header().as_slice()), (name, shown)] {
            if self.memory.copy_out(at, bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(Shot { result: framing.before_payload().saturating_add(got.min(room.into())), last: got == 0 })
    }
}
