//! Use the stock i686 guest builder for the isolated native evidence PE.

use std::error::Error;
use std::fs;
use std::path::Path;

use sake_guestbuild::{compile, import_library, link_exe, resources};

fn main() -> Result<(), Box<dyn Error>> {
    let output = std::env::args_os().nth(1).ok_or("missing output directory")?;
    let output = Path::new(&output);
    let guest = Path::new("guest");
    let name = "metrics_loadstring_outcomes_capture";

    // Keep the normal import definitions untouched on this capture-only branch.
    let mut user = fs::read_to_string(guest.join("user32.def"))?;
    if !user.lines().any(|line| line == "GetSystemMetrics@4") {
        return Err("missing GetSystemMetrics import".into());
    }
    if !user.lines().any(|line| line == "LoadStringW@16") {
        user.push_str("\nLoadStringW@16\n");
    }
    let user_def = output.join("capture-user32.def");
    fs::write(&user_def, user)?;
    let kernel_lib = output.join("kernel32.lib");
    let user_lib = output.join("user32.lib");
    import_library(&guest.join("kernel32.def"), &kernel_lib)?;
    import_library(&user_def, &user_lib)?;
    let object = compile(guest, output, name)?;
    let resource = resources(guest, output, name)?.ok_or("missing string resource")?;
    link_exe(&[object, resource], &[kernel_lib, user_lib], &output.join(format!("{name}.exe")), &[])?;
    Ok(())
}
