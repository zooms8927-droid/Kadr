fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        println!(
            "cargo:rustc-link-arg={}\\System32\\pdh.dll",
            std::env::var("SystemRoot").unwrap()
        )
    } else {
        println!("cargo:rustc-link-lib=pdh")
    }
}
