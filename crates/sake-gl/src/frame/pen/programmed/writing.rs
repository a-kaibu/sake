//! プログラムで書くときの、筆の口。

use super::*;

impl<'a> Pen<'a> {
    /// 書く面の高さ。
    ///
    /// # 契約
    /// - 後: 面の行の数 @test(sake::guests gl2deriv::the_default_host_matches_windows)
    #[must_use]
    pub(crate) const fn height(&self) -> u32 {
        self.frame.size().height
    }

    /// この後の画素を、プログラムの画素の段に通して書く。
    ///
    /// # 契約
    /// - 後: [`Pen::is_programmed`] は真 @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn program(&mut self, program: Programmed<'a>) {
        self.program = Some(program);
    }

    /// プログラムで書くか。
    ///
    /// # 契約
    /// - 後: [`Pen::program`] の後なら真 @test(sake::guests gl2draw::the_default_host_matches_windows)
    #[must_use]
    pub(crate) const fn is_programmed(&self) -> bool {
        self.program.is_some()
    }

    /// 次に描く図形の角を、頂点 `corners` 番にする。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、角が替わる @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn hold(&mut self, corners: &[usize]) {
        for program in self.program.as_mut_slice() {
            program.corners.clear();
            program.corners.extend_from_slice(corners);
        }
    }

    /// 次に描く図形の平らな色を、頂点 `vertex` 番のものにする。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、頂点が替わる @test(sake::guests gl2fixed::the_default_host_matches_windows)
    pub(crate) fn provoke(&mut self, vertex: usize) {
        for program in self.program.as_mut_slice() {
            program.provoking = vertex;
        }
    }

    /// 次に描く図形の表裏を `front` にする。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、表裏が替わる @test(sake::guests gl2coord::the_default_host_matches_windows)
    pub(crate) fn turned(&mut self, front: bool) {
        for program in self.program.as_mut_slice() {
            program.front = front;
        }
    }

    /// プログラムで書くなら、次に描く図形の重みの平面を決める。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、平面が替わる @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn weigh(&mut self, plane: impl FnOnce() -> Sheeted) {
        let made = self.program.is_some().then(plane);
        for (program, made) in self.program.as_mut_slice().iter_mut().zip(made) {
            program.plane = made;
        }
    }

    /// 検査の前の画素を、画素の段を待つ列に入れる。
    pub(in crate::frame::pen) fn queue(&mut self, fragment: &Fragment, keeps: Keeps) {
        let mut full = false;
        for program in self.program.as_mut_slice() {
            full = program.wait(fragment, keeps);
        }
        if full {
            self.flush();
        }
    }

    /// 待っている画素を、画素の段に通して書く。
    ///
    /// # 契約
    /// - 後: 待っている画素は無い。捨てられた画素は書かない。色は画素の段の色を 0 から 1 に止めたもので、アルファには図形の掛かる割合を掛ける @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn flush(&mut self) {
        let mut shaded = Vec::new();
        for program in self.program.as_mut_slice() {
            shaded = program.shade_waiting();
        }
        for ((fragment, keeps), color) in shaded {
            let Some(color) = color else { continue };
            let [red, green, blue, alpha] = color.map(|part| part.clamp(0.0, 1.0));
            let [.., covered] = fragment.color;
            // 割合の重みで混ぜる図形と、成分の倍率を掛けた色の図形は、割合を倍率の形で持つ。
            let scaled = |color: [f32; 4]| {
                let ([r, g, b, a], [x, y, z, w]) = (color, self.scales);
                [r * x, g * y, b * z, a * w]
            };
            let [.., alpha_scale] = self.scales;
            let (color, rounding) = match fragment.rounding {
                Rounding::Weighted(weight) => (scaled([red, green, blue, alpha]), Rounding::Weighted(weight)),
                Rounding::Scaled => ([red, green, blue, alpha * (covered / alpha_scale)], Rounding::Program),
                Rounding::Nearest | Rounding::Half | Rounding::Image | Rounding::Span | Rounding::Floor | Rounding::Program => ([red, green, blue, alpha * covered], Rounding::Program),
            };
            self.write(&Fragment { color, rounding, ..fragment }, keeps);
        }
    }
}
