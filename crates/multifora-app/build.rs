fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    println!("cargo:rerun-if-changed=windows.manifest");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("../../assets/icon.ico")
            .set("ProductName", "Мультифора")
            .set("FileDescription", "Мультифора")
            .set_manifest_file("windows.manifest");
        resource.compile().expect("Windows application resources");
    }
}
