//! オブジェクトの表の操作。
use super::*;

impl Dxgi {
    /// 面 `this` のオブジェクトの番号。
    pub(crate) fn id(&self, api: &'static str, this: u32) -> Result<Id, End> {
        self.objects.id(this).ok_or(unsupported(api, DxgiCase::NotObject))
    }

    /// 番号 `id` のオブジェクト。
    pub(crate) fn object(&self, id: Id) -> Result<&Object<Kind>, End> {
        self.objects.get(id).ok_or(state("DXGI のオブジェクトが無い"))
    }

    /// [`Dxgi::object`] の書き換えられる形。
    pub(crate) fn object_mut(&mut self, id: Id) -> Result<&mut Object<Kind>, End> {
        self.objects.get_mut(id).ok_or(state("DXGI のオブジェクトが無い"))
    }

    /// `pick` の選ぶ、番号の一番小さいオブジェクト。
    pub(crate) fn find(&self, pick: impl Fn(&Object<Kind>) -> bool) -> Option<Id> {
        self.objects.find(pick)
    }

    /// 面 `this` の装置の番号と状態。
    pub(crate) fn device(&self, api: &'static str, this: u32) -> Result<(Id, &Device), End> {
        let id = self.id(api, this)?;
        let Kind::Device(device) = &self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotDevice));
        };
        Ok((id, device))
    }

    /// 装置 `id` の書き換えられる状態。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ `End`
    /// - 後: 装置 (自らは変えない) @test(sake::guests d3d10mt::the_default_host_matches_windows)
    pub(crate) fn device_at_mut(&mut self, id: Id) -> Result<&mut Device, End> {
        let Kind::Device(device) = &mut self.object_mut(id)?.kind else {
            return Err(state("装置の番号の相手が装置でない"));
        };
        Ok(device)
    }

    /// 面 `this` の装置の書き換えられる状態。
    ///
    /// # 契約
    /// - 拒む: 装置の面でなければ `End`
    /// - 後: 装置 (自らは変えない)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<&mut Device, End>)]
    pub(crate) fn device_mut(&mut self, api: &'static str, this: u32) -> Result<&mut Device, End> {
        let id = self.id(api, this)?;
        let Kind::Device(device) = &mut self.object_mut(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotDevice));
        };
        Ok(device)
    }

    /// 面 `this` のアダプタの番号と、列挙の番号。
    pub(crate) fn adapter(&self, api: &'static str, this: u32) -> Result<(Id, usize), End> {
        let id = self.id(api, this)?;
        let Kind::Adapter { index } = self.object(id)?.kind else {
            return Err(unsupported(api, DxgiCase::NotAdapter));
        };
        Ok((id, index))
    }

    /// オブジェクト `id` の QueryInterface の形。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `End`
    /// - 後: 装置の子は、装置が SINGLETHREADED でなければ multithread @test(sake::guests d3d10make::the_default_host_matches_windows)
    pub(crate) fn shape(&self, id: Id) -> Result<Shape, End> {
        let kind = &self.object(id)?.kind;
        if let Kind::Child(Child::View(view)) = kind {
            let structured = self.resource_of(view.resource)?.misc & MISC_STRUCTURED != 0;
            return Ok(Shape::View(view.role, view.legacy(structured)));
        }
        // 装置は、状態の物を作るか D3D10 の装置として作ると、D3D10 の面に答える (guest/d3d11ctxten.golden)。
        if let Kind::Device(device) = kind {
            return Ok(Shape::Device { ten: self.answers_ten(id)?, multithread: device.multithread() });
        }
        let guarded = matches!(kind, Kind::Child(_)) && {
            let device = self.device_of(id)?;
            matches!(&self.object(device)?.kind, Kind::Device(device) if device.multithread())
        };
        Ok(kind.shape(guarded))
    }

    /// 装置が生きている間ずっと持つ、最初の相手 (直ちの文脈)。
    pub(crate) fn kept(&self, id: Id) -> Result<Id, End> {
        self.object(id)?.held().first().copied().ok_or(state("装置の直ちの文脈が無い"))
    }

    /// オブジェクト `id` に、生きている間 `other` の内の参照を一つ持たせる。
    pub(crate) fn keep(&mut self, id: Id, other: Id) -> Result<(), End> {
        self.objects.keep(id, other).map_err(refused)
    }

    /// 見せる参照を持つ最初の相手。
    pub(crate) fn parent(&self, id: Id) -> Result<Id, End> {
        self.object(id)?.parents().first().copied().ok_or(state("DXGI のオブジェクトの持ち主が無い"))
    }

    /// オブジェクト `id` の装置 (持ち主をたどる)。
    ///
    /// # 契約
    /// - 拒む: 装置に着かなければ内部の不変条件の違反
    /// - 後: 装置の子と鎖は作った装置、鎖の裏の面は鎖の装置 @test(sake::guests d3d11swap::the_default_host_matches_windows)
    pub(crate) fn device_of(&self, id: Id) -> Result<Id, End> {
        self.objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or(state("DXGI のオブジェクトの持ち主に装置が無い"))
    }

    /// 見せる参照を一つ増やし、増やした後の数を返す。0 からなら持ち主の見せる参照も増やす。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無いか、数があふれれば `End`
    /// - 後: 増やした後の数 @test(sake::guests d3d11use::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 持ち主の数を増やした後であふれる
    #[flux_rs::spec(fn(&mut Self, Id) -> Result<u32, End>)]
    pub(crate) fn retain(&mut self, id: Id) -> Result<u32, End> {
        self.objects.retain(id).map_err(refused)
    }

    /// 内の参照を一つ増やす。
    pub(crate) fn hold(&mut self, id: Id) -> Result<(), End> {
        self.objects.hold(id).map_err(refused)
    }
}
