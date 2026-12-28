// SPDX-License-Identifier: MIT
//! For the browser (feature `webgl`): the extended graphics' shaders (`src/gpu/effects.wgsl`, the only
//! source of them) as GLSL for WebGL2, translated by naga, wgpu's own translator.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "webgl")]
    webgl::translate();
}

#[cfg(feature = "webgl")]
mod webgl {
    use naga::back::glsl;
    use naga::ShaderStage;
    use std::fmt::Write;

    /// The passes' entry points in the order of `effects::ENTRIES`; the first three draw triangles.
    const ENTRIES: [&str; 9] = [
        "fs_info",
        "fs_light",
        "fs_water",
        "fs_shade",
        "fs_shade_smooth",
        "fs_halve",
        "fs_double",
        "fs_whole",
        "fs_lit",
    ];

    pub fn translate() {
        const FROM: &str = "src/gpu/effects.wgsl";
        println!("cargo:rerun-if-changed={FROM}");
        let source = std::fs::read_to_string(FROM).expect("the shaders");
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("the shaders are valid");
        let options = glsl::Options {
            version: glsl::Version::new_gles(300),
            // The pictures are upside down there, and the depth is put right by the shaders.
            writer_flags: glsl::WriterFlags::empty(),
            ..Default::default()
        };
        // An entry point's GLSL, its uniform block's name, its textures' names by binding.
        let make = |entry: &str, stage: ShaderStage| {
            let mut text = String::new();
            let pipeline = glsl::PipelineOptions {
                shader_stage: stage,
                entry_point: entry.into(),
                multiview: None,
            };
            let names = glsl::Writer::new(
                &mut text,
                &module,
                &info,
                &options,
                &pipeline,
                naga::proc::BoundsCheckPolicies::default(),
            )
            .and_then(|mut w| w.write())
            .unwrap_or_else(|e| panic!("{entry}: {e}"));
            let block = names.uniforms.values().next().cloned().unwrap_or_default();
            let mut textures = vec![String::new(); 6];
            for (name, m) in &names.texture_mapping {
                let binding = module.global_variables[m.texture].binding.as_ref();
                // (6 and 7 are the samplers, 8 the sixth texture.)
                let b = binding.expect("a binding").binding as usize;
                textures[if b == 8 { 5 } else { b - 1 }].clone_from(name);
            }
            (text, block, textures)
        };
        let mut out = String::from("const GLSL: [Program; 9] = [\n");
        for (i, entry) in ENTRIES.into_iter().enumerate() {
            let vertex = if i < 3 { "vs_draw" } else { "vs_full" };
            let (vs, vb, _) = make(vertex, ShaderStage::Vertex);
            let (fs, fb, textures) = make(entry, ShaderStage::Fragment);
            writeln!(
                out,
                "Program {{ vertex: {vs:?}, fragment: {fs:?}, names: {:?} }},",
                format!("{vb},{fb},{}", textures.join(","))
            )
            .expect("text");
        }
        out.push_str("];\n");
        let to = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("glsl.rs");
        std::fs::write(to, out).expect("glsl.rs");
    }
}
