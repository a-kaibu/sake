//! 表示リストを作る間の下書きと、呼び出しを取っておく操作。

use super::*;

/// 作っているリスト。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Draft {
    /// 名前。
    #[save(1)]
    pub name: u32,
    /// 作り方。
    #[save(2)]
    pub making: Making,
    /// 取っておくのをやめたか (作っている間に文脈を今のものにし直した)。
    #[save(4)]
    pub detached: bool,
    /// 取っておいた呼び出し。
    #[save(3)]
    pub(super) orders: Vec<Order>,
}

impl Context {
    /// リスト `name` を作り始める (glNewList)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間と、作っている間は [`GlError::InvalidOperation`]、名前 0 は [`GlError::InvalidValue`]、知らない作り方は [`GlError::InvalidEnum`]
    /// - 後: 続く呼び出しをリストに取っておく @test(lists_are_made_and_called) @test(sake::guests gllist::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(lists_are_made_and_called)
    #[flux_rs::spec(fn(&mut Self, Asked) -> Result<(), GlError>)]
    pub fn new_list(&mut self, Asked { name, making }: Asked) -> Result<(), GlError> {
        self.outside()?;
        let mode = Making::new(making).ok_or(GlError::InvalidEnum)?;
        if self.draft.is_some() {
            return Err(GlError::InvalidOperation);
        }
        if name == 0 {
            return Err(GlError::InvalidValue);
        }
        self.list_mode = making;
        self.draft = Some(Draft { name, making: mode, detached: false, orders: Vec::new() });
        Ok(())
    }

    /// 作っているリストを `shared` に置く (glEndList)。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間と、作っていないときは [`GlError::InvalidOperation`]
    /// - 後: 取っておいた呼び出しのリストがある @test(lists_are_made_and_called) @test(sake::guests gllist::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(lists_are_made_and_called)
    pub fn end_list(&mut self, shared: &mut Shared) -> Result<(), GlError> {
        self.outside()?;
        let Draft { name, orders, .. } = self.draft.take().ok_or(GlError::InvalidOperation)?;
        shared.lists.put(name, orders);
        Ok(())
    }

    /// 呼び出し `order` を、作っているリストに取っておく。
    ///
    /// # 契約
    /// - 拒む: 取っておくだけなら `None`
    /// - 後: 今行う呼び出し。リストを作っていないか、すぐ行う呼び出し ([`Order::is_immediate`]) は取っておかない @test(lists_are_made_and_called)
    pub fn keep(&mut self, order: Order) -> Option<Order> {
        let Some(draft) = self.draft.as_mut().filter(|draft| !draft.detached) else { return Some(order) };
        if order.is_immediate() {
            return Some(order);
        }
        // 画像の無い glTexImage は取っておかない。
        let kept = if let Order::LoadTexture(_, _, None) = order {
            None
        } else if let Order::Calls(Err(error)) = order {
            Some(Order::Raise(error))
        } else if let Order::Set(command) = &order {
            Some(command.sizing_error().map(Order::Raise).absent_with(Absent::Unset, || order.clone()))
        } else {
            Some(order.clone())
        };
        draft.orders.extend(kept);
        match draft.making {
            Making::Compile => None,
            Making::Perform => Some(order),
        }
    }

    /// リスト `name` を呼ぶときの、行う呼び出し。
    ///
    /// # 契約
    /// - 拒む: リストの無い名前と、[`NESTING`] より深い呼び出しは `None`
    /// - 後: 作った順の呼び出しで、一つ深くなる。行い終えたら [`Context::leave_list`] で戻る @test(lists_are_made_and_called) @test(sake::guests gllist::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Shared, u32) -> Option<Rc<[Order]>>)]
    pub fn enter_list(&mut self, shared: &Shared, name: u32) -> Option<Rc<[Order]>> {
        // 深さの限りに当たると、一番外の呼び出しから戻るまで、どのリストも呼ばない。
        self.overflowed |= self.depth >= NESTING;
        let orders = shared.lists.orders(name).filter(|_| !self.overflowed)?;
        self.depth = self.depth.saturating_add(1);
        Some(Rc::clone(orders))
    }

    /// 呼んだリストから戻る。
    ///
    /// # 契約
    /// - 後: 一つ浅くなる @test(lists_are_made_and_called)
    pub const fn leave_list(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        if self.depth == 0 {
            self.overflowed = false;
        }
    }

    /// 文脈を今のものにした。作りかけのリストは、この後の呼び出しを取っておかず、すぐ行う。
    ///
    /// # 契約
    /// - 後: 作っていたリストは取っておくのをやめる @test(sake::guests gllist::the_default_host_matches_windows)
    pub const fn made_current(&mut self) {
        if let Some(draft) = &mut self.draft {
            draft.detached = true;
        }
    }

    /// 呼び出しに足すリストの名前の基。一番外の呼び出しが始まったときの基で、呼んだリストの中の glListBase では変わらない。
    pub const fn calling_base(&mut self) -> u32 {
        if self.depth == 0 {
            self.call_base = self.groups.list_base;
        }
        self.call_base
    }
}
