//! 固定の計算の状態の方法 ([`sake_d3d9_core::d3d8::fixed`]) の借りる状態。

use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d3d9_core::d3d8::device::Extent;
use sake_d3d9_core::d3d8::fixed::{Devices, Fixing};
use sake_d3d9_core::d3d8::state::State;
use sake_ordered::BTreeMap;

use super::D3d8;
use super::object::Kind;

/// 固定の計算の状態の方法の借りる状態。
pub(super) fn devices<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Fixing<'a> {
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Fixing { devices: d3d, guest: Guest::new(env, process) }
}

impl D3d8 {
    /// 番地 `at` の IDirect3DDevice8。
    fn device_at(&self, at: u32) -> Option<&super::device::Device> {
        if let Some(Kind::Device(device)) = self.objects.get(&at).map(|object| &object.kind) { Some(device) } else { None }
    }

    /// [`D3d8::device_at`] を書き換えられる形で。
    fn device_at_mut(&mut self, at: u32) -> Option<&mut super::device::Device> {
        if let Some(Kind::Device(device)) = self.objects.get_mut(&at).map(|object| &mut object.kind) { Some(device) } else { None }
    }
}

impl Devices for D3d8 {
    fn state(&self, at: u32) -> Option<&State> {
        self.device_at(at).map(|device| &device.state)
    }

    fn state_mut(&mut self, at: u32) -> Option<&mut State> {
        self.device_at_mut(at).map(|device| &mut device.state)
    }

    fn clip_status(&mut self, at: u32) -> Option<&mut [u32; 2]> {
        self.device_at_mut(at).map(|device| &mut device.clip_status)
    }

    fn palettes(&mut self, at: u32) -> Option<&mut BTreeMap<u32, Vec<u32>>> {
        self.device_at_mut(at).map(|device| &mut device.palettes)
    }

    fn target_extent(&self, at: u32) -> Option<Extent> {
        let target = self.device_at(at)?.target;
        let shape = self.image("IDirect3DDevice8::SetViewport", target).ok()?.shape;
        Some(Extent { width: shape.width, height: shape.height })
    }
}
