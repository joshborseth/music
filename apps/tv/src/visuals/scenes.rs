//! Every scene the visuals can show, and what draws it: the one table to
//! add a scene to (with its twin, `SCENES` in `visuals-lab/lab.ts`, in the
//! same order). The director picks from it by energy (`director.rs`); the
//! renderer compiles each entry's shaders and draws them (`gpu.rs`).
//!
//! A scene is a full-screen fragment shader (`shader`), which reads its own
//! last frame as `uPrev`, and then any number of mesh `layers`, drawn in
//! order on top into the same target, so they land in `uPrev` next frame
//! too and leave trails. A layer is a vertex shader that places every
//! vertex from `gl_VertexID` (and `gl_InstanceID`) alone, with no vertex
//! buffers, and a fragment shader that colours it, blended as the layer
//! says. Its cost is the pixels it covers, with a cheap fragment shader:
//! thousands of thin beams cost less than one full-screen pass.
//!
//! A layer's shaders get what a scene's do: `common.glsl`'s uniforms (set
//! the same way, `Renderer::set_music` and `bind_inputs`, `uPrev`
//! included) and `helpers.glsl`. The vertex shader comes after
//! `layer_vertex.glsl` (helpers for placing lines and points) and, with
//! `with_scene`, after the scene's own shader with `LAYER` defined (guard
//! its `main` with `#ifndef LAYER`), so the two can share functions. The
//! fragment shader comes after `layer_fragment.glsl`, which declares
//! `fragColor`. See the shaders of Skyline and Lasers.
//!
//! Some scenes do more, by name: Swarm and Coral simulate first
//! (`sims.rs`), Diorama draws its relief with its own code
//! (`Renderer::draw_diorama`), Montage needs the song's montage.

/// A shader file in `shaders/` and its text.
#[derive(Clone, Copy)]
pub struct Shader {
    pub file: &'static str,
    pub source: &'static str,
}

/// `shader!("silk.glsl")`: the file in `shaders/`, read in when the app
/// compiles.
macro_rules! shader {
    ($file:literal) => {
        Shader {
            file: $file,
            source: include_str!(concat!("shaders/", $file)),
        }
    };
}

/// What a layer's vertices make. GL ES has no wide lines on Mali, so a
/// line is two triangles a vertex shader places (`beam` in
/// `layer_vertex.glsl`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Primitive {
    Triangles,
    TriangleStrip,
    /// `gl_PointSize` pixels across, set by the vertex shader.
    #[allow(dead_code)] // For scenes to come.
    Points,
}

impl Primitive {
    pub const fn gl(self) -> u32 {
        match self {
            Self::Triangles => glow::TRIANGLES,
            Self::TriangleStrip => glow::TRIANGLE_STRIP,
            Self::Points => glow::POINTS,
        }
    }
}

/// How a layer's colour goes onto what is there. The target's alpha is
/// kept as it is in all of them but `Opaque`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Blend {
    /// Replaces it (with `depth`, a solid mesh).
    Opaque,
    /// Adds to it (`ONE, ONE`): light, beams, sparks. Order doesn't matter.
    Add,
    /// Over it by the colour's alpha (`SRC_ALPHA, ONE_MINUS_SRC_ALPHA`).
    #[allow(dead_code)] // For scenes to come.
    Alpha,
    /// Lightens it without passing white (`ONE, ONE_MINUS_SRC_COLOR`).
    #[allow(dead_code)] // For scenes to come.
    Screen,
}

/// A mesh drawn on top of a scene's full-screen pass.
pub struct Layer {
    /// Places each vertex from `gl_VertexID` (and `gl_InstanceID`).
    pub vertex: Shader,
    pub fragment: Shader,
    pub primitive: Primitive,
    /// Vertices an instance, on the TV. The vertex shader reads the count
    /// drawn as `uVertices` (and the instances as `uInstances`).
    pub vertices: i32,
    /// Vertices an instance in a film (`gpu::Quality::Film`), on a desktop
    /// GPU: more, for denser geometry; 0 is the same as `vertices`.
    pub film_vertices: i32,
    /// Copies drawn (`gl_InstanceID` 0 to this − 1); 1 is a plain draw.
    pub instances: i32,
    pub blend: Blend,
    /// Depth-tested against the scene's other depth layers, nearer first
    /// wins (`LESS`), with a depth buffer lent to the target for the
    /// frame; only an `Opaque` layer writes depth. The full-screen pass
    /// writes none, so it is always behind.
    pub depth: bool,
    /// The vertex shader comes after the scene's own shader, with `LAYER`
    /// defined. Never in the fragment shader: a uniform the scene's file
    /// declares is mediump there and highp here, and a program whose two
    /// stages disagree doesn't link.
    pub with_scene: bool,
}

