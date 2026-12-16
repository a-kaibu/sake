//! Build only the i386 progress-control observation fixture with the shared guest builder.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake_guestbuild::{compile, import_library, link_exe, resources};

fn build(out: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|error| error.to_string())?;
    let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest");
    let mut libs = Vec::new();
    // Temporary fixture imports only, not declarations about the Sake runtime.
    let kernel_def = out.join("kernel32.def");
    let mut kernel_exports = std::fs::read_to_string(guest.join("kernel32.def")).map_err(|error| error.to_string())?;
    if !kernel_exports.lines().any(|line| line.trim() == "GetModuleHandleExW@12") {
        kernel_exports.push_str("\nGetModuleHandleExW@12\n");
    }
    std::fs::write(&kernel_def, kernel_exports).map_err(|error| error.to_string())?;
    let kernel = out.join("kernel32.lib");
    import_library(&kernel_def, &kernel)?;
    libs.push(kernel);
    let user = "RegisterClassExW@4\nDefWindowProcW@16\nGetClassInfoExW@12\nCreateWindowExW@48\nSendMessageW@16\nDestroyWindow@4";
    for (dll, exports) in [("user32", user), ("comctl32", "InitCommonControlsEx@4")] {
        let def = out.join(format!("{dll}.def"));
        let lib = out.join(format!("{dll}.lib"));
        std::fs::write(&def, format!("LIBRARY {dll}.dll\nEXPORTS\n{exports}\n")).map_err(|error| error.to_string())?;
        import_library(&def, &lib)?;
        libs.push(lib);
    }
    let name = "capture_progress";
    let obj = compile(&guest, out, name)?;
    let res = resources(&guest, out, name)?.ok_or_else(|| "Missing v6 manifest resource".to_owned())?;
    link_exe(&[obj, res], &libs, &out.join(format!("{name}.exe")), &[])
}

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [out] = args.as_slice() else {
        eprintln!("usage: capture_progress <output-directory>");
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
