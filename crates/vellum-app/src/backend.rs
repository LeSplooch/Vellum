//! Cross-platform GPU backend ordering, GL isolation invariants, present-mode selection,
//! atlas dimension clamping, and error-scoped surface configuration.

use serde::{Deserialize, Serialize};

/// Target operating system / runtime used for GPU backend and presentation policies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetOs {
    Windows,
    Linux,
    MacOs,
    Android,
    Ios,
    Wasm,
    Other,
}

impl TargetOs {
    /// Returns the compile-time target platform.
    pub const fn current() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            Self::Wasm
        }
        #[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
        {
            Self::Windows
        }
        #[cfg(all(not(target_arch = "wasm32"), target_os = "linux"))]
        {
            Self::Linux
        }
        #[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
        {
            Self::MacOs
        }
        #[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
        {
            Self::Android
        }
        #[cfg(all(not(target_arch = "wasm32"), target_os = "ios"))]
        {
            Self::Ios
        }
        #[cfg(not(any(
            target_arch = "wasm32",
            target_os = "windows",
            target_os = "linux",
            target_os = "macos",
            target_os = "android",
            target_os = "ios"
        )))]
        {
            Self::Other
        }
    }
}

/// One isolated `wgpu::Instance` + adapter probe attempt.
///
/// # Windows `SetPixelFormat` Invariant
/// `backends` MUST NEVER combine [`wgpu::Backends::GL`] with [`wgpu::Backends::DX12`] or
/// [`wgpu::Backends::VULKAN`] in a single [`wgpu::Instance`]. On Windows,
/// `wgpu_hal::gles::create_surface` invokes `SetPixelFormat` on the HWND, corrupting
/// DX12/Vulkan swapchains on the same window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuBackendAttempt {
    pub name: &'static str,
    pub backends: wgpu::Backends,
    pub power_preference: wgpu::PowerPreference,
    pub force_fallback_adapter: bool,
    /// When `true`, configures DX12 with `Dx12Compiler::Fxc` so stock Windows machines without
    /// `dxcompiler.dll` initialize reliably.
    pub dx12_fxc: bool,
}

impl GpuBackendAttempt {
    /// Builds the isolated [`wgpu::InstanceDescriptor`] for this probe attempt.
    pub fn instance_descriptor(&self) -> wgpu::InstanceDescriptor {
        let mut desc = wgpu::InstanceDescriptor {
            backends: self.backends,
            ..Default::default()
        };
        if self.dx12_fxc {
            desc.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
        }
        desc
    }

    /// Returns `true` if this attempt violates the GL-isolation invariant by mixing
    /// `Backends::GL` with `Backends::DX12` or `Backends::VULKAN`.
    pub fn violates_gl_isolation(&self) -> bool {
        self.backends.contains(wgpu::Backends::GL)
            && self
                .backends
                .intersects(wgpu::Backends::DX12 | wgpu::Backends::VULKAN)
    }
}

/// Metadata captured when a GPU backend initializes successfully.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuInitInfo {
    pub adapter_name: String,
    pub backend: String,
    pub driver: String,
    pub device_type: String,
    pub format: String,
    pub present_mode: String,
}

/// Structured GPU/surface error telemetry record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GpuErrorEvent {
    pub event: &'static str,
    pub is_error: bool,
    pub error_class: &'static str,
    pub detail: String,
    pub consecutive_errors: u32,
    pub action: &'static str,
}

/// Lifecycle resume/suspend telemetry emitted by the application runner.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResumeTelemetryInfo {
    pub reused_gpu: bool,
    pub resume_ms: f64,
    pub atlas_rows_uploaded: u32,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub scale_factor: f32,
}

/// Selected swapchain presentation mode and maximum queued frame latency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PresentPolicy {
    pub mode: wgpu::PresentMode,
    pub desired_maximum_frame_latency: u32,
}

impl PresentPolicy {
    /// Selects the platform-appropriate presentation policy from advertised surface modes.
    pub fn from_available(available: &[wgpu::PresentMode], target_os: TargetOs) -> Self {
        let (mode, desired_maximum_frame_latency) = select_present_mode(available, target_os);
        Self {
            mode,
            desired_maximum_frame_latency,
        }
    }

    /// Returns `true` when mailbox presentation is selected (requiring explicit frame pacing).
    pub const fn is_mailbox(self) -> bool {
        matches!(self.mode, wgpu::PresentMode::Mailbox)
    }
}

