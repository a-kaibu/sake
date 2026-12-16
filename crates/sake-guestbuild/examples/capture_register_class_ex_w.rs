//! Build only the neutral i386 Windows class-registration observation.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake_guestbuild::{compile, import_library, link_exe};

fn build(out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|error| error.to_string())?;
    let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest");
    // The import lists only describe the isolated native probe, not Sake's runtime API.
    let mut libs = Vec::new();
    let kernel = "GetCommandLineA@0\nGetModuleHandleW@4\nGetStdHandle@4\nWriteFile@20\nExitProcess@4\nSetLastError@4\nGetLastError@0";
    let user = "RegisterClassExW@4\nRegisterClassA@4\nGetClassInfoExW@12\nGetClassInfoA@12\nDefWindowProcW@16\nDefWindowProcA@16";
    for (dll, names) in [("kernel32", kernel), ("user32", user)] {
        let definition = out.join(format!("capture_{dll}.def"));
        let library = out.join(format!("capture_{dll}.lib"));
        std::fs::write(&definition, format!("LIBRARY {dll}.dll\nEXPORTS\n{names}\n")).map_err(|error| error.to_string())?;
        import_library(&definition, &library)?;
        libs.push(library);
    }
    let name = "capture_register_class_ex_w";
    let obj = compile(&guest, out, name)?;
    link_exe(&[obj], &libs, &out.join(format!("{name}.exe")), &[])
}

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [out] = args.as_slice() else {
        eprintln!("usage: capture_register_class_ex_w <output-directory>");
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
