//! 画素の段だけの固定の名前。

use crate::Refused;
use crate::expression::{Named, swizzle};
use crate::kind::Kind;
use crate::parse::Parser;
use crate::tree::Stage;

/// `gl_FragData` の要素の数 (描き先の数)。
const BUFFERS: u16 = 8;

impl Parser {
    /// `gl_FragColor`・`gl_FragData`・`gl_FragCoord`・`gl_FrontFacing` の指す値。
    pub(crate) fn drawn(&mut self, name: &[u8]) -> Result<Named, Refused> {
        if self.shader.stage == Stage::Vertex {
            return Err(Refused::Invalid);
        }
        let held = |text: String, kind, writable, length| Ok(Named { text, kind, writable, length });
        match name {
            b"gl_FragColor" => {
                self.output(0)?;
                held("o_color".to_owned(), Kind::Vec4, true, None)
            }
            b"gl_FragData" => {
                self.output(1)?;
                held("o_data".to_owned(), Kind::Vec4, true, Some(BUFFERS))
            }
            b"gl_FragCoord" => {
                self.shader.located = true;
                // 奥行きと四つ目 (`z`、`w`) は実機の下の桁を出す規則が分かっていないので、読むシェーダーは断る。
                if !self.eat(b".") {
                    return Err(Refused::Name);
                }
                let picked = swizzle(&self.word()?, 2).ok_or(Refused::Name)?;
                let kind = Kind::sized(Kind::Vec4, picked.len()).ok_or(Refused::Name)?;
                held(format!("i.gl_FragCoord.{picked}"), kind, false, None)
            }
            b"gl_FrontFacing" => {
                self.shader.sided = true;
                held("(i.gl_FrontFacing.x != 0.0)".to_owned(), Kind::Bool, false, None)
            }
            _ => Err(Refused::Name),
        }
    }

    /// 画素の段の出力の名前 (0 は `gl_FragColor`、1 は `gl_FragData`) を使う。両方は使えない。
    fn output(&mut self, which: usize) -> Result<(), Refused> {
        for (at, used) in self.shader.outputs.iter_mut().enumerate() {
            if at == which {
                *used = true;
            } else if *used {
                return Err(Refused::Invalid);
            }
        }
        Ok(())
    }
}
