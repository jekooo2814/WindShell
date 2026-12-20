use std::{env, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=native/taskbar.cpp");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let source =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("native/taskbar.cpp");
    let tool = cc::Build::new()
        .cpp(true)
        .cargo_metadata(false)
        .get_compiler();
    let status = tool
        .to_command()
        .current_dir(out)
        .args([
            "/nologo",
            "/std:c++20",
            "/EHsc",
            "/permissive-",
            "/O2",
            "/MT",
            "/LD",
            "/bigobj",
            "/guard:cf",
            "/Fe:windbar-taskbar.dll",
        ])
        .arg(source)
        .args([
            "/link",
            "/EXPORT:DllGetClassObject",
            "/EXPORT:DllCanUnloadNow",
            "/guard:cf",
            "/DYNAMICBASE",
            "/NXCOMPAT",
            "windowsapp.lib",
            "user32.lib",
            "ole32.lib",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "taskbar module build failed");
}
