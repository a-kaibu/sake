//! 写しの設定を変える。

use super::*;

impl Mapping {
    /// 原点を置き、前の原点を返す。
    pub const fn set_origin(&mut self, side: Side, to: Point<i32>) -> Point<i32> {
        self.warm = false;
        let slot = match side {
            Side::Window => &mut self.window_org,
            Side::Viewport => &mut self.viewport_org,
        };
        let (x, y) = std::mem::replace(slot, (to.x, to.y));
        Point { x, y }
    }

    /// 原点を動かし、前の原点を返す。
    pub const fn offset_origin(&mut self, side: Side, by: Point<i32>) -> Point<i32> {
        let Point { x, y } = self.origin(side);
        self.set_origin(side, Point { x: x.wrapping_add(by.x), y: y.wrapping_add(by.y) })
    }

    /// マッピングモードを変え、前のモードを返す。固定のモードの伸幅は、画面の画素の大きさ `screen` (96 dpi) をモードの
    /// 単位にした長さで、装置の y は上向き (GDI.MAP.METRIC)。
    ///
    /// # 契約
    /// - 後: MM_TEXT は伸幅 1、固定のモードと MM_ISOTROPIC は画面の大きさ、MM_ANISOTROPIC は伸幅を保つ @test(fixed_modes_measure_the_screen)
    pub fn set_mode(&mut self, mode: Mode, screen: Size<i32>) -> Mode {
        self.warm = false;
        self.unsettled = true;
        if let Some(units) = mode.per_inch() {
            let logical = |pixels: i32| {
                let scaled = i64::from(pixels).saturating_mul(units).saturating_mul(2).saturating_add(96);
                i32::clamped(scaled.checked_div_euclid(192).absent(Absent::DividedByZero, 0))
            };
            self.window_ext = (logical(screen.width), logical(screen.height));
            self.viewport_ext = (screen.width, screen.height.saturating_neg());
        } else if mode == Mode::Text {
            self.window_ext = (1, 1);
            self.viewport_ext = (1, 1);
        }
        std::mem::replace(&mut self.mode, mode)
    }

    /// グラフィックスモードを変え、前のモードを返す。世界の変換は残る (GDI.XFORM.GMODE)。
    pub const fn set_graphics(&mut self, graphics: Graphics) -> Graphics {
        self.warm = false;
        std::mem::replace(&mut self.graphics, graphics)
    }

    /// 伸幅を置く。成功なら前の伸幅。固定のモードは伸幅を変えずに成功する。0 の伸幅はどちらも変えず、MM_ISOTROPIC と
    /// MM_ANISOTROPIC のウィンドウは拒んで前の伸幅を `Err` に、MM_ANISOTROPIC のビューポートは成功にする
    /// (GDI.MAP.FIXEDEXT・GDI.MAP.ZEROEXT、guest/gdixform.golden)。
    ///
    /// # 契約
    /// - 後: 上の通り @test(extents_change_only_in_the_free_modes)
    pub fn set_extent(&mut self, side: Side, to: Size<i32>) -> Result<Size<i32>, Size<i32>> {
        self.warm = false;
        let zero = to.width == 0 || to.height == 0;
        let mode = self.mode;
        let slot = match side {
            Side::Window => &mut self.window_ext,
            Side::Viewport => &mut self.viewport_ext,
        };
        let before = Size { width: slot.0, height: slot.1 };
        if zero && (mode == Mode::Isotropic || mode == Mode::Anisotropic && side == Side::Window) {
            return Err(before);
        }
        if mode.free() && !zero {
            *slot = (to.width, to.height);
        }
        self.unsettled = true;
        Ok(before)
    }

    /// 伸幅の幅と高さを、それぞれ `by` の比の倍 (0 へ切り捨て) にする。固定のモードは何も変えずに成功する。
    ///
    /// # 契約
    /// - 後: 四つの数のどれかが 0 か、結果が 0 か 32 ビットに収まらなければ `Refused` @test(scaling_truncates_and_refuses_zero)
    pub fn scale_extent(&mut self, side: Side, by: Size<Ratio>) -> Scaled {
        self.warm = false;
        let before = self.extent(side);
        if !self.mode.free() {
            return Scaled::Done(before);
        }
        let scale = |value: i32, Ratio { num, den }: Ratio| {
            if num == 0 {
                return None;
            }
            let scaled = i64::from(value).saturating_mul(i64::from(num)).checked_div(i64::from(den))?;
            i32::try_from(scaled).ok().filter(|&result| result != 0)
        };
        let (Some(x), Some(y)) = (scale(before.width, by.width), scale(before.height, by.height)) else {
            return Scaled::Refused;
        };
        match side {
            Side::Window => self.window_ext = (x, y),
            Side::Viewport => self.viewport_ext = (x, y),
        }
        self.unsettled = true;
        Scaled::Done(before)
    }

    /// 世界の変換を置く。GM_ADVANCED でないか、行列式が 0 なら何も変えず偽 (GDI.XFORM.SINGULAR)。
    ///
    /// # 契約
    /// - 後: 上の通り @test(the_world_needs_the_advanced_mode)
    pub fn set_world(&mut self, world: Matrix) -> bool {
        self.warm = false;
        let allowed = self.graphics == Graphics::Advanced && world[0] * world[3] - world[1] * world[2] != 0.0;
        if allowed {
            self.worn |= world.map(f32::to_bits) != self.world.map(f32::to_bits);
            self.world = world;
        }
        allowed
    }

    /// 世界の変換に掛けるか、単位に戻す。GM_ADVANCED でなければ何も変えず偽。掛け合わせた後の 32 ビットの GDI は次の点を
    /// 切り捨てる (GDI.XFORM.WARMX86)。
    ///
    /// # 契約
    /// - 後: 上の通り @test(the_world_needs_the_advanced_mode)
    pub fn modify_world(&mut self, matrix: Matrix, how: Modify) -> bool {
        self.warm = false;
        if self.graphics != Graphics::Advanced {
            return false;
        }
        self.world = match how {
            Modify::Reset => IDENTITY,
            Modify::Before => combine(matrix, self.world),
            Modify::After => combine(self.world, matrix),
        };
        self.warm = how != Modify::Reset;
        self.worn |= how != Modify::Reset;
        true
    }
}
