local home_dir = os.getenv("HOME")
local path_old = os.getenv("PATH") or "/usr/local/bin:/usr/bin:/bin"
if not string.find(path_old, home_dir .. "/.local/bin", 1, true) then
    hl.env("PATH", home_dir .. "/.local/bin:" .. path_old)
end

-- Global NVIDIA PRIME offload is disabled so Hyprland, Xwayland, QuickShell, and Kitty
-- run natively on the AMD Radeon 680M iGPU. Offload specific apps via ~/.local/bin/nvidia-offload.
-- hl.env("__NV_PRIME_RENDER_OFFLOAD", "1")
-- hl.env("__GLX_VENDOR_LIBRARY_NAME", "nvidia")
-- hl.env("__VK_LAYER_NV_optimus", "NVIDIA_only")
-- hl.env("VK_DRIVER_FILES", "/usr/share/vulkan/icd.d/nvidia_icd.json")
-- hl.env("LIBVA_DRIVER_NAME", "nvidia")
-- hl.env("NVD_BACKEND", "direct")
hl.env("TERMINAL", home_dir .. "/.local/bin/kitty")
hl.env("FILE_MANAGER", "nautilus")
