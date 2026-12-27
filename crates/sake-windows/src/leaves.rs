//! 実行に入れる葉の DLL ([`sake::win::leaf`]) の一覧と、その状態。
//!
//! 葉の DLL を足すときは、`win/dlls.rs` の `leaf` に名前を、ここに状態と表を足す。状態は、プロセスごとに持つもの (`own`) か、全てのプロセスで一つのもの
//! (`shared`) のどちらかに書く。user32 と gdi32 の状態は、葉の DLL も一緒に借りるので、別に持つ ([`Desk`])。

use core::any::Any;
use sake_ordered::BTreeMap;

use kome::ProcessId;

use sake::win::api::Dll;
use sake::win::gui::Gui;
use sake_user32::desk::Desk;
use sake::win::leaf::{Leaf, Leaves, Lender, Shelf, by_name};
use sake_save::Save;
use sake::win::handles::SocketKey;
use sake_save::shape::{Shape, Shapes};

/// 一覧の一行は `名前 = 欄: モジュール;`。モジュールは、葉の DLL の定め ([`sake::win::leaf::leaf`]) の作る `LEAF` と `State` を持つ。`borrowing` は、他の DLL の状態か [`Desk`] で動く DLL。
macro_rules! leaves {
    (
        own { $($own:ident = $own_at:ident: $($own_in:ident)::+;)* }
        shared { $($shared:ident = $shared_at:ident: $($shared_in:ident)::+;)* }
        borrowing { $($other:ident = $($other_in:ident)::+;)* }
    ) => {
        /// プロセスごとに持つ状態。
        #[derive(Debug, Default)]
        struct Own {
            $($own_at: $($own_in)::+::State,)*
        }

        /// 全てのプロセスで一つの状態。
        #[derive(Debug, Default)]
        struct Shared {
            $($shared_at: $($shared_in)::+::State,)*
        }

        by_name!(Own { $($own = $own_at;)* });
        by_name!(Shared { $($shared = $shared_at;)* });

        /// 本体と全ての葉の DLL の関数の一覧。
        pub const SHELF: Shelf = Shelf::new(LEAVES, sake_wow::STEPS);

        const LEAVES: &[&Leaf] = &[$(&$($own_in)::+::LEAF,)* $(&$($shared_in)::+::LEAF,)* $(&$($other_in)::+::LEAF,)*];

        /// 書いた続きの形。続きを持つ葉の DLL ごとに、DLL と形。
        #[must_use]
        pub fn continuations(shapes: &Shapes) -> Vec<(Dll, Shape)> {
            [
                $((Dll::$own, $($own_in)::+::next_shape(shapes)),)*
                $((Dll::$shared, $($shared_in)::+::next_shape(shapes)),)*
                $((Dll::$other, $($other_in)::+::next_shape(shapes)),)*
            ]
            .into_iter()
            .filter_map(|(dll, shape)| Some((dll, shape?)))
            .collect()
        }

        /// 全ての葉の DLL の状態。
        #[derive(Debug, Default, Save)]
        struct Parts {
            #[save(1)]
            // `Own` は全ての DLL の状態を持つので大きい。
            own: BTreeMap<ProcessId, Box<Own>>,
            #[save(2)]
            shared: Shared,
        }

        /// 土台の外にある、全ての DLL の状態。
        #[derive(Debug, Default, Save)]
        pub struct All {
            #[save(1)]
            parts: Parts,
            /// user32 と gdi32 の状態。
            #[save(2)]
            desk: Desk,
        }

        impl All {
            /// 全てのプロセスで一つの通信の表。
            pub const fn network(&mut self) -> &mut sake_services::sakenet::Sakenet {
                &mut self.parts.shared.sakenet
            }
        }

        impl Leaves for All {
            fn split(&mut self) -> (&mut dyn Lender, &mut dyn Gui) {
                (&mut self.parts, &mut self.desk)
            }

            fn gui(&self) -> &dyn Gui {
                &self.desk
            }

            fn shelf(&self) -> Shelf {
                SHELF
            }

            fn build(&self) -> &'static str {
                crate::trace::BUILD
            }
        }

        impl Lender for Parts {
            fn lend(&mut self, process: ProcessId, dll: Dll) -> Option<&mut dyn Any> {
                match dll {
                    $(Dll::$own => Some(&mut self.own.entry(process).or_default().$own_at),)*
                    $(Dll::$shared => Some(&mut self.shared.$shared_at),)*
                    _ => None,
                }
            }

            #[flux_rs::trusted(reason = "Flux が Box の値を持つ対応表の entry で落ちる")]
            fn lend_two(&mut self, process: ProcessId, (first, second): (Dll, Dll)) -> Option<(&mut dyn Any, &mut dyn Any)> {
                let own = self.own.entry(process).or_default();
                let (mut one, mut two): (Option<&mut dyn Any>, Option<&mut dyn Any>) = (None, None);
                $(if first == Dll::$own {
                    one = Some(&mut own.$own_at);
                } else if second == Dll::$own {
                    two = Some(&mut own.$own_at);
                })*
                $(if first == Dll::$shared {
                    one = Some(&mut self.shared.$shared_at);
                } else if second == Dll::$shared {
                    two = Some(&mut self.shared.$shared_at);
                })*
                one.zip(two)
            }

            fn forget(&mut self, process: ProcessId) -> Vec<sake::win::leaf::Bell> {
                self.own.remove(&process);
                self.shared.sakenet.ended(process)
            }

            fn socket_dropped(&mut self, process: ProcessId, socket: SocketKey) -> Vec<sake::win::leaf::Bell> {
                self.shared.sakenet.closed((process, socket))
            }
        }
    };
}

