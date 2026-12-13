// DIORAMA: the album cover as a world. The server guesses how near each
// part of the cover is (Depth Anything V2, `uDepth`), and the cover is
// raised by it into a stage of cut-out flats (the backdrop, the middle,
// the subject, what stands nearest), lit by a raking key light that casts
// the subject's shadow on what is behind it, with glints, a black-and-white
// cover's greys turned to chrome, the far flats sunk in a dark haze. The camera cuts to a
// new shot every four bars and flies slowly into the picture while it
// holds; a build peels the flats apart and tightens on the subject; the
// landing punches out wide and low and blows the flats apart (and on a
// drop or a big landing, while it shows alone, shatters the picture: its
// shards fly at you and fall back into place over two bars).
//
// The music, each part its own thing: the kick throws the nearest flat at
// you and dollies in; the snare sends a ring through the relief and snaps
// the roll; the hi-hats strike glints off it; the bass swells the middle
// and the foundation, deepens the relief, and rocks the camera; the lead
// melody swings the key light (so the shadows follow the tune), sweeps a
// spotlight across, and lifts the camera with its pitch; the score's
// coming kicks roll forward through the flats, each bumping as a kick
// passes its depth, the nearest as it plays.
//
// The relief is a mesh (`diorama.vert`, `diorama.frag`), drawn with a
// depth buffer, since shards cross each other. Whole, it covers the whole
// picture: past the cover's edges the cover goes on as its mirror image,
// curving away into the haze. While it shatters (in a film always), this
// file's `main` paints the backdrop behind it, only where it left the
// picture empty (the engine draws it at the far plane with the depth test
// on): between the shards, and past the panorama's far ends.
// The mesh's vertex shader includes this file, with `DIORAMA_MESH`
// defined, for what the two share. The base camera is worked out once a
// frame (diorama.rs); the shots go on top of it in diorama.vert.

// The cover's depth, row by row from the top like `uCover`, near bright.
uniform sampler2D uDepth;
// The camera: the picture's projection and view, and the eye's place,
// with how far it has swung round (radians) in w.
uniform mat4 uDioramaView;
uniform vec4 uDioramaEye;
// The shatter: how far through it (0 to 1 over the two bars after a drop)
// and how hard (0 when no drop has landed lately).
uniform vec2 uDioramaShatter;
// The cover's tone (`diorama::cover_tone`): how much to open up for a
// dark cover, and how black-and-white it is (its greys are then metal).
uniform highp vec2 uDioramaCover;

// How far the nearest part of the cover stands out; the cover is 2 across.
const float RELIEF = 0.62;

// The cover's depth at `uv` (y up), `lod` mip levels down. Past its edges
// the edge itself runs on.
float depthAt(highp vec2 uv, float lod) {
  highp vec2 at = clamp(uv, 0.0, 1.0);
  return textureLod(uDepth, vec2(at.x, 1.0 - at.y), lod).r;
}

// Which flat a depth belongs to, 0 (the backdrop) to 3 (the nearest),
// stepping smoothly between. diorama.frag has a copy; keep them alike.
float flats(float d) {
  return smoothstep(0.37, 0.43, d) + smoothstep(0.59, 0.65, d) + smoothstep(0.79, 0.85, d);
}

// The backdrop's colors at `p` (centered, y up, as `centered()`), the
// camera swung round by `yaw`: the cover itself far off in the dark, read
// once, dim (a blur of it would mix its hues into ones it lacks: red and
// blue stripes into a grey-teal murk), drawn out sideways so its lettering
// never reads (backwards or not), a little darker up high; and a
// soft light of the same colors behind where the cover hangs, which flares
// as it shatters. The panorama fades into this.
vec3 dioramaSky(highp vec2 p, highp float yaw) {
  float up = clamp(p.y + 0.5, 0.0, 1.0);
  vec3 far = cover(vec2(0.5 - yaw * 0.3 + p.x * 0.1, 0.5 + p.y * 0.8));
  vec3 color = far * (0.38 - 0.12 * up);
  float shatter = uDioramaShatter.y * smoothstep(0.0, 0.05, uDioramaShatter.x)
    * (1.0 - smoothstep(0.2, 0.9, uDioramaShatter.x));
  highp vec2 q = p + vec2(yaw * 0.3, 0.0);
  float behind = exp(-dot(q, q) * 3.0);
  color += far * behind * (0.05 + 0.05 * uBass + 0.5 * shatter);
  return color;
}

#ifndef DIORAMA_MESH
void main() {
  highp vec2 p = centered();
  highp float yaw = uDioramaEye.w;
  vec3 color = dioramaSky(p, yaw);
  // Dust: a speck in some cells of a grid that slides as the camera swings,
  // so the void behind the picture has depth too.
  highp vec2 g = (p + vec2(yaw * 0.5, -uTime * 0.004)) * 20.0;
  highp vec2 cell = floor(g);
  vec2 random = textureLod(uNoise, (cell + 0.5) / 256.0, 0.0).rg;
  vec2 at = fract(g) - 0.5 - (random - 0.5) * 0.6;
  float speck = smoothstep(0.1, 0.0, length(at)) * step(0.88, random.x);
  // They twinkle with the hi-hats.
  color += uColorA * 1.6 * speck * (0.12 + 0.3 * uHat);
  fragColor = vec4(color, 1.0);
}
#endif
