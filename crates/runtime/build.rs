//! Links PHP statically when `NATIVELLA_PHP_LIB_DIR` points to a directory
//! holding `libphp.a` and the static libraries it needs: always on mobile,
//! where there is no system PHP, and on the desktop for applications that
//! must run without PHP installed (castor static-php:build, see
//! docs/development.md).
//!
//! ext-php-rs already asks for `-lphp`: without that variable, desktop builds
//! link the libphp of the system.
//!
//! With `NATIVELLA_ICU_STUB_DIR` too, the directory of ICU's stub data
//! library, `libicudata_stub.a`, it links that one in the place of
//! `libicudata.a`: the executable carries ICU's data apart (see
//! crates/nativella/src/icu_data.rs).

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=NATIVELLA_PHP_LIB_DIR");
    println!("cargo:rerun-if-env-changed=NATIVELLA_ICU_STUB_DIR");
    println!("cargo:rustc-check-cfg=cfg(nativella_static_php)");
    println!("cargo:rustc-check-cfg=cfg(nativella_icu_data_apart)");

    let target_os = env::var("CARGO_CFG_TARGET_OS").expect("Cargo sets the target OS.");
    let mobile = target_os == "android" || target_os == "ios";

    let lib_dir = match env::var("NATIVELLA_PHP_LIB_DIR") {
        Ok(lib_dir) => lib_dir,
        Err(_) if mobile => panic!(
            "Building for {target_os} needs NATIVELLA_PHP_LIB_DIR: the directory of a static libphp.a, see docs/mobile.md."
        ),
        Err(_) => return,
    };
    let lib_dir = Path::new(&lib_dir);
    assert!(
        lib_dir.join("libphp.a").is_file(),
        "{} holds no libphp.a.",
        lib_dir.display()
    );
    println!("cargo:rerun-if-changed={}", lib_dir.display());

    println!("cargo:rustc-cfg=nativella_static_php");
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=static=php");

    // Every other static library of the build: they are the dependencies of
    // its extensions, and the linker only takes what libphp uses.
    let mut libraries: Vec<String> = fs::read_dir(lib_dir)
        .unwrap_or_else(|error| panic!("Cannot list {}: {error}", lib_dir.display()))
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let library = name.strip_prefix("lib")?.strip_suffix(".a")?;

            (library != "php").then(|| library.to_owned())
        })
        .collect();
    libraries.sort();
    let icu_stub_dir = env::var_os("NATIVELLA_ICU_STUB_DIR");
    if libraries.iter().any(|library| library == "icuuc") {
        if let Some(stub_dir) = &icu_stub_dir {
            icu_binding(lib_dir);
            let stub_dir = Path::new(stub_dir);
            assert!(
                stub_dir.join("libicudata_stub.a").is_file(),
                "{} holds no libicudata_stub.a.",
                stub_dir.display()
            );
            println!("cargo:rerun-if-changed={}", stub_dir.display());
            println!("cargo:rustc-link-search=native={}", stub_dir.display());
            println!("cargo:rustc-link-lib=static=icudata_stub");
            println!("cargo:rustc-cfg=nativella_icu_data_apart");
            libraries.retain(|library| library != "icudata");
        }
    } else {
        assert!(
            icu_stub_dir.is_none(),
            "NATIVELLA_ICU_STUB_DIR is set, but {} holds no ICU.",
            lib_dir.display()
        );
    }
    for library in libraries {
        println!("cargo:rustc-link-lib=static={library}");
    }

    // The libraries of the system that PHP is linked with (spc-config, on the
    // desktop). The C++ library too, for intl and ICU, which are C++:
    // libstdc++ on Linux, which WebKitGTK loads anyway, libc++ on macOS and
    // iOS, the one of the NDK on Android. On Linux, the linker drops it when
    // nothing uses it (--as-needed). On iOS, Xcode links the app: the Xcode
    // project names them too (IOS_SYSTEM_LIBRARIES in .castor/mobile.php).
    let system: &[&str] = match target_os.as_str() {
        "android" => {
            link_android_cpp();
            &["dl", "m"]
        }
        "linux" => &["dl", "m", "pthread", "resolv", "rt", "stdc++", "util"],
        "ios" => {
            link_apple_frameworks();
            &["c++", "resolv"]
        }
        "macos" => {
            link_apple_frameworks();
            &["c++", "resolv"]
        }
        _ => &[],
    };
    for library in system {
        println!("cargo:rustc-link-lib={library}");
    }
}

/// The C++ library of the NDK, in the application library: Android has none
/// to share, and the application has no other C++ code, which would need the
/// shared one (libc++_shared.so in the APK) for both to share a single copy.
/// Not bundled into the rlib of this crate: the linker of the application
/// finds both archives in the sysroot of the NDK.
fn link_android_cpp() {
    for library in ["c++_static", "c++abi"] {
        println!("cargo:rustc-link-lib=static:-bundle={library}");
    }
}

/// ICU names its functions after its major version, `udata_setCommonData_79`:
/// the binding of the one this build links, for icu::set_common_data().
fn icu_binding(lib_dir: &Path) {
    let header = lib_dir.join("../include/unicode/uvernum.h");
    let header = fs::read_to_string(&header)
        .unwrap_or_else(|error| panic!("Cannot read {}: {error}", header.display()));
    let major = header
        .lines()
        .find_map(|line| line.strip_prefix("#define U_ICU_VERSION_MAJOR_NUM "))
        .expect("uvernum.h defines U_ICU_VERSION_MAJOR_NUM.")
        .trim();
    let out_dir = env::var("OUT_DIR").expect("Cargo sets OUT_DIR.");
    fs::write(
        Path::new(&out_dir).join("icu.rs"),
        format!(
            "unsafe extern \"C\" {{\n    #[link_name = \"udata_setCommonData_{major}\"]\n    fn udata_setCommonData(data: *const std::ffi::c_void, status: *mut i32);\n}}\n"
        ),
    )
    .expect("OUT_DIR is writable.");
}

fn link_apple_frameworks() {
    for framework in ["CoreFoundation", "Security", "SystemConfiguration"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