impl Layer {
    /// The vertices an instance drawn, for a film or the TV.
    pub const fn count(&self, film: bool) -> i32 {
        if film && self.film_vertices > 0 {
            self.film_vertices
        } else {
            self.vertices
        }
    }
}

/// A layer with the usual settings: one instance, opaque, no depth, on
/// its own. Change the rest with `..layer(...)`.
pub const fn layer(vertex: Shader, fragment: Shader, primitive: Primitive, vertices: i32) -> Layer {
    Layer {
        vertex,
        fragment,
        primitive,
        vertices,
        film_vertices: 0,
        instances: 1,
        blend: Blend::Opaque,
        depth: false,
        with_scene: false,
    }
}

/// One scene the engine can draw.
pub struct SceneSpec {
    pub name: &'static str,
    /// The music it suits, 0 calm to 1 wild.
    pub energy: f32,
    /// Its full-screen pass. None: the target is cleared to black and only
    /// the layers draw (no trails, and no full-screen cost).
    pub shader: Option<Shader>,
    /// Drawn in order after the full-screen pass, into the same target.
    pub layers: &'static [Layer],
}

/// A scene of one full-screen pass. Add layers with `..scene(...)`.
pub const fn scene(name: &'static str, energy: f32, shader: Shader) -> SceneSpec {
    SceneSpec {
        name,
        energy,
        shader: Some(shader),
        layers: &[],
    }
}

/// Lasers' rig (`lasers.glsl`), a quad (6 vertices) for each: 24 moving
/// heads' beams; the lasers, four emitters of 16 beams and a graphic of 48
/// segments (64 and 192 in a film); 24 lenses and 48 truss lights.
const LASER_HEADS: i32 = 24;
const LASER_QUADS: i32 = 7 * 16;
const LASER_FILM_QUADS: i32 = 7 * 64;
const LASER_LENSES: i32 = 24 + 48;

