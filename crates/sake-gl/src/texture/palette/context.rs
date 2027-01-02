//! パレットを扱う文脈の操作。

use super::*;

impl Context {
    /// 表を置く引数 (glColorTableEXT)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間、中の形式、数、先、形式と型の順に誤り
    /// - 後: 置く先と大きさと画像 @test(sake-gl texture::palette::tests::errors_of_tables_come_in_order) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn given_table(&self, word: u32, Shaped { internal, width }: Shaped, elements: Elements) -> Result<Whole, GlError> {
        self.outside()?;
        let shape = Shape::sized(internal, width)?;
        let place = Place::new(word)?;
        let image = colored(elements)?;
        Ok(Whole { place, shape, image: Image { width: shape.width, ..image } })
    }

    /// 種類 `target` の今のテクスチャの表を `palette` にする。
    ///
    /// # 契約
    /// - 後: そのテクスチャの表だけが替わる @test(sake-gl texture::palette::tests::each_texture_has_its_own_table)
    pub fn load_table(&mut self, shared: &mut Shared, target: Target, palette: Palette) {
        self.textures.object_mut(shared, target).palette = Some(palette);
    }

    /// 確かめるだけの先に表の大きさを覚える。
    ///
    /// # 契約
    /// - 後: 大きさに限りは無い @test(sake-gl texture::palette::tests::proxies_remember_the_shape)
    pub const fn try_table(&mut self, proxy: Proxy, shape: Shape) {
        *self.textures.tables.get_mut(proxy.target()) = shape;
    }

    /// 表の一部を替える引数 (glColorSubTableEXT)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない先と形式と型は [`GlError::InvalidEnum`]、表の後に出れば [`GlError::InvalidValue`]
    /// - 後: 何もしないか、表の外に書くか、表の中の始まり @test(sake-gl texture::palette::tests::parts_of_tables_are_checked) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn table_part(&self, shared: &Shared, word: u32, Run { start, count }: Run, elements: Elements) -> Result<Rewrite, GlError> {
        self.outside()?;
        // ドライバーは色の表を持たない (guest/gl2callbuffer.golden)。
        if self.groups.exact {
            return Err(GlError::InvalidOperation);
        }
        let target = Target::new(word).ok_or(GlError::InvalidEnum)?;
        let image = colored(elements)?;
        let width = self.table_shape(shared, target).width;
        let Some(count) = u32::try_from(count).ok().filter(|count| *count > 0) else { return Ok(Rewrite::Nothing) };
        let Some(end) = start.checked_add_unsigned(count) else { return Ok(Rewrite::Outside) };
        if i64::from(end) > i64::from(width) {
            return Err(GlError::InvalidValue);
        }
        let Ok(start) = u32::try_from(start) else { return Ok(Rewrite::Outside) };
        Ok(Rewrite::Put { target, start, image: Image { width: count, ..image } })
    }

    /// 種類 `target` の今のテクスチャの表の大きさと形式。
    ///
    /// # 契約
    /// - 後: 置いていなければ [`Shape::START`] @test(sake-gl texture::palette::tests::unset_tables_are_one_white_entry)
    pub(super) fn table_shape(&self, shared: &Shared, target: Target) -> Shape {
        self.textures.object(shared, target).palette.as_ref().map(Palette::shape).absent(Absent::NotFound, Shape::START)
    }

    /// 種類 `target` の今のテクスチャの表の `start` 番目からを `colors` にする。
    ///
    /// # 契約
    /// - 後: 置いていない表は白の表から替える @test(sake-gl texture::palette::tests::parts_of_tables_are_replaced)
    pub fn put_table(&mut self, shared: &mut Shared, target: Target, start: u32, colors: &[[f32; 4]], given: Offered) {
        self.textures.object_mut(shared, target).palette.get_or_insert_with(Palette::start).put(start, colors, given);
    }

    /// 表を読む引数 (glGetColorTableEXT)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない先と形式と型は [`GlError::InvalidEnum`]
    /// - 後: 表の色の画像と、書く先の置き方 @test(sake-gl texture::palette::tests::tables_answer_their_shape) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn shown_table(&self, shared: &Shared, word: u32, elements: Elements) -> Result<(Level, Image), GlError> {
        self.outside()?;
        let target = Target::new(word).ok_or(GlError::InvalidEnum)?;
        let image = colored(elements)?;
        let palette = self.textures.object(shared, target).palette.clone();
        let palette = palette.absent_with(Absent::NotFound, Palette::start);
        let width = palette.shape().width;
        Ok((palette.colors, Image { width, ..image }))
    }

    /// 表の値 (glGetColorTableParameter)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間は [`GlError::InvalidOperation`]、知らない先と名前は [`GlError::InvalidEnum`]
    /// - 後: 今のテクスチャか、確かめるだけの先の値 @test(sake-gl texture::palette::tests::proxies_remember_the_shape) @test(sake::guests glcoltab::the_default_host_matches_windows)
    pub fn table_value(&self, shared: &Shared, Ask { of: word, name }: Ask) -> Result<i32, GlError> {
        self.outside()?;
        let shape = match Place::new(word)? {
            Place::Bound(target) => self.table_shape(shared, target),
            Place::Proxy(proxy) => *self.textures.tables.get(proxy.target()),
        };
        shape.value(name)
    }
}
