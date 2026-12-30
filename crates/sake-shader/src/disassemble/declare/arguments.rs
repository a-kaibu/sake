//! 宣言の種類ごとの引数の書き方。

use super::*;

impl Writer<'_, '_> {
    /// 引数のある、番号 `number` の宣言の、名前の後ろを書く。
    ///
    /// # 契約
    /// - 拒む: 引数を読めなければその [`Stop`]。宣言でなければ [`Stop::Strange`]
    /// - 後: 宣言ごとの形 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読む
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Stop>)]
    pub(super) fn arguments(&mut self, number: u32) -> Result<(), Stop> {
        match number {
            0x58 => return self.typed(false),
            0x9C => return self.typed(true),
            0x92 => return self.interface(),
            0x9D | 0x9E => self.access(),
            _ => {}
        }
        self.text.push(" ");
        match number {
            0x59 => self.constants(),
            0x5A => {
                self.range("S")?;
                self.text.push(match self.token >> 11 & 0xF {
                    0 => ", mode_default",
                    1 => ", mode_comparison",
                    2 => ", mode_mono",
                    _ => "",
                });
                self.space()
            }
            0x5B => {
                self.operand()?;
                self.text.push(" ");
                self.decimal()
            }
            0x5E | 0xCE => self.size(),
            0x68 | 0x99 | 0x9A => self.decimal(),
            0x5F | 0x65 | 0x8F => self.operand(),
            0x62 => {
                self.interpolated();
                self.operand()
            }
            0x60 | 0x61 | 0x66 | 0x67 => self.meaning(),
            0x63 | 0x64 => {
                self.interpolated();
                self.meaning()
            }
            0x69 => {
                self.text.push("x");
                self.decimal()?;
                self.text.push("[");
                self.decimal()?;
                self.text.push("], ");
                let components = self.words.next()?.clamp(1, 4);
                self.text.push(&components.to_string());
                Ok(())
            }
            0x90 => {
                self.text.push("fb");
                self.size()
            }
            0x91 => {
                self.text.push("ft");
                self.decimal()?;
                let count = self.words.next()?;
                self.list("fb", count)
            }
            0x98 => {
                let value = self.words.next()?;
                self.text.push(&format!("l({})", single(value)));
                Ok(())
            }
            0x9B => {
                self.size()?;
                self.text.push(", ");
                self.size()?;
                self.text.push(", ");
                self.size()
            }
            0x9D | 0xA1 => {
                self.range(if number == 0x9D { "U" } else { "T" })?;
                self.space()
            }
            0x9E | 0xA2 => {
                self.range(if number == 0x9E { "U" } else { "T" })?;
                self.text.push(", ");
                self.size()?;
                self.space()
            }
            0x9F => {
                self.operand()?;
                self.text.push(", ");
                self.size()
            }
            0xA0 => {
                self.operand()?;
                self.text.push(", ");
                self.size()?;
                self.text.push(", ");
                self.size()
            }
            _ => Err(Stop::Strange),
        }
    }

    /// 定数の塊の宣言の、名前の後ろを書く。
    ///
    /// # 契約
    /// - 拒む: 引数を読めなければその [`Stop`]。番号が足りなければ [`Stop::Strange`]
    /// - 後: 塊の番号と大きさと、番号をレジスタで選ぶか。5.1 の版は番号の範囲と場所も @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読む
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn constants(&mut self) -> Result<(), Stop> {
        let picked = if self.token >> 11 & 1 == 0 { ", immediateIndexed" } else { ", dynamicIndexed" };
        if self.look.ranged {
            self.range("CB")?;
            self.text.push("[");
            self.decimal()?;
            self.text.push("]");
            self.text.push(picked);
            return self.space();
        }
        let Some([number, size]) = Operand::read(self.words)?.fixed().as_deref().and_then(<[u32]>::first_chunk::<2>).copied() else { return Err(Stop::Strange) };
        self.text.push(&format!("CB{}[{}]{picked}", decimal(number), decimal(size)));
        Ok(())
    }

    /// 決まった意味の付いた入出力の、レジスタと意味を書く。
    ///
    /// # 契約
    /// - 拒む: 引数を読めなければその [`Stop`]
    /// - 後: レジスタ、`, `、意味の名前 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読む
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn meaning(&mut self) -> Result<(), Stop> {
        self.operand()?;
        let meaning = names::meaning(self.words.next()?);
        self.text.push(", ");
        self.text.push(meaning);
        Ok(())
    }

    /// 補間の名前と空白を書く。
    ///
    /// # 契約
    /// - 後: 補間の名前と空白 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    fn interpolated(&mut self) {
        self.text.push(names::interpolation(self.token >> 11 & 0xF));
        self.text.push(" ");
    }

    /// インターフェイスの宣言の、名前の後ろを書く。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ [`Stop::Strange`]
    /// - 後: レジスタの番号・並びの長さ・関数の数・関数の表の番号 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読む
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn interface(&mut self) -> Result<(), Stop> {
        if self.token >> 11 & 1 != 0 {
            self.text.mark(OPCODE, "_dynamicindexed");
        }
        let number = self.words.next()?;
        let functions = self.words.next()?;
        let sizes = self.words.next()?;
        self.text.push(&format!(" fp{}[{}][{}]", decimal(number), sizes >> 16, decimal(functions)));
        self.list("ft", sizes & 0xFFFF)
    }
}

/// 出力の並べ方 `number` の名前。
///
/// # 契約
/// - 後: 並べ方の名前。無い番号は `???` @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
pub(super) const fn topology(number: u32) -> &'static str {
    match number {
        0 => "undefined",
        1 => "pointlist",
        3 => "linestrip",
        5 => "trianglestrip",
        _ => "???",
    }
}

/// 入力の図形 `number` の名前。
///
/// # 契約
/// - 後: 図形の名前。制御点の並びは `patch` と数、無い番号は `???` @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
pub(super) fn primitive(number: u32) -> String {
    match number {
        0 => "undefined".to_owned(),
        1 => "point".to_owned(),
        2 => "line".to_owned(),
        3 => "triangle".to_owned(),
        6 => "lineadj".to_owned(),
        7 => "triangleadj".to_owned(),
        8..=39 => format!("patch{}", number.saturating_sub(7)),
        _ => "???".to_owned(),
    }
}
