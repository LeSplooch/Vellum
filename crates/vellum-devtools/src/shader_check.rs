//! Pure-safe-Rust WGSL / WebGL2 / GLSL ES 3.00 / ARM Mali S0032 / inter-stage component
//! budget validator powered by `naga`.

use naga::back::glsl;
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, ShaderStage, TypeInner, VectorSize};

use crate::protocol::{AuditSeverity, ShaderCheckReport, ShaderDiagnostic, ShaderEntryBudget};

/// Vellum's recommended inter-stage scalar component ceiling (`<= 30`, leaving headroom under 31).
pub const MAX_INTER_STAGE_COMPONENTS_RECOMMENDED: u32 = 30;
/// Hard GLES3 / WebGL2 downlevel adapter inter-stage scalar component ceiling.
pub const MAX_INTER_STAGE_COMPONENTS_WEBGL2: u32 = 31;

/// Validates a WGSL shader string for:
/// 1. WGSL syntax and `naga` validation
/// 2. Vertex -> Fragment inter-stage scalar component budget (`<= 30`, hard limit `31`)
/// 3. WebGL2 / GLSL ES 3.00 compilation for every vertex & fragment entry point
/// 4. ARM Mali GLSL ES 3.00 `S0032` unsafe inline array detection (`float[`, `vec2[`, etc.)
pub fn check_wgsl_source(name: &str, wgsl_src: &str) -> ShaderCheckReport {
    let mut diagnostics = Vec::new();
    let module = match wgsl::parse_str(wgsl_src) {
        Ok(m) => m,
        Err(e) => {
            diagnostics.push(ShaderDiagnostic {
                severity: AuditSeverity::Error,
                rule: "wgsl_parse".into(),
                message: e.emit_to_string(wgsl_src),
                line: None,
            });
            return ShaderCheckReport {
                shader_name: name.into(),
                valid_wgsl: false,
                valid_webgl2_glsl: false,
                mali_s0032_safe: false,
                within_component_budget: false,
                entry_budgets: Vec::new(),
                diagnostics,
            };
        }
    };

    let info = match Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module) {
        Ok(info) => info,
        Err(e) => {
            diagnostics.push(ShaderDiagnostic {
                severity: AuditSeverity::Error,
                rule: "wgsl_validate".into(),
                message: format!("{e}"),
                line: None,
            });
            return ShaderCheckReport {
                shader_name: name.into(),
                valid_wgsl: false,
                valid_webgl2_glsl: false,
                mali_s0032_safe: false,
                within_component_budget: false,
                entry_budgets: Vec::new(),
                diagnostics,
            };
        }
    };

    let mut entry_budgets = Vec::new();
    let mut within_component_budget = true;
    let mut valid_webgl2_glsl = true;
    let mut mali_s0032_safe = true;

    for ep in &module.entry_points {
        if ep.stage == ShaderStage::Vertex {
            let components = count_vertex_output_components(&module, ep);
            let within = components <= MAX_INTER_STAGE_COMPONENTS_RECOMMENDED;
            if !within {
                within_component_budget = false;
                let severity = if components > MAX_INTER_STAGE_COMPONENTS_WEBGL2 {
                    AuditSeverity::Error
                } else {
                    AuditSeverity::Warning
                };
                diagnostics.push(ShaderDiagnostic {
                    severity,
                    rule: "inter_stage_budget".into(),
                    message: format!(
                        "Vertex entry '{}' exports {} inter-stage scalar components (Vellum target <= {}, WebGL2/GLES3 hard max = {}). Pack fields with pack2x16float / u32 lanes.",
                        ep.name,
                        components,
                        MAX_INTER_STAGE_COMPONENTS_RECOMMENDED,
                        MAX_INTER_STAGE_COMPONENTS_WEBGL2
                    ),
                    line: None,
                });
            }
            entry_budgets.push(ShaderEntryBudget {
                entry_point: ep.name.clone(),
                inter_stage_components: components,
                recommended_limit: MAX_INTER_STAGE_COMPONENTS_RECOMMENDED,
                hard_webgl2_limit: MAX_INTER_STAGE_COMPONENTS_WEBGL2,
                within_budget: within,
            });
        }

        if matches!(ep.stage, ShaderStage::Vertex | ShaderStage::Fragment) {
            let options = glsl::Options {
                version: glsl::Version::Embedded {
                    version: 300,
                    is_webgl: true,
                },
                writer_flags: glsl::WriterFlags::ADJUST_COORDINATE_SPACE
                    | glsl::WriterFlags::FORCE_POINT_SIZE,
                ..Default::default()
            };
            let pipeline_options = glsl::PipelineOptions {
                shader_stage: ep.stage,
                entry_point: ep.name.clone(),
                multiview: None,
            };
            let mut glsl_out = String::new();
            match glsl::Writer::new(
                &mut glsl_out,
                &module,
                &info,
                &options,
                &pipeline_options,
                naga::proc::BoundsCheckPolicies::default(),
            ) {
                Ok(mut writer) => {
                    if let Err(e) = writer.write() {
                        valid_webgl2_glsl = false;
                        diagnostics.push(ShaderDiagnostic {
                            severity: AuditSeverity::Error,
                            rule: "webgl2_glsl_emit".into(),
                            message: format!(
                                "GLSL ES 3.00 emission failed for '{}' ({:?}): {e}",
                                ep.name, ep.stage
                            ),
                            line: None,
                        });
                    } else {
                        for (line_no, text) in find_mali_unsafe_array_lines(&glsl_out) {
                            mali_s0032_safe = false;
                            diagnostics.push(ShaderDiagnostic {
                                severity: AuditSeverity::Error,
                                rule: "mali_s0032_array".into(),
                                message: format!(
                                    "Entry '{}' emitted Mali-unsafe GLSL ES 3.00 array expression (triggers S0032 on Mali-G715): {}",
                                    ep.name,
                                    text.trim()
                                ),
                                line: Some(line_no),
                            });
                        }
                    }
                }
                Err(e) => {
                    valid_webgl2_glsl = false;
                    diagnostics.push(ShaderDiagnostic {
                        severity: AuditSeverity::Error,
                        rule: "webgl2_glsl_init".into(),
                        message: format!(
                            "GLSL ES 3.00 writer init failed for '{}' ({:?}): {e}",
                            ep.name, ep.stage
                        ),
                        line: None,
                    });
                }
            }
        }
    }

    ShaderCheckReport {
        shader_name: name.into(),
        valid_wgsl: true,
        valid_webgl2_glsl,
        mali_s0032_safe,
        within_component_budget,
        entry_budgets,
        diagnostics,
    }
}

