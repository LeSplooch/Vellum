//! Regression tests verifying all built-in Vellum WGSL shaders translate cleanly
//! to WebGL2 / GLSL ES 3.00 and avoid ARM Mali's `S0032` array-precision compiler bug.
//!
//! ARM Mali GLSL ES 3.00 drivers (e.g. Pixel 9 Mali-G715 via Chromium/Brave WebGL2)
//! reject local/inline array constructors in fragment shaders such as:
//!   `0:536: S0032: no default precision defined for variable 'vec2[3]'`
//! even when `precision highp float;` is declared at the top of the shader.

use naga::back::glsl;
use naga::front::wgsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};

const SHADERS: &[(&str, &str)] = &[
    ("sdf.wgsl", include_str!("../src/sdf.wgsl")),
    ("tex.wgsl", include_str!("../src/tex.wgsl")),
    ("fx.wgsl", include_str!("../src/fx.wgsl")),
];

fn compile_to_webgl2_glsl(name: &str, wgsl_src: &str, stage: naga::ShaderStage, entry: &str) -> String {
    let module = wgsl::parse_str(wgsl_src)
        .unwrap_or_else(|e| panic!("WGSL parse failed for {name}: {}", e.emit_to_string(wgsl_src)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("WGSL validation failed for {name}: {e}"));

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
        shader_stage: stage,
        entry_point: entry.to_string(),
        multiview: None,
    };

    let mut out = String::new();
    let mut writer = glsl::Writer::new(
        &mut out,
        &module,
        &info,
        &options,
        &pipeline_options,
        naga::proc::BoundsCheckPolicies::default(),
    )
    .unwrap_or_else(|e| panic!("GLSL writer init failed for {name} ({entry}): {e}"));
    writer
        .write()
        .unwrap_or_else(|e| panic!("GLSL write failed for {name} ({entry}): {e}"));
    out
}

/// Detects GLSL ES 3.00 array declarations or constructors (`float[N]`, `vec2[N]`, etc.)
/// that fail on ARM Mali GLSL ES 3.00 compilers with
/// `S0032: no default precision defined for variable '<type>[<N>]'`.
fn find_mali_unsafe_array_lines(glsl_src: &str) -> Vec<(usize, String)> {
    const PATTERNS: &[&str] = &[
        "float[", "vec2[", "vec3[", "vec4[", "mat2[", "mat3[", "mat4[",
        "int[", "uint[", "ivec2[", "ivec3[", "ivec4[", "uvec2[", "uvec3[", "uvec4[",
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

fn validate_with_glslang_if_available(name: &str, stage: naga::ShaderStage, glsl_src: &str) {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let stage_arg = match stage {
        naga::ShaderStage::Vertex => "vert",
        naga::ShaderStage::Fragment => "frag",
        _ => return,
    };
    let Ok(mut child) = Command::new("glslangValidator")
        .args(["--stdin", "-S", stage_arg])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(glsl_src.as_bytes());
    }
    let output = child.wait_with_output().expect("wait glslangValidator");
    assert!(
        output.status.success(),
        "glslangValidator rejected {name} ({stage_arg}):\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn all_builtin_shaders_compile_to_webgl2_glsl_without_mali_s0032_arrays() {
    for &(name, src) in SHADERS {
        for &(stage, entry) in &[
            (naga::ShaderStage::Vertex, "vs_main"),
            (naga::ShaderStage::Fragment, "fs_main"),
        ] {
            let glsl_src = compile_to_webgl2_glsl(name, src, stage, entry);
            assert!(
                glsl_src.starts_with("#version 300 es"),
                "{name} ({entry}) must emit #version 300 es"
            );
            let bad_lines = find_mali_unsafe_array_lines(&glsl_src);
            assert!(
                bad_lines.is_empty(),
                "{name} ({entry}) emitted Mali-unsafe GLSL ES 3.00 array type(s) \
                 (triggers S0032: no default precision defined):\n{}",
                bad_lines
                    .iter()
                    .map(|(ln, text)| format!("  line {ln}: {text}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            validate_with_glslang_if_available(name, stage, &glsl_src);
        }
    }
}
