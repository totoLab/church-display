// libvosk is not on crates.io: point VOSK_LIB_DIR at the folder holding
// libvosk.so (Linux) or libvosk.dll + libvosk.lib (Windows), from
// https://github.com/alphacep/vosk-api/releases
fn main() {
    println!("cargo:rerun-if-env-changed=VOSK_LIB_DIR");
    if let Ok(dir) = std::env::var("VOSK_LIB_DIR") {
        println!("cargo:rustc-link-search=native={dir}");
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
        }
    }
}
