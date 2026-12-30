use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let cpp_root = manifest_dir
        .join("../../cpp/render-gles")
        .canonicalize()
        .expect("cpp/render-gles directory must exist");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let cmake_build_dir = out_dir.join("cmake-render-gles");

    println!("cargo:rerun-if-changed={}", cpp_root.join("CMakeLists.txt").display());
    println!("cargo:rerun-if-changed={}", cpp_root.join("include/dock_renderer_core.hpp").display());
    println!("cargo:rerun-if-changed={}", cpp_root.join("src/dock_renderer_core.cpp").display());
    println!("cargo:rerun-if-changed=cpp/dock_renderer_bridge.hpp");
    println!("cargo:rerun-if-changed=cpp/dock_renderer_bridge.cpp");
    println!("cargo:rerun-if-changed=cpp/popup_cairo.hpp");
    println!("cargo:rerun-if-changed=cpp/popup_cairo.cpp");
    println!("cargo:rerun-if-changed=src/lib.rs");

    let profile = env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
    let build_type = if profile == "release" { "Release" } else { "Debug" };

    let status = Command::new("cmake")
        .arg("-S")
        .arg(&cpp_root)
        .arg("-B")
        .arg(&cmake_build_dir)
        .arg(format!("-DCMAKE_BUILD_TYPE={build_type}"))
        .arg("-DDOCK_RENDER_BUILD_TESTS=OFF")
        .status()
        .expect("failed to invoke cmake configure");
    assert!(status.success(), "cmake configure failed for render-gles");

    let status = Command::new("cmake")
        .arg("--build")
        .arg(&cmake_build_dir)
        .arg("--parallel")
        .status()
        .expect("failed to invoke cmake build");
    assert!(status.success(), "cmake build failed for render-gles");

    let wayland_client = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("wayland-client")
        .expect("wayland-client pkg-config missing");
    let wayland_egl = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("wayland-egl")
        .expect("wayland-egl pkg-config missing");
    let egl = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("egl")
        .expect("egl pkg-config missing");
    let glesv2 = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("glesv2")
        .expect("glesv2 pkg-config missing");
    let pangocairo = pkg_config::Config::new()
        .cargo_metadata(false)
        .probe("pangocairo")
        .expect("pangocairo pkg-config missing");

    let mut build = cxx_build::bridge("src/lib.rs");
    build
        .file("cpp/dock_renderer_bridge.cpp")
        .file("cpp/popup_cairo.cpp")
        .include("cpp")
        .include(cpp_root.join("include"))
        .std("c++23")
        .flag_if_supported("-Wall")
        .flag_if_supported("-Wextra")
        .flag_if_supported("-Wpedantic")
        .flag_if_supported("-Werror");

    for lib in [&wayland_client, &wayland_egl, &egl, &glesv2, &pangocairo] {
        for inc in &lib.include_paths {
            build.include(inc);
        }
    }

    build.compile("dock_render_bridge");

    println!("cargo:rustc-link-search=native={}", cmake_build_dir.display());
    println!("cargo:rustc-link-lib=static=dock_render");

    for lib in [wayland_client, wayland_egl, egl, glesv2, pangocairo] {
        for path in lib.link_paths {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
        for name in lib.libs {
            println!("cargo:rustc-link-lib={name}");
        }
    }
}
