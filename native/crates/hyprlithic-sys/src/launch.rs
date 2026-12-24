use std::env;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

const NVIDIA_VARS: &[(&str, &str)] = &[
    ("__NV_PRIME_RENDER_OFFLOAD", "1"),
    ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
    ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
    ("VK_DRIVER_FILES", "/usr/share/vulkan/icd.d/nvidia_icd.json"),
    ("LIBVA_DRIVER_NAME", "nvidia"),
    ("NVD_BACKEND", "direct"),
];

const UNSET_IGPU_VARS: &[&str] = &[
    "__NV_PRIME_RENDER_OFFLOAD",
    "__GLX_VENDOR_LIBRARY_NAME",
    "__VK_LAYER_NV_optimus",
    "VK_DRIVER_FILES",
    "LIBVA_DRIVER_NAME",
    "NVD_BACKEND",
];

/// Multicall exec replacement for local/bin/{nvidia-offload,kitty,firefox,brave,google-chrome,blender,antigravity,wine-launcher}.
pub fn exec_profile(profile: &str, args: &[String]) -> Result<(), String> {
    match profile {
        "nvidia-offload" => {
            if args.is_empty() {
                return Err("usage: nvidia-offload <command> [args...]".to_string());
            }
            let mut cmd = Command::new(&args[0]);
            cmd.args(&args[1..]);
            for (k, v) in NVIDIA_VARS {
                cmd.env(k, v);
            }
            Err(format!("exec failed: {}", cmd.exec()))
        }
        "kitty" => {
            let mut cmd = Command::new("/usr/bin/kitty");
            cmd.args(args);
            for k in UNSET_IGPU_VARS {
                cmd.env_remove(k);
            }
            Err(format!("exec failed: {}", cmd.exec()))
        }
        "firefox" => exec_nvidia("/snap/bin/firefox", &[], args),
        "brave" => exec_nvidia("/snap/bin/brave", &[], args),
        "blender" => exec_nvidia("/snap/bin/blender", &[], args),
        "google-chrome" | "google-chrome-stable" => {
            exec_nvidia("/usr/bin/google-chrome-stable", &[], args)
        }
        "antigravity" => {
            let home = env::var("HOME").unwrap_or_default();
            let bin = format!("{home}/.local/opt/antigravity/Antigravity-x64/antigravity");
            exec_nvidia(&bin, &["--no-sandbox"], args)
        }
        "wine-launcher" => {
            let mut cmd = Command::new("/usr/bin/wine");
            cmd.env_remove("EGL_PLATFORM");
            cmd.env("__NV_PRIME_RENDER_OFFLOAD", "1");
            cmd.env("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
            cmd.env("__VK_LAYER_NV_optimus", "NVIDIA_only");
            cmd.env("VK_DRIVER_FILES", "/usr/share/vulkan/icd.d/nvidia_icd.json");
            cmd.env(
                "__EGL_VENDOR_LIBRARY_FILENAMES",
                "/usr/share/glvnd/egl_vendor.d/10_nvidia.json",
            );
            cmd.args(["start", "/unix"]);
            if let Some(first) = args.first()
                && Path::new(first).exists()
                && let Ok(canon) = std::fs::canonicalize(first)
            {
                if let Some(parent) = canon.parent() {
                    let _ = env::set_current_dir(parent);
                }
                cmd.arg(canon);
                cmd.args(&args[1..]);
            } else {
                cmd.args(args);
            }
            Err(format!("exec failed: {}", cmd.exec()))
        }
        other => Err(format!("unknown launch profile: {other}")),
    }
}

fn exec_nvidia(bin: &str, extra_prefix: &[&str], args: &[String]) -> Result<(), String> {
    let mut cmd = Command::new(bin);
    cmd.args(extra_prefix);
    cmd.args(args);
    for (k, v) in NVIDIA_VARS {
        cmd.env(k, v);
    }
    Err(format!("exec failed for {bin}: {}", cmd.exec()))
}
