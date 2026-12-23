fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" {
        if target_env == "msvc" {
            for flag in [
                "/SUBSYSTEM:WINDOWS",
                "/ENTRY:mainCRTStartup",
                "/NODEFAULTLIB",
                "/OPT:REF",
                "/OPT:ICF",
                "/MERGE:.rdata=.text",
                "/DEBUG:NONE",
                "/EMITPOGOPHASEINFO",
            ] {
                println!("cargo:rustc-link-arg-bin=mongodog={flag}");
            }
        } else if target_env == "gnu" {
            for flag in [
                "-nostdlib",
                "-Wl,--subsystem,windows",
                "-Wl,-e,mainCRTStartup",
                "-Wl,--gc-sections",
                "-s",
            ] {
                println!("cargo:rustc-link-arg-bin=mongodog={flag}");
            }
        }
    }
}