/// Validates all three built-in Vellum shaders (`sdf.wgsl`, `tex.wgsl`, `fx.wgsl`).
pub fn check_builtin_shaders() -> Vec<ShaderCheckReport> {
    const BUILTINS: &[(&str, &str)] = &[
        ("sdf.wgsl", include_str!("../../vellum-render/src/sdf.wgsl")),
        ("tex.wgsl", include_str!("../../vellum-render/src/tex.wgsl")),
        ("fx.wgsl", include_str!("../../vellum-render/src/fx.wgsl")),
    ];
    BUILTINS
        .iter()
        .map(|(name, src)| check_wgsl_source(name, src))
        .collect()
}

fn count_vertex_output_components(module: &naga::Module, ep: &naga::EntryPoint) -> u32 {
    let Some(ref result) = ep.function.result else {
        return 0;
    };
    if let Some(Binding::Location { .. }) = result.binding {
        return type_scalar_components(module, result.ty);
    }
    if let TypeInner::Struct { members, .. } = &module.types[result.ty].inner {
        let mut total = 0u32;
        for m in members {
            if matches!(m.binding, Some(Binding::Location { .. })) {
                total = total.saturating_add(type_scalar_components(module, m.ty));
            }
        }
        return total;
    }
    0
}

fn type_scalar_components(module: &naga::Module, ty: naga::Handle<naga::Type>) -> u32 {
    match &module.types[ty].inner {
        TypeInner::Scalar(_) => 1,
        TypeInner::Vector { size, .. } => match size {
            VectorSize::Bi => 2,
            VectorSize::Tri => 3,
            VectorSize::Quad => 4,
        },
        TypeInner::Matrix { columns, rows, .. } => {
            let c = match columns {
                VectorSize::Bi => 2,
                VectorSize::Tri => 3,
                VectorSize::Quad => 4,
            };
            let r = match rows {
                VectorSize::Bi => 2,
                VectorSize::Tri => 3,
                VectorSize::Quad => 4,
            };
            c * r
        }
        _ => 4,
    }
}

fn find_mali_unsafe_array_lines(glsl_src: &str) -> Vec<(usize, String)> {
    const PATTERNS: &[&str] = &[
        "float[", "vec2[", "vec3[", "vec4[", "mat2[", "mat3[", "mat4[", "int[", "uint[",
        "ivec2[", "ivec3[", "ivec4[", "uvec2[", "uvec3[", "uvec4[",
    ];
    glsl_src
        .lines()
        .enumerate()
        .filter_map(|(idx, line)| {
            if PATTERNS.iter().any(|p| line.contains(p)) {
                Some((idx + 1, line.to_string()))
            } else {
                None
            }
        })
        .collect()
}
