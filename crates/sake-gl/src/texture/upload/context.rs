//! 文脈のテクスチャへの書き込みと読み出し。

use super::*;

impl Context {
    /// 段の一部を替える引数 (glTexSubImage・glCopyTexSubImage)。
    ///
    /// # 契約
    /// - 拒む: 先・段・大きさの順に、合わない引数の誤り。空の段は [`GlError::InvalidValue`]
    /// - 後: 段の中に収まる部分 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn texture_part(&self, shared: &Shared, target: Target, word: u32, level: i32, rect: Rect) -> Result<Part, GlError> {
        self.part_of(shared, target, (word, level), rect, true)
    }

    /// [`Context::texture_part`] と同じ部分。`takes_indices` は番号の段を受けるか。
    ///
    /// # 契約
    /// - 拒む: 番号の段を受けないのに番号の段なら、部分の場所を確かめる前に [`GlError::InvalidEnum`]
    /// - 後: 段の中に収まる部分 @test(sake-gl texture::palette::tests::parts_of_index_images_take_only_indices) @test(sake::guests glpalidx::the_default_host_matches_windows)
    pub(super) fn part_of(&self, shared: &Shared, target: Target, (word, level): (u32, i32), rect: Rect, takes_indices: bool) -> Result<Part, GlError> {
        only(word, target)?;
        let level = numbered(level)?;
        let looks = self.textures.object(shared, target).level(level).ok_or(GlError::InvalidValue)?.looks();
        if looks.internal.base == Base::Index && !takes_indices {
            return Err(GlError::InvalidEnum);
        }
        let (left, width) = span(rect.x, rect.width, looks.width, looks.border)?;
        let (bottom, height) = match target {
            Target::Line => (looks.border, 1),
            Target::Plane => span(rect.y, rect.height, looks.height, looks.border)?,
        };
        Ok(Part { target, level, corner: [left, bottom], width, height, keep: looks.internal.keep, indexed: looks.internal.base == Base::Index })
    }

    /// 面の画素で段の一部を替える引数 (glCopyTexSubImage)。
    ///
    /// # 契約
    /// - 拒む: [`Context::texture_part`] の誤り。番号の段は [`GlError::InvalidEnum`]
    /// - 後: 色の段の中の部分 @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits) @test(sake::guests glpalidx::the_default_host_matches_windows)
    pub fn copied_part(&self, shared: &Shared, target: Target, word: u32, level: i32, rect: Rect) -> Result<Part, GlError> {
        self.part_of(shared, target, (word, level), rect, false)
    }

    /// ゲストの画像で段の一部を替える引数 (glTexSubImage)。
    ///
    /// # 契約
    /// - 拒む: 先・型・形式の誤りは [`GlError::InvalidEnum`]。他は [`Context::texture_part`]
    /// - 後: 部分と、ゲストの画像の置き方 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn given_part(&self, shared: &Shared, target: Target, Spot { word, level }: Spot, rect: Rect, Elements { format, kind }: Elements) -> Result<(Part, Image), GlError> {
        only(word, target)?;
        let (format, packing) = source(format, kind)?;
        let part = self.part_of(shared, target, (word, level), rect, format == PixelFormat::ColorIndex)?;
        Ok((part, Image { width: part.width, height: part.height, format, packing }))
    }

    /// 種類 `target` の今のテクスチャの段の画像を `image` にする。
    ///
    /// # 契約
    /// - 後: その段だけが替わる @test(sake-gl texture::upload::tests::images_are_kept_as_their_format)
    pub fn load_texture(&mut self, shared: &mut Shared, target: Target, whole: &Whole, image: Level) {
        self.textures.object_mut(shared, target).load(whole.level, image);
    }

    /// 画像 `whole` を作れるかを確かめて、`proxy` に覚える。
    ///
    /// # 契約
    /// - 後: 作れる大きさなら大きさと形式、大き過ぎれば全ての値が 0 @test(sake-gl texture::upload::tests::proxies_answer_without_an_image)
    pub fn try_texture(&mut self, proxy: Proxy, whole: &Whole) {
        let fits = whole.looks.inner().iter().all(|side| *side <= LARGEST);
        self.textures.note(proxy.target(), whole.level, if fits { Tried::Fits(whole.looks) } else { Tried::Refused });
    }

    /// 番号の段の一部の、下から `row` 行目を `indices` にする。
    ///
    /// # 契約
    /// - 後: 部分の行だけが変わる @test(sake-gl texture::palette::tests::images_of_indices_keep_their_low_bits)
    pub fn put_texture_indices(&mut self, shared: &mut Shared, part: &Part, row: u32, indices: &[u32]) {
        if let Some(level) = self.textures.object_mut(shared, part.target).level_mut(part.level) {
            let (column, row) = part.place(row);
            level.put_indices(At { column, row }, indices);
        }
    }

    /// 段の一部の、下から `row` 行目を `colors` にする。
    ///
    /// # 契約
    /// - 後: 部分の行だけが変わる @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    #[flux_rs::spec(fn(&mut Self, &mut Shared, &Part, u32, &[[f32; 4]], Offered))]
    pub fn put_texture(&mut self, shared: &mut Shared, part: &Part, row: u32, colors: &[[f32; 4]], given: Offered) {
        if let Some(level) = self.textures.object_mut(shared, part.target).level_mut(part.level) {
            let (column, row) = part.place(row);
            level.put(At { column, row }, colors, given);
        }
    }

    /// ゲストの画像 `image` の色の、段への渡し方。面の画素を写すときは `None`。
    ///
    /// # 契約
    /// - 後: 色を変えないときだけ、画像の並びを覚える @test(sake-gl texture::upload::tests::images_are_kept_as_their_format) @test(sake::guests gltexel::the_default_host_matches_windows)
    #[must_use]
    pub fn offered(&self, image: Option<&Image>) -> Offered {
        Offered { scales: Scales::new(self.format), plain: image.filter(|_| !self.change().recolors()).map(|image| image.format) }
    }

    /// 画像 `image` (`None` なら面の画素) からテクスチャを作ると、番号の面の番号から色を作ることになるか。
    ///
    /// # 契約
    /// - 後: 番号の面の文脈の、面の画素と、番号をずらさない番号の画像なら真 @test(sake-gl texture::upload::tests::numbers_of_index_surfaces_are_told)
    #[must_use]
    pub fn takes_numbers(&self, image: Option<&Image>) -> bool {
        let transfer = &self.groups.transfer;
        indexed(self.format) && image.is_none_or(|image| image.format == PixelFormat::ColorIndex && transfer.index_shift == 0 && transfer.index_offset == 0)
    }

    /// ゲストの画像 `image` を、持ち方が `keep` の段へ速く写すときの、一つの画素のバイトを読む順。
    ///
    /// # 契約
    /// - 拒む: 色を変えるときと、バイトのまま写せない画像は `None` (先頭から読む)
    /// - 後: GL_RGBA はアルファから、GL_BGR は赤から @test(sake-gl texture::upload::tests::fast_images_are_read_out_of_order) @test(sake::guests glfault::the_default_host_matches_windows)
    #[must_use]
    pub fn hurried(&self, image: &Image, keep: Keep) -> Option<Vec<u32>> {
        if keep != Keep::Bytes || image.packing != Packing::Elements(Element::UnsignedByte) || self.change().recolors() {
            return None;
        }
        match image.format {
            PixelFormat::Rgba => Some(vec![3, 0, 1, 2]),
            PixelFormat::Bgr => Some(vec![2, 1, 0]),
            PixelFormat::ColorIndex | PixelFormat::StencilIndex | PixelFormat::DepthComponent | PixelFormat::Red | PixelFormat::Green | PixelFormat::Blue | PixelFormat::Alpha | PixelFormat::Rgb | PixelFormat::Luminance | PixelFormat::LuminanceAlpha | PixelFormat::Bgra => None,
        }
    }

    /// 段の画像を読むときの、色の変え方。
    ///
    /// # 契約
    /// - 後: 色を変えるかは、前に確かめたとき ([`Context::settle_transfer`]) に決まる @test(sake-gl texture::upload::tests::images_are_read_back)
    #[must_use]
    pub fn reading(&self) -> Reading<'_> {
        Reading { change: self.change(), scales: Scales::new(self.format), absent: self.absent, palette: None, opaque: self.groups.exact }
    }

    /// 段の画像を読む引数 (glGetTexImage)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]。先・段・形式と型の順に、合わない引数の誤り。色の画像の段を番号で読むと [`GlError::InvalidOperation`]
    /// - 後: 段の画像と色の表と、書く先の置き方 @test(sake-gl texture::upload::tests::images_are_read_back) @test(sake::guests gltexlev::the_default_host_matches_windows)
    pub fn shown_texture<'a>(&'a self, shared: &'a Shared, Spot { word, level }: Spot, Elements { format, kind }: Elements) -> Result<Shown<'a>, GlError> {
        self.outside()?;
        let object = self.textures.object(shared, Target::new(word).ok_or(GlError::InvalidEnum)?);
        let level = numbered(level)?;
        let (format, packing) = source(format, kind)?;
        if packing == Packing::Bits {
            return Err(GlError::InvalidEnum);
        }
        let Some(level) = object.level(level) else { return Ok(Shown::Empty) };
        let Looks { width, height, internal, .. } = level.looks();
        if format == PixelFormat::ColorIndex && internal.base != Base::Index {
            return Err(GlError::InvalidOperation);
        }
        let palette = object.palette.as_ref();
        if format != PixelFormat::ColorIndex && !level.is_within(palette.map(|palette| palette.shape().width).absent(Absent::NotFound, Shape::START.width)) {
            return Ok(Shown::Past);
        }
        Ok(Shown::Read(level, palette, Image { width, height, format, packing }))
    }
}
