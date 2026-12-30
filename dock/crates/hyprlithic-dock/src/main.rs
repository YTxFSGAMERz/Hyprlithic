use dock_ipc::{parse_ctl_command, send_ctl_command};
use dock_render_ffi::{GlassMaterial, IconStyle};
use dock_wayland::{DockEdge, DockRunConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut cfg = DockRunConfig::default();

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "ctl" => {
                let raw = args
                    .next()
                    .ok_or("usage: hyprlithic-dock ctl <minimize-active|restore-last|reveal|hide|toggle|status|quit>")?;
                let cmd = parse_ctl_command(&raw).ok_or_else(|| {
                    format!(
                        "unknown ctl command '{raw}' (use minimize-active|restore-last|reveal|hide|toggle|status|quit)"
                    )
                })?;
                let reply = send_ctl_command(cmd)?;
                println!("{reply}");
                return Ok(());
            }
            "--smoke-test" => cfg.smoke_test = true,
            "--always-visible" => cfg.always_visible = true,
            "--reveal-on-start" => cfg.reveal_on_start = true,
            "--bounce-demo" => cfg.bounce_demo = true,
            "--edge" => {
                if let Some(val) = args.next() {
                    cfg.edge = Some(DockEdge::parse(&val).ok_or_else(|| {
                        format!("invalid edge '{val}' (use bottom|left|right|top)")
                    })?);
                }
            }
            "--material" => {
                if let Some(val) = args.next() {
                    let mat = match val.to_ascii_lowercase().as_str() {
                        "regular" => GlassMaterial::Regular,
                        "clear" => GlassMaterial::Clear,
                        "tinted" => GlassMaterial::Tinted,
                        "solid" => GlassMaterial::Solid,
                        _ => return Err(format!("invalid material '{val}'").into()),
                    };
                    cfg.material = Some(mat);
                }
            }
            "--icon-style" => {
                if let Some(val) = args.next() {
                    let style = match val.to_ascii_lowercase().as_str() {
                        "default" => IconStyle::Default,
                        "dark" => IconStyle::Dark,
                        "clear-light" => IconStyle::ClearLight,
                        "clear-dark" => IconStyle::ClearDark,
                        "tinted-light" => IconStyle::TintedLight,
                        "tinted-dark" => IconStyle::TintedDark,
                        _ => return Err(format!("invalid icon-style '{val}'").into()),
                    };
                    cfg.icon_style = Some(style);
                }
            }
            "--help" | "-h" => {
                println!(
                    "hyprlithic-dock [options]\n\
                     hyprlithic-dock ctl <minimize-active|restore-last|reveal|hide|toggle|status|quit>\n\
                     \x20 --edge <bottom|left|right|top>     Override anchor edge from dock.toml\n\
                     \x20 --material <clear|regular|tinted|solid>\n\
                     \x20 --icon-style <default|dark|clear-light|clear-dark|tinted-light|tinted-dark>\n\
                     \x20 --always-visible                   Override autohide to stay visible\n\
                     \x20 --reveal-on-start                  Start revealed instead of pill-only\n\
                     \x20 --bounce-demo                      Bounce first icon on startup\n\
                     \x20 --smoke-test                       Verify Phase 4 zones, trash, popup, ctl, 6 styles, fullscreen"
                );
                return Ok(());
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    dock_wayland::run(cfg)
}
