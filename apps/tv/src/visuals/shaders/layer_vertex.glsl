// Comes after common.glsl and helpers.glsl in every mesh layer's vertex
// shader (scenes.rs). Everything in a vertex shader is highp (common.glsl
// sets it, and it costs little here: a layer has thousands of vertices,
// not a million pixels), so clocks and positions need no marking.
//
// A layer has no vertex buffers: each vertex works out where it goes from
// `gl_VertexID` (and `gl_InstanceID`) and the uniforms and textures every
// scene reads. Texture reads here take the base level (`texture` works,
// as `textureLod(…, 0.0)`).
//
// GL ES has no wide lines on a TV's Mali, so a line is a thin quad: six
// vertices, two triangles (`beam`). Keep one at least a pixel and a half
// across (`pixels(1.5)`), or it breaks into dashes as it moves.

// The vertices an instance this draw has, and the instances: a film
// (`FILM`) may draw more than the TV (`Layer::film_vertices`), so work
// out shares of the whole from these, not from a constant.
uniform int uVertices;
uniform int uInstances;

// Where a point in centered coordinates (y -0.5 to 0.5 up the picture, x
// keeping the aspect, as `centered()` in a fragment shader) goes.
vec4 placed(vec2 p) {
  return vec4(p.x * 2.0 * uRes.y / uRes.x, p.y * 2.0, 0.0, 1.0);
}

// `n` pixels, in centered coordinates.
float pixels(float n) {
  return n / uRes.y;
}

// Corner `i` (0 to 5) of a quad drawn as two triangles: x along (0 or 1),
// y across (-1 or 1).
vec2 quadCorner(int i) {
  int c = i < 3 ? i : i - 2;
  return vec2(float(c & 1), float(c >> 1) * 2.0 - 1.0);
}

// Vertex `i` (0 to 5) of a line from `a` to `b`, `width` across, all in
// centered coordinates. `uv` says how far along it the vertex is (0 to 1)
// and across it (-1 to 1), for the fragment shader to soften its edges.
vec2 beam(vec2 a, vec2 b, float width, int i, out vec2 uv) {
  uv = quadCorner(i);
  vec2 d = b - a;
  vec2 n = vec2(-d.y, d.x) / max(length(d), 1e-5);
  return mix(a, b, uv.x) + n * (uv.y * 0.5 * width);
}

// Nowhere: a vertex of a shape not drawn this frame. All of its vertices
// here make it empty, so it costs no pixels.
const vec4 NOWHERE = vec4(2.0, 2.0, 2.0, 1.0);