leaves! {
    own {
        Gdiplus = gdiplus: sake_gdiplus;
        Appcore = appcore: sake_services::appcore;
        Bcrypt = bcrypt: sake_advapi32::bcrypt;
        Ncrypt = ncrypt: sake_advapi32::ncrypt;
        Bcryptprimitives = bcryptprimitives: sake_advapi32::bcryptprimitives;
        Userenv = userenv: sake_advapi32::userenv;
        Avrt = avrt: sake_media::avrt;
        Combase = combase: sake_services::combase;
        Comdlg32 = comdlg32: sake_display::comdlg32;
        Cabinet = cabinet: sake_services::cabinet;
        Crypt32 = crypt32: sake_services::crypt32;
        Wintrust = wintrust: sake_services::wintrust;
        Comctl32 = comctl32: sake_comctl32;
        D2d1 = d2d1: sake_dxgi::d2d1;
        D3d12 = d3d12: sake_d3d12::d3d12;
        D3d8 = d3d8: sake_d3d9::d3d8;
        D3d9 = d3d9: sake_d3d9::d3d9;
        D3dcompiler = d3dcompiler: sake_d3d12::d3dcompiler;
        D3dx9 = d3dx9: sake_d3d12::d3dx9;
        Ddraw = ddraw: sake_ddraw::ddraw;
        Dinput8 = dinput8: sake_input::dinput8;
        Dnsapi = dnsapi: sake_services::dnsapi;
        Dsound = dsound: sake_dsound;
        Dwmapi = dwmapi: sake_display::dwmapi;
        Dwrite = dwrite: sake_dwrite;
        Dxgi = dxgi: sake_dxgi::dxgi;
        Hid = hid: sake_input::hid;
        Imagehlp = imagehlp: sake_services::imagehlp;
        Mpr = mpr: sake_services::mpr;
        Opengl32 = opengl32: sake_opengl32;
        Oleaut32 = oleaut32: sake_oleaut32;
        Msdmo = msdmo: sake_media::msdmo;
        Msacm32 = msacm32: sake_msacm32;
        Msimg32 = msimg32: sake_display::msimg32;
        Msvfw32 = msvfw32: sake_media::msvfw32;
        Psapi = psapi: sake_services::psapi;
        Rpcrt4 = rpcrt4: sake_services::rpcrt4;
        Sfc = sfc: sake_services::sfc;
        Quartz = quartz: sake_quartz;
        Shcore = shcore: sake_display::shcore;
        Usp10 = usp10: sake_display::usp10;
        Uxtheme = uxtheme: sake_display::uxtheme;
        Shlwapi = shlwapi: sake_shlwapi;
        Version = version: sake_services::version;
        Windowscodecs = windowscodecs: sake_windowscodecs;
        Winhttp = winhttp: sake_services::winhttp;
        X3daudio1_7 = x3daudio1_7: sake_media::x3daudio1_7;
        Shell32 = shell32: sake_services::shell32;
        Winmm = winmm: sake_winmm;
        Ws2_32 = ws2_32: sake_services::ws2_32;
        Xinput1_4 = xinput1_4: sake_input::xinput1_4;
        Xaudio2_9 = xaudio2_9: sake_media::xaudio2_9;
    }
    shared {
        Advapi32 = advapi32: sake_advapi32;
        Imm32 = imm32: sake_input::imm32;
        Wtsapi32 = wtsapi32: sake_services::wtsapi32;
        Sakenet = sakenet: sake_services::sakenet;
    }
    borrowing {
        Kernel32 = sake_kernel32;
        Sake = sake_kernel32::sakecrt;
        Ole32 = sake_ole32;
        Ole32 = sake_user32::dragdrop;
        Sakequartz = sake_quartz::host;
        Sakecomctl32 = sake_comctl32::host;
        Gdi32 = sake_gdi32;
        User32 = sake_user32;
        Sakeuser32 = sake_user32::host;
        D3d10 = sake_dxgi::d3d10;
        Glu32 = sake_opengl32::glu;
        D3d101 = sake_dxgi::d3d10_1;
        D3d11 = sake_dxgi::d3d11;
        Dinput = sake_input::dinput;
        Xaudio2_7 = sake_media::xaudio2_7;
        Xaudio2_8 = sake_media::xaudio2_8;
        Xinput1_3 = sake_input::xinput1_3;
        Xinput9_1_0 = sake_input::xinput9_1_0;
    }
}

