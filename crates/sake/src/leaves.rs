//! 実行に入れる葉の DLL ([`crate::win::leaf`]) の一覧と、その状態。
//!
//! 葉の DLL を足すときは、`win/dlls.rs` の `leaf` に名前を、ここに状態と表を足す。状態は、プロセスごとに持つもの (`own`) か、全てのプロセスで一つのもの
//! (`shared`) のどちらかに書く。

use core::any::Any;
use std::collections::BTreeMap;

use kome::ProcessId;

use crate::win::api::Dll;
use crate::win::leaf::{Leaf, Leaves, Lender, Shelf};

/// 一覧の一行は `名前 = モジュール: 状態の型;`。モジュールは `LEAF` を持つ。`borrowing` は、他の葉の DLL の状態で動く DLL。
macro_rules! leaves {
    (
        own { $($own:ident = $own_at:ident: $own_state:ty;)* }
        borrowing { $($other:ident = $other_at:ident;)* }
    ) => {
        /// プロセスごとに持つ状態。
        #[derive(Debug, Default)]
        struct Own {
            $($own_at: $own_state,)*
        }

        /// 全ての葉の DLL の状態。
        #[derive(Debug, Default)]
        pub struct All {
            own: BTreeMap<ProcessId, Own>,
        }

        impl Leaves for All {
            const ALL: &'static [&'static Leaf] = &[$(&crate::win::$own_at::LEAF,)* $(&crate::win::$other_at::LEAF,)*];
        }

        impl Lender for All {
            fn lend(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any> {
                match dll {
                    $(Dll::$own => Some(&mut self.own.entry(process).or_default().$own_at),)*
                    _ => None,
                }
            }

            fn lend_two(&mut self, process: ProcessId, (first, second): (Dll, Dll)) -> Option<(&mut dyn Any, &mut dyn Any)> {
                let own = self.own.entry(process).or_default();
                let (mut one, mut two): (Option<&mut dyn Any>, Option<&mut dyn Any>) = (None, None);
                $(if first == Dll::$own {
                    one = Some(&mut own.$own_at);
                } else if second == Dll::$own {
                    two = Some(&mut own.$own_at);
                })*
                one.zip(two)
            }

            fn forget(&mut self, process: ProcessId) {
                self.own.remove(&process);
            }
        }
    };
}

leaves! {
    own {
        Gdiplus = gdiplus: crate::win::gdiplus::Gdiplus;
        Appcore = appcore: crate::win::appcore::Appcore;
        Avrt = avrt: crate::win::avrt::Avrt;
        Combase = combase: crate::win::combase::Combase;
        Comdlg32 = comdlg32: crate::win::comdlg32::Comdlg32;
        Crypt32 = crypt32: crate::win::crypt32::Crypt32;
        D2d1 = d2d1: crate::win::d2d1::D2d1;
        D3d12 = d3d12: crate::win::d3d12::D3d12;
        D3d8 = d3d8: crate::win::d3d8::D3d8;
        D3d9 = d3d9: crate::win::d3d9::D3d9;
        D3dcompiler = d3dcompiler: crate::win::d3dcompiler::D3dcompiler;
        D3dx9 = d3dx9: crate::win::d3dx9::D3dx9;
        Ddraw = ddraw: crate::win::ddraw::Ddraw;
        Dinput8 = dinput8: crate::win::dinput8::Dinput8;
        Dnsapi = dnsapi: crate::win::dnsapi::Dnsapi;
        Dwrite = dwrite: crate::win::dwrite::Dwrite;
        Dxgi = dxgi: crate::win::dxgi::Dxgi;
        Hid = hid: crate::win::hid::Hid;
        Imagehlp = imagehlp: crate::win::imagehlp::Imagehlp;
        Mpr = mpr: crate::win::mpr::Mpr;
        Msdmo = msdmo: crate::win::msdmo::Msdmo;
        Msimg32 = msimg32: crate::win::msimg32::Msimg32;
        Msvfw32 = msvfw32: crate::win::msvfw32::Msvfw32;
        Psapi = psapi: crate::win::psapi::Psapi;
        Rpcrt4 = rpcrt4: crate::win::rpcrt4::Rpcrt4;
        Sfc = sfc: crate::win::sfc::Sfc;
        Shcore = shcore: crate::win::shcore::Shcore;
        Usp10 = usp10: crate::win::usp10::Usp10;
        Uxtheme = uxtheme: crate::win::uxtheme::Uxtheme;
        Winhttp = winhttp: crate::win::winhttp::Winhttp;
        X3daudio1_7 = x3daudio1_7: crate::win::x3daudio1_7::X3daudio;
        Xinput1_4 = xinput1_4: crate::win::xinput1_4::Xinput;
    }
    borrowing {
        D3d11 = d3d11;
        Dinput = dinput;
        Xaudio2_8 = xaudio2_8;
        Xaudio2_9 = xaudio2_9;
        Xinput1_3 = xinput1_3;
        Xinput9_1_0 = xinput9_1_0;
    }
}

/// 全ての葉の DLL の一覧。
pub const SHELF: Shelf = Shelf::of::<All>();