/// Every scene. The order is the lab's too; nothing else depends on it.
pub const SCENES: &[SceneSpec] = &[
    scene("Swarm", 0.8, shader!("swarm.glsl")),
    scene("Coral", 0.4, shader!("coral.glsl")),
    scene("Diorama", 0.6, shader!("diorama.glsl")),
    // The song's own pictures, cut to the beat (montage.rs): only once the
    // song's montage has loaded (`Renderer::can_draw`).
    scene("Montage", 0.75, shader!("montage.glsl")),
    SceneSpec {
        // A festival rig: the room (haze, trails, truss, floor, crowd),
        // then the beams, the lasers, and the lenses, added.
        layers: &[
            Layer {
                blend: Blend::Add,
                with_scene: true,
                ..layer(
                    shader!("lasers.vert"),
                    shader!("lasers.frag"),
                    Primitive::Triangles,
                    6 * LASER_HEADS,
                )
            },
            Layer {
                blend: Blend::Add,
                with_scene: true,
                film_vertices: 6 * LASER_FILM_QUADS,
                ..layer(
                    shader!("lasers_laser.vert"),
                    shader!("lasers_laser.frag"),
                    Primitive::Triangles,
                    6 * LASER_QUADS,
                )
            },
            Layer {
                blend: Blend::Add,
                with_scene: true,
                ..layer(
                    shader!("lasers_lens.vert"),
                    shader!("lasers_lens.frag"),
                    Primitive::Triangles,
                    6 * LASER_LENSES,
                )
            },
        ],
        ..scene("Lasers", 0.9, shader!("lasers.glsl"))
    },
    SceneSpec {
        // The carved dome, raymarched, then motes in its air seen
        // through the same camera.
        layers: &[Layer {
            blend: Blend::Add,
            with_scene: true,
            film_vertices: 24 * 1024,
            ..layer(
                shader!("mandala_sparks.vert"),
                shader!("mandala_sparks.frag"),
                Primitive::Points,
                24 * 48,
            )
        }],
        ..scene("Mandala", 0.7, shader!("mandala.glsl"))
    },
    SceneSpec {
        // The floor, the orbits, the fence, and the sun, then the hits to
        // come as points in the same 3D world, blended over it so a planet
        // hides what is behind: `SUBS` for each row of the score and part
        // (the body, a snare's tail, a hat's sparks, the lead's ribbon).
        layers: &[Layer {
            blend: Blend::Alpha,
            with_scene: true,
            film_vertices: 4 * 128 * 20,
            ..layer(
                shader!("orrery.vert"),
                shader!("orrery.frag"),
                Primitive::Points,
                4 * 128 * 4,
            )
        }],
        ..scene("Orrery", 0.65, shader!("orrery.glsl"))
    },
    SceneSpec {
        // The sky, the moon, and the wet streets; then the towers, three
        // faces of a box (18 vertices) a lot, solid and depth-tested: 14
        // rows of 2 × 10 lots on the TV, 32 of 2 × 14 in a film with 6
        // boxes a lot (`ROWS`, `SIDE`, `BOXES` in skyline.glsl); then the
        // searchlights (10), a beacon a lot, a street lamp each side a
        // row, and the melody's ribbon (48), laid over by alpha behind the
        // towers in front (added, a red light over a blue face turned pink).
        layers: &[
            Layer {
                with_scene: true,
                depth: true,
                film_vertices: 18 * 6 * 32 * 2 * 14,
                ..layer(
                    shader!("skyline.vert"),
                    shader!("skyline.frag"),
                    Primitive::Triangles,
                    18 * 14 * 2 * 10,
                )
            },
            Layer {
                with_scene: true,
                depth: true,
                blend: Blend::Alpha,
                film_vertices: 6 * (10 + 32 * 2 * 14 + 2 * 32 + 48),
                ..layer(
                    shader!("skyline_lights.vert"),
                    shader!("skyline_lights.frag"),
                    Primitive::Triangles,
                    6 * (10 + 14 * 2 * 10 + 2 * 14 + 48),
                )
            },
        ],
        ..scene("Skyline", 0.78, shader!("skyline.glsl"))
    },
    scene("Marble", 0.15, shader!("marble.glsl")),
    scene("Fractal", 0.86, shader!("fractal.glsl")),
    SceneSpec {
        // The hall, its gates and walls; then the melody's ribbon (a
        // strip of 2 × 96 vertices, 2 × 320 in a film), over it (added, a
        // cover hue over white glass turned pastel); then the panes a
        // landing breaks the walls into (a quad each: 96, 400 in a film),
        // over it.
        layers: &[
            Layer {
                blend: Blend::Alpha,
                with_scene: true,
                film_vertices: 2 * 320,
                ..layer(
                    shader!("nave.vert"),
                    shader!("nave.frag"),
                    Primitive::TriangleStrip,
                    2 * 96,
                )
            },
            Layer {
                blend: Blend::Alpha,
                with_scene: true,
                film_vertices: 6 * 400,
                ..layer(
                    shader!("nave_panes.vert"),
                    shader!("nave_panes.frag"),
                    Primitive::Triangles,
                    6 * 96,
                )
            },
        ],
        ..scene("Nave", 0.8, shader!("nave.glsl"))
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_has_its_shaders() {
        let mut names = std::collections::HashSet::new();
        for spec in SCENES {
            assert!(names.insert(spec.name), "{} twice", spec.name);
            assert!((0.0..=1.0).contains(&spec.energy), "{}", spec.name);
            assert!(
                spec.shader.is_some() || !spec.layers.is_empty(),
                "{} draws nothing",
                spec.name
            );
            for shader in spec.shader.iter().chain(
                spec.layers
                    .iter()
                    .flat_map(|layer| [&layer.vertex, &layer.fragment]),
            ) {
                assert!(
                    shader.source.trim().len() > 20,
                    "{}: {} is empty",
                    spec.name,
                    shader.file
                );
            }
            if let Some(shader) = &spec.shader {
                assert!(
                    shader.file.starts_with(&spec.name.to_lowercase()),
                    "{} vs {}",
                    shader.file,
                    spec.name
                );
            }
        }
    }

    #[test]
    fn layers_draw_whole_shapes_and_not_too_many() {
        for spec in SCENES {
            for layer in spec.layers {
                let name = format!("{} {}", spec.name, layer.vertex.file);
                assert!(layer.vertex.file.ends_with(".vert"), "{name}");
                assert!(layer.fragment.file.ends_with(".frag"), "{name}");
                assert!(layer.instances >= 1, "{name}");
                assert!(layer.film_vertices >= 0, "{name}");
                for (film, most) in [(false, 1 << 20), (true, 1 << 24)] {
                    let vertices = layer.count(film);
                    match layer.primitive {
                        Primitive::Triangles => assert!(
                            vertices >= 3 && vertices % 3 == 0,
                            "{name}: {vertices} vertices"
                        ),
                        Primitive::TriangleStrip => assert!(vertices >= 3, "{name}"),
                        Primitive::Points => assert!(vertices >= 1, "{name}"),
                    }
                    // Past this, a TV's vertex work alone takes the frame
                    // (and a film's, a desktop GPU's).
                    let total = i64::from(vertices) * i64::from(layer.instances);
                    assert!(total <= most, "{name}: {total} vertices");
                }
                // A layer that shares the scene's functions needs a scene.
                assert!(!layer.with_scene || spec.shader.is_some(), "{name}");
                if layer.with_scene
                    && let Some(shader) = &spec.shader
                {
                    assert!(
                        shader.source.contains("#ifndef LAYER"),
                        "{}: guard its main with #ifndef LAYER",
                        shader.file
                    );
                }
            }
        }
    }
}