#[cfg(test)]
mod tests {
    use super::{All, Own, SHELF, Shape, Shapes, Shared};
    use sake_save::{LoadError, Save, Writer, read, read_with, write};

    /// 名前と中身の区切りを並べたもの。
    struct Chunks<'a>(&'a [(&'a str, &'a [u8])]);

    impl Save for Chunks<'_> {
        fn save(&self, out: &mut Writer) {
            for (name, body) in self.0 {
                out.chunk(|out| String::from(*name).save(out));
                out.chunk(|out| body.to_vec().save(out));
            }
        }

        fn load(_: sake_save::Input<'_>) -> Result<Self, LoadError> {
            Err(LoadError::Malformed)
        }

        fn shape(_: &Shapes) -> Shape {
            Shape::Text
        }
    }

    /// imm32 の初めの状態の区切り (保存の先頭の印と版の後)。
    fn imm32() -> Vec<u8> {
        write(&Shared::default().imm32).split_off(5)
    }

    #[test]
    fn a_save_without_a_dll_starts_it_fresh() {
        assert!(read::<Shared>(&write(&Chunks(&[]))).is_ok());
        assert!(read::<Shared>(&write(&Chunks(&[("imm32", &imm32())]))).is_ok());
    }

    #[test]
    fn a_dll_that_is_unknown_or_written_twice_is_refused() {
        let load = |parts: &[(&str, &[u8])]| read::<Shared>(&write(&Chunks(parts))).err();
        assert_eq!(load(&[("nosuch", &[])]), Some(LoadError::Newer));
        assert_eq!(load(&[("gdiplus", &[])]), Some(LoadError::Newer), "プロセスごとの DLL");
        let state = imm32();
        assert_eq!(load(&[("imm32", &state), ("imm32", &state)]), Some(LoadError::Malformed));
    }

    #[test]
    fn every_dll_comes_back() {
        let saved = write(&Own::default());
        assert_eq!(read_with::<Own>(&saved, &[&SHELF]).map(|back| write(&back)), Ok(saved));
        let saved = write(&All::default());
        assert_eq!(read_with::<All>(&saved, &[&SHELF]).map(|back| write(&back)), Ok(saved));
    }
}
