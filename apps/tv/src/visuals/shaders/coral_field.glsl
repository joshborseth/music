// CORAL's reef as a picture the scene can read smoothly: the
// reaction-diffusion's state (integer, read a texel at a time) turned into
// an 8-bit texture the GPU filters, at `FIELD_SCALE` (coral.rs) times the
// grid each way. Each pixel is a cubic B-spline of the 4 × 4 texels round
// it, so the reef the scene flies over is smooth where the camera comes
// close (a plain filter would show the grid as facets), and the slope comes
// from the same curve, so the light follows the shape exactly. The reef
// repeats: its edges wrap round, as the reaction's do.
//
// Red is how high the coral stands (0 to 1), kept as its square root so
// the 8 bits step finely near the floor (`coral.glsl` squares it back),
// green the food left around it, blue and alpha how steeply it rises across and up, per grid texel
// (0.5 is flat; `coral.glsl` reads them back).

precision highp usampler2D;
uniform usampler2D uState;

// Pixels a grid texel, each way: in a film `FILM_FIELD_SCALE` (coral.rs,
// which sizes the picture by whether this asks for it); live, where the
// TV's GPU can't spare four times the reads, the grid's own size.
#ifdef FILM
uniform float uCoralFieldScale;
#define FIELD_SCALE uCoralFieldScale
#else
const float FIELD_SCALE = 1.0;
#endif

// The B-spline's four weights at `t` (0 to 1), and their slopes.
vec4 bspline(float t) {
  float s = 1.0 - t;
  return vec4(s * s * s, 3.0 * t * t * t - 6.0 * t * t + 4.0, -3.0 * t * t * t + 3.0 * t * t + 3.0 * t + 1.0, t * t * t) / 6.0;
}
vec4 bsplineSlope(float t) {
  float s = 1.0 - t;
  return vec4(-0.5 * s * s, 1.5 * t * t - 2.0 * t, -1.5 * t * t + t + 0.5, 0.5 * t * t);
}

vec2 chemicals(ivec2 texel, ivec2 side) {
  return uintBitsToFloat(texelFetch(uState, (texel + side) % side, 0).xy);
}

// The chemicals at a texel and at its four neighbours, round the edges
// by a comparison each, not an integer remainder (slow on a TV's GPU).
vec2 stateAt(ivec2 texel) {
  return uintBitsToFloat(texelFetch(uState, texel, 0).xy);
}
vec2 neighbours(ivec2 texel, ivec2 side, out vec2 left, out vec2 right, out vec2 down, out vec2 above) {
  left = stateAt(ivec2(texel.x == 0 ? side.x - 1 : texel.x - 1, texel.y));
  right = stateAt(ivec2(texel.x == side.x - 1 ? 0 : texel.x + 1, texel.y));
  down = stateAt(ivec2(texel.x, texel.y == 0 ? side.y - 1 : texel.y - 1));
  above = stateAt(ivec2(texel.x, texel.y == side.y - 1 ? 0 : texel.y + 1));
  return stateAt(texel);
}

void main() {
  ivec2 side = textureSize(uState, 0);
#ifdef FILM
  // Where this pixel is on the grid, in texels (centres at whole numbers).
  highp vec2 at = gl_FragCoord.xy / FIELD_SCALE - 0.5;
  highp vec2 base = floor(at);
  vec2 t = at - base;
  vec4 wx = bspline(t.x), wy = bspline(t.y);
  vec4 dx = bsplineSlope(t.x), dy = bsplineSlope(t.y);
  ivec2 corner = ivec2(base) - 1;
  vec2 value = vec2(0.0);
  float across = 0.0, up = 0.0;
  for (int j = 0; j < 4; j++) {
    for (int i = 0; i < 4; i++) {
      vec2 c = chemicals(corner + ivec2(i, j), side);
      value += c * (wx[i] * wy[j]);
      across += c.y * (dx[i] * wy[j]);
      up += c.y * (wx[i] * dy[j]);
    }
  }
#else
  // Live, one pixel a texel: the same curve at the texel's own middle,
  // from it and its four neighbours (five reads, not sixteen).
  ivec2 texel = ivec2(gl_FragCoord.xy);
  vec2 left, right, down, above;
  vec2 c = neighbours(texel, side, left, right, down, above);
  vec2 value = 0.5 * c + 0.125 * (left + right + down + above);
  float across = 0.5 * (right.y - left.y);
  float up = 0.5 * (above.y - down.y);
#endif
  float height = value.y * 2.5;
  // Flat on top where the coral is full.
  float rising = height < 1.0 ? 2.5 : 0.0;
  fragColor = vec4(sqrt(clamp(height, 0.0, 1.0)), value.x, 0.5 + 1.2 * rising * across, 0.5 + 1.2 * rising * up);
}
