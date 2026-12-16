//! Build the native i386 owner-lookup probe and its ordinary guest DLL.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake_guestbuild::{compile, import_library, link_dll, link_exe};

fn build(out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|error| error.to_string())?;
    let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest");
    let kernel_def = out.join("capture_kernel32.def");
    let kernel_lib = out.join("capture_kernel32.lib");
    // These imports describe Windows for the observation only.
    let exports = "LIBRARY kernel32.dll\nEXPORTS\nGetCommandLineA@0\nGetStdHandle@4\nWriteFile@20\nExitProcess@4\n\
        GetModuleHandleW@4\nGetModuleHandleExW@12\nGetProcAddress@8\nGetLastError@0\nSetLastError@4\n\
        VirtualAlloc@16\nVirtualFree@12\n";
    std::fs::write(&kernel_def, exports).map_err(|error| error.to_string())?;
    import_library(&kernel_def, &kernel_lib)?;
    let image = "capture_owner_image";
    let image_obj = compile(&guest, out, image)?;
    let image_dll = out.join(format!("{image}.dll"));
    let image_lib = out.join(format!("{image}.lib"));
    link_dll(&[image_obj], &[], &guest.join(format!("{image}.def")), &image_dll, &image_lib, &["/base:0x10000000"])?;
    let exe = "capture_module_owner";
    let exe_obj = compile(&guest, out, exe)?;
    link_exe(&[exe_obj], &[kernel_lib, image_lib], &out.join(format!("{exe}.exe")), &[])
}

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [out] = args.as_slice() else {
        eprintln!("usage: capture_module_owner <output-directory>");
        return ExitCode::FAILURE;
    };
    match build(out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
