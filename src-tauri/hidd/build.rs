use std::path::Path;

fn main() {
    let vhid = Path::new("third_party/vhid");
    if !vhid.join(".tag").exists() {
        panic!("driver client headers missing — run scripts/fetch-vhid.sh first");
    }
    let conf = std::fs::read_to_string("../tauri.conf.json").expect("read ../tauri.conf.json");
    let version = conf
        .split("\"version\"")
        .nth(1)
        .and_then(|rest| rest.split('"').nth(1))
        .expect("version in tauri.conf.json");
    println!("cargo:rustc-env=LINKLY_VERSION={version}");
    println!("cargo:rerun-if-changed=../tauri.conf.json");
    cc::Build::new()
        .cpp(true)
        // VirtualHIDDevice 8 uses C++23 library APIs (std::to_underlying).
        .std("c++23")
        .file("shim/vhid_shim.cpp")
        .include(vhid.join("include"))
        .include(vhid.join("vendor-include"))
        .flag("-w")
        .compile("vhid_shim");
    println!("cargo:rerun-if-changed=shim/vhid_shim.cpp");
    println!("cargo:rerun-if-changed=third_party/vhid/.tag");
    println!("cargo:rustc-link-lib=framework=IOKit");
    println!("cargo:rustc-link-lib=framework=CoreFoundation");
    println!("cargo:rustc-link-lib=framework=Security");
}
