use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let candidate_render = manifest_dir.join("../../build-render");
    let candidate_release = manifest_dir.join("../../build-release");
    let render_build = if candidate_render.join("libhyprlithic_render.a").is_file() {
        candidate_render
    } else if candidate_release.join("libhyprlithic_render.a").is_file() {
        candidate_release
    } else {
        candidate_render
    };
    let lib_dir = render_build.canonicalize().unwrap_or(render_build);

    println!("cargo:rerun-if-changed=build.rs");
    println!(
        "cargo:rerun-if-changed={}",
        lib_dir.join("libhyprlithic_render.a").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        lib_dir.join("libhyprlithic_protocols.a").display()
    );

    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=static=hyprlithic_render");
    println!("cargo:rustc-link-lib=static=hyprlithic_protocols");
    println!("cargo:rustc-link-lib=dylib=stdc++");
    println!("cargo:rustc-link-lib=dylib=wayland-client");
    println!("cargo:rustc-link-lib=dylib=wayland-cursor");
    println!("cargo:rustc-link-lib=dylib=wayland-egl");
    println!("cargo:rustc-link-lib=dylib=EGL");
    println!("cargo:rustc-link-lib=dylib=GLESv2");
    println!("cargo:rustc-link-lib=dylib=xkbcommon");
    println!("cargo:rustc-link-lib=dylib=pangocairo-1.0");
    println!("cargo:rustc-link-lib=dylib=pango-1.0");
    println!("cargo:rustc-link-lib=dylib=harfbuzz");
    println!("cargo:rustc-link-lib=dylib=cairo");
    println!("cargo:rustc-link-lib=dylib=fontconfig");
    println!("cargo:rustc-link-lib=dylib=rsvg-2");
    println!("cargo:rustc-link-lib=dylib=gdk_pixbuf-2.0");
    println!("cargo:rustc-link-lib=dylib=gio-2.0");
    println!("cargo:rustc-link-lib=dylib=gobject-2.0");
    println!("cargo:rustc-link-lib=dylib=glib-2.0");
}
