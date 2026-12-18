//! Gives the Windows executable its icon and its name.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/robohelper.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/robohelper.ico")
            .set("ProductName", "RoboHelper")
            .set("FileDescription", "RoboHelper");
        if let Err(error) = resource.compile() {
            panic!("the icon could not be built into the program: {error}");
        }
    }
}