/// Returns the ordered list of isolated GPU backend probe attempts for `target_os`,
/// honoring an optional `WGPU_BACKEND` override (`dx12`, `vulkan`, `metal`, `gl`, `gles`, `warp`).
///
/// Every attempt uses a single backend flag so [`wgpu::Backends::GL`] is never combined
/// with `DX12` or `VULKAN` in the same [`wgpu::Instance`].
pub fn backend_candidates(
    override_env: Option<&str>,
    target_os: TargetOs,
) -> Vec<GpuBackendAttempt> {
    if let Some(raw) = override_env {
        let lower = raw.trim().to_ascii_lowercase();
        if lower == "warp" {
            return vec![GpuBackendAttempt {
                name: "DX12-WARP-env",
                backends: wgpu::Backends::DX12,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: true,
                dx12_fxc: true,
            }];
        }
        let picked = match lower.as_str() {
            "metal" | "mtl" => Some(("Metal-env", wgpu::Backends::METAL, false)),
            "dx12" | "d3d12" => Some(("DX12-env", wgpu::Backends::DX12, true)),
            "vulkan" | "vk" => Some(("Vulkan-env", wgpu::Backends::VULKAN, false)),
            "gl" | "gles" | "opengl" => Some(("GL-env", wgpu::Backends::GL, false)),
            _ => None,
        };
        if let Some((name, backends, dx12_fxc)) = picked {
            return vec![
                GpuBackendAttempt {
                    name,
                    backends,
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    dx12_fxc,
                },
                GpuBackendAttempt {
                    name,
                    backends,
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: false,
                    dx12_fxc,
                },
                GpuBackendAttempt {
                    name,
                    backends,
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: true,
                    dx12_fxc,
                },
            ];
        }
    }

    match target_os {
        TargetOs::Windows => vec![
            GpuBackendAttempt {
                name: "DX12-hp",
                backends: wgpu::Backends::DX12,
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                dx12_fxc: true,
            },
            GpuBackendAttempt {
                name: "DX12-lp",
                backends: wgpu::Backends::DX12,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: true,
            },
            GpuBackendAttempt {
                name: "Vulkan-hp",
                backends: wgpu::Backends::VULKAN,
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "Vulkan-lp",
                backends: wgpu::Backends::VULKAN,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "DX12-WARP",
                backends: wgpu::Backends::DX12,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: true,
                dx12_fxc: true,
            },
            GpuBackendAttempt {
                name: "GL-lp",
                backends: wgpu::Backends::GL,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
        ],
        TargetOs::Android => vec![
            GpuBackendAttempt {
                name: "Vulkan-hp",
                backends: wgpu::Backends::VULKAN,
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "GL-lp",
                backends: wgpu::Backends::GL,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
        ],
        TargetOs::MacOs | TargetOs::Ios => vec![
            GpuBackendAttempt {
                name: "Metal-hp",
                backends: wgpu::Backends::METAL,
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "Metal-lp",
                backends: wgpu::Backends::METAL,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
        ],
        TargetOs::Linux | TargetOs::Other => vec![
            GpuBackendAttempt {
                name: "Vulkan-hp",
                backends: wgpu::Backends::VULKAN,
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "Vulkan-lp",
                backends: wgpu::Backends::VULKAN,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "GL-lp",
                backends: wgpu::Backends::GL,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "Vulkan-sw",
                backends: wgpu::Backends::VULKAN,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: true,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "GL-sw",
                backends: wgpu::Backends::GL,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: true,
                dx12_fxc: false,
            },
        ],
        TargetOs::Wasm => vec![
            GpuBackendAttempt {
                name: "WebGpu-hp",
                backends: wgpu::Backends::BROWSER_WEBGPU,
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
            GpuBackendAttempt {
                name: "GL-lp",
                backends: wgpu::Backends::GL,
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                dx12_fxc: false,
            },
        ],
    }
}

/// Convenience wrapper reading `WGPU_BACKEND` from the process environment for `target_os`.
pub fn backend_candidates_from_env(target_os: TargetOs) -> Vec<GpuBackendAttempt> {
    let env_val = std::env::var("WGPU_BACKEND").ok();
    backend_candidates(env_val.as_deref(), target_os)
}

/// Selects `(PresentMode, desired_maximum_frame_latency)` for `target_os`.
///
/// - Android / iOS / Windows / Wasm: `(Fifo, 2)` for DWM & mobile compositor stability.
/// - Linux / macOS / Other: `Mailbox > FifoRelaxed > Fifo` with latency `1`.
pub fn select_present_mode(
    available: &[wgpu::PresentMode],
    target_os: TargetOs,
) -> (wgpu::PresentMode, u32) {
    match target_os {
        TargetOs::Android | TargetOs::Ios | TargetOs::Windows | TargetOs::Wasm => {
            (wgpu::PresentMode::Fifo, 2)
        }
        TargetOs::Linux | TargetOs::MacOs | TargetOs::Other => {
            let mode = if available.contains(&wgpu::PresentMode::Mailbox) {
                wgpu::PresentMode::Mailbox
            } else if available.contains(&wgpu::PresentMode::FifoRelaxed) {
                wgpu::PresentMode::FifoRelaxed
            } else {
                wgpu::PresentMode::Fifo
            };
            (mode, 1)
        }
    }
}

/// Convenience helper returning a [`PresentPolicy`].
pub fn select_present_policy(
    available: &[wgpu::PresentMode],
    target_os: TargetOs,
) -> PresentPolicy {
    PresentPolicy::from_available(available, target_os)
}

/// Clamps the requested square atlas dimension into `1024..=4096` without exceeding
/// `max_texture_dimension_2d`.
pub fn clamp_atlas_dim(requested: u32, max_texture_dimension_2d: u32) -> u32 {
    let ceiling = max_texture_dimension_2d.min(4096);
    let floor = 1024.min(ceiling);
    requested.clamp(floor, ceiling)
}

/// Computes portable required `wgpu::Limits` matching WebGL2 downlevel baselines
/// expanded to the selected adapter's supported texture resolution limits.
pub fn required_device_limits(adapter_limits: wgpu::Limits) -> wgpu::Limits {
    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter_limits)
}

/// Picks the preferred surface texture format (first sRGB format, else first advertised format).
pub fn select_surface_format(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .or_else(|| formats.first().copied())
}

/// Configures `surface` inside three explicit `wgpu::ErrorFilter` scopes
/// (`Internal`, `OutOfMemory`, `Validation`) so invalid surfaces return `Err` cleanly
/// instead of panicking or leaking unpopped error scopes.
pub fn configure_surface_checked(
    device: &wgpu::Device,
    surface: &wgpu::Surface<'_>,
    config: &wgpu::SurfaceConfiguration,
) -> Result<(), String> {
    device.push_error_scope(wgpu::ErrorFilter::Internal);
    device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(device, config);
    // Always pop all three scopes so a Validation error never leaks OOM/Internal scopes.
    let validation_err = pollster::block_on(device.pop_error_scope());
    let oom_err = pollster::block_on(device.pop_error_scope());
    let internal_err = pollster::block_on(device.pop_error_scope());
    match validation_err.or(oom_err).or(internal_err) {
        Some(e) => Err(e.to_string()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_backend_order_and_strict_gl_isolation_invariant() {
        let win = backend_candidates(None, TargetOs::Windows);
        let names: Vec<&str> = win.iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            vec!["DX12-hp", "DX12-lp", "Vulkan-hp", "Vulkan-lp", "DX12-WARP", "GL-lp"]
        );

        assert_eq!(win[0].backends, wgpu::Backends::DX12);
        assert_eq!(win[0].power_preference, wgpu::PowerPreference::HighPerformance);
        assert!(!win[0].force_fallback_adapter);
        assert!(win[0].dx12_fxc);

        assert_eq!(win[4].backends, wgpu::Backends::DX12);
        assert!(win[4].force_fallback_adapter);
        assert!(win[4].dx12_fxc);

        assert_eq!(win[5].backends, wgpu::Backends::GL);
        assert!(!win[5].dx12_fxc);

        for attempt in &win {
            assert!(
                !attempt.violates_gl_isolation(),
                "GL isolation violated by {:?}",
                attempt
            );
            assert_eq!(
                attempt.backends.bits().count_ones(),
                1,
                "each wgpu::Instance must target a single backend: {:?}",
                attempt
            );
            let desc = attempt.instance_descriptor();
            assert_eq!(desc.backends, attempt.backends);
            if attempt.dx12_fxc {
                assert!(matches!(
                    desc.backend_options.dx12.shader_compiler,
                    wgpu::Dx12Compiler::Fxc
                ));
            }
        }

        // Verify the isolation detector itself catches illegal mixed GL+DX12/Vulkan masks.
        let bad_dx12_gl = GpuBackendAttempt {
            name: "bad",
            backends: wgpu::Backends::DX12 | wgpu::Backends::GL,
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            dx12_fxc: true,
        };
        let bad_vk_gl = GpuBackendAttempt {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..bad_dx12_gl
        };
        assert!(bad_dx12_gl.violates_gl_isolation());
        assert!(bad_vk_gl.violates_gl_isolation());
    }

    #[test]
    fn all_oses_and_env_overrides_preserve_order_and_gl_isolation() {
        // Android
        let android = backend_candidates(None, TargetOs::Android);
        assert_eq!(
            android.iter().map(|c| c.name).collect::<Vec<_>>(),
            vec!["Vulkan-hp", "GL-lp"]
        );

        // macOS & iOS
        for os in [TargetOs::MacOs, TargetOs::Ios] {
            let apple = backend_candidates(None, os);
            assert_eq!(
                apple.iter().map(|c| c.name).collect::<Vec<_>>(),
                vec!["Metal-hp", "Metal-lp"]
            );
            assert!(apple.iter().all(|c| c.backends == wgpu::Backends::METAL));
        }

        // Linux
        let linux = backend_candidates(None, TargetOs::Linux);
        assert_eq!(
            linux.iter().map(|c| c.name).collect::<Vec<_>>(),
            vec!["Vulkan-hp", "Vulkan-lp", "GL-lp", "Vulkan-sw", "GL-sw"]
        );

        // WGPU_BACKEND overrides
        let dx12 = backend_candidates(Some("DX12"), TargetOs::Linux);
        assert_eq!(dx12.len(), 3);
        assert!(dx12.iter().all(|c| c.backends == wgpu::Backends::DX12 && c.dx12_fxc));

        let vk = backend_candidates(Some("  vulkan "), TargetOs::Windows);
        assert_eq!(vk.len(), 3);
        assert!(vk.iter().all(|c| c.backends == wgpu::Backends::VULKAN));

        let mtl = backend_candidates(Some("metal"), TargetOs::Linux);
        assert_eq!(mtl.len(), 3);
        assert!(mtl.iter().all(|c| c.backends == wgpu::Backends::METAL));

        for gl_env in ["gl", "gles", "opengl"] {
            let gl = backend_candidates(Some(gl_env), TargetOs::Windows);
            assert_eq!(gl.len(), 3);
            assert!(gl.iter().all(|c| c.backends == wgpu::Backends::GL));
        }

        let warp = backend_candidates(Some("warp"), TargetOs::Windows);
        assert_eq!(warp.len(), 1);
        assert_eq!(warp[0].backends, wgpu::Backends::DX12);
        assert!(warp[0].force_fallback_adapter);
        assert!(warp[0].dx12_fxc);

        // Unknown override falls back cleanly to target_os order.
        let unknown = backend_candidates(Some("unknown_api"), TargetOs::Android);
        assert_eq!(unknown, android);

        // Exhaustive GL isolation check across every OS and override.
        for os in [
            TargetOs::Windows,
            TargetOs::Linux,
            TargetOs::MacOs,
            TargetOs::Android,
            TargetOs::Ios,
            TargetOs::Wasm,
            TargetOs::Other,
        ] {
            for ov in [
                None,
                Some("dx12"),
                Some("vulkan"),
                Some("metal"),
                Some("gl"),
                Some("gles"),
                Some("warp"),
            ] {
                for attempt in backend_candidates(ov, os) {
                    assert!(
                        !attempt.violates_gl_isolation(),
                        "GL combined with DX12/Vulkan for os={os:?}, ov={ov:?}: {attempt:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn present_mode_selection_and_atlas_clamping() {
        let all = [
            wgpu::PresentMode::Fifo,
            wgpu::PresentMode::FifoRelaxed,
            wgpu::PresentMode::Mailbox,
        ];
        for os in [TargetOs::Android, TargetOs::Ios, TargetOs::Windows] {
            assert_eq!(select_present_mode(&all, os), (wgpu::PresentMode::Fifo, 2));
            assert!(!select_present_policy(&all, os).is_mailbox());
        }

        for os in [TargetOs::Linux, TargetOs::MacOs] {
            assert_eq!(select_present_mode(&all, os), (wgpu::PresentMode::Mailbox, 1));
            assert!(select_present_policy(&all, os).is_mailbox());
            assert_eq!(
                select_present_mode(
                    &[wgpu::PresentMode::Fifo, wgpu::PresentMode::FifoRelaxed],
                    os
                ),
                (wgpu::PresentMode::FifoRelaxed, 1)
            );
            assert_eq!(
                select_present_mode(&[wgpu::PresentMode::Fifo], os),
                (wgpu::PresentMode::Fifo, 1)
            );
            assert_eq!(select_present_mode(&[], os), (wgpu::PresentMode::Fifo, 1));
        }

        // Atlas clamping: 1024..=4096 and <= max_texture_dimension_2d.
        assert_eq!(clamp_atlas_dim(2048, 8192), 2048);
        assert_eq!(clamp_atlas_dim(512, 8192), 1024);
        assert_eq!(clamp_atlas_dim(8192, 16384), 4096);
        assert_eq!(clamp_atlas_dim(4096, 2048), 2048);
        assert_eq!(clamp_atlas_dim(512, 2048), 1024);
        assert_eq!(clamp_atlas_dim(2048, 512), 512);
        assert_eq!(clamp_atlas_dim(2048, 0), 0);

        // Surface format selection prefers sRGB.
        assert_eq!(
            select_surface_format(&[
                wgpu::TextureFormat::Bgra8Unorm,
                wgpu::TextureFormat::Bgra8UnormSrgb,
            ]),
            Some(wgpu::TextureFormat::Bgra8UnormSrgb)
        );
        assert_eq!(
            select_surface_format(&[wgpu::TextureFormat::Rgba8Unorm]),
            Some(wgpu::TextureFormat::Rgba8Unorm)
        );
        assert_eq!(select_surface_format(&[]), None);
    }
}
