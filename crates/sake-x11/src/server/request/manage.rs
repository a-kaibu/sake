//! 子をまとめて捨てる・隠す要求、性質の名前の一覧、GC の写し。

use super::contexts::COMPONENTS;
use crate::server::id::{ContextId, WindowId};
use crate::server::resource::Resource;
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::wire::Fields;

impl Server {
    /// `DestroySubwindows`: 子を全部隠してから、下の子から順に捨てる。
    pub(super) fn destroy_subwindows(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let children = self.window(id)?.children.clone();
        self.unmap_all(&children);
        for child in children {
            self.destroy(child);
        }
        Ok(())
    }

    pub(super) fn unmap_subwindows(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let children = self.window(id)?.children.clone();
        self.unmap_all(&children);
        Ok(())
    }

    /// 出ている `windows` を下から順に隠し、見えるようになった所をまとめて知らせる。
    fn unmap_all(&mut self, windows: &[WindowId]) {
        let shown: Vec<WindowId> = windows.iter().copied().filter(|&id| self.windows.get(id).is_some_and(|window| window.mapped)).collect();
        if shown.is_empty() {
            return;
        }
        self.repaint(|server| {
            for id in shown {
                server.structure(id, 18, &[0]);
                if let Some(window) = server.windows.get_mut(id) {
                    window.mapped = false;
                }
            }
        });
    }

    pub(super) fn list_properties(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        fields.done()?;
        let names: Vec<u32> = self.window(id)?.properties.names().map(|name| name.0).collect();
        let count = u16::try_from(names.len()).map_err(|_| Fail::Unsupported(Unsupported::Argument(21)))?;
        self.reply(client, 0, |out| names.iter().fold(out.u16(count).zeros(22), |out, &name| out.u32(name)));
        Ok(())
    }

    /// `CopyGC`: 旗で選んだ属性を写す。深さの違う GC の間は `Match` の誤り。
    pub(super) fn copy_context(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let source = ContextId(fields.u32()?);
        let destination = ContextId(fields.u32()?);
        let chosen = fields.u32()?;
        fields.done()?;
        let found = |id: ContextId| self.resources.context(id).cloned().ok_or(Fail::Error(Code::GContext, id.0));
        let from = found(source)?;
        let mut into = found(destination)?;
        if from.depth != into.depth {
            return Err(Fail::Error(Code::Match, 0));
        }
        if chosen & !COMPONENTS != 0 {
            return Err(Fail::Error(Code::Value, chosen));
        }
        for bit in (0..u32::BITS).filter(|bit| chosen & 1_u32.wrapping_shl(*bit) != 0) {
            into.take(&from, bit);
        }
        self.resources.insert(destination.0, Resource::Context(into));
        Ok(())
    }
}
