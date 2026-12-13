// THE PARTICLES, drawn: one point for each, read from its texel of the
// state (particles_update.glsl) by its vertex number, so no vertex buffer
// is needed, and seen through the camera (`swarm.rs`, `Camera`): the
// nearer, the larger, the farther, the dimmer and the deeper into the
// fog's color. Added onto the scene's picture (blending ONE, ONE), so
// where particles crowd they burn brighter, as light does; a near one
// spreads its light over a wide soft disc, as out of focus, rather than
// burning a hole.

// How large a particle draws, in pixels, at the depth of the shape's
// middle (scaled with the scene's height), and how bright each one is.
uniform float uSwarmSize;
uniform float uSwarmGain;
uniform vec4 uSwarmEye;
uniform vec4 uSwarmRight;
uniform vec4 uSwarmUp;
uniform vec4 uSwarmForward;

out vec3 vLight;
out float vSoft;

void main() {
  ivec2 side = textureSize(uState, 0);
  ivec2 texel = ivec2(gl_VertexID % side.x, gl_VertexID / side.x);
  uint id = texelId(texel, side);
  uvec4 state = texelFetch(uState, texel, 0);
  uvec4 target = texelFetch(uState2, texel, 0);
  vec3 at = uintBitsToFloat(state.xyz);
  vec4 color = unpackColor(target.w);

  vec3 rel = at - uSwarmEye.xyz;
  float depth = dot(rel, uSwarmForward.xyz);
  if (depth < 0.12) {
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    gl_PointSize = 1.0;
    vLight = vec3(0.0);
    vSoft = 0.0;
    return;
  }
  float focal = uSwarmEye.w;
  vec2 seen = vec2(dot(rel, uSwarmRight.xyz), dot(rel, uSwarmUp.xyz)) * focal / depth;
  gl_Position = vec4(seen.x * 2.0 * uRes.y / uRes.x, seen.y * 2.0, 0.0, 1.0);


  // Each hi-hat makes a few particles flare for a moment, different ones
  // each time: a glint across the shape.
  uint flicker = id ^ hashU(uint(uTime * 24.0));
  float sparkle = step(unitU(flicker), uHat * 0.025);

  // Nearer is larger, a little larger for the bright ones.
  float pixels = uSwarmSize * (0.8 + 0.6 * color.a) * (4.5 / depth) * (1.0 + 3.0 * sparkle);
#ifdef FILM
  float drawn = clamp(pixels, 1.0, 0.06 * uRes.y);
#else
  // On the TV every pixel of a point is paid for: the near ones stay
  // smaller (their light is kept, spread over less).
  float drawn = clamp(pixels, 1.0, 0.025 * uRes.y);
#endif
  gl_PointSize = drawn;
  // A point smaller than a pixel still covers one: dim it to match. A
  // large one spreads the same light over its disc.
  float spread = min(pixels * pixels, 1.0) * min(1.0, pow(1.6 * uSwarmSize / drawn, 2.0));
  vSoft = smoothstep(4.0 * uSwarmSize, 14.0 * uSwarmSize, drawn);
  // Fog: far ones fade toward the deep color, and out.
  float fog = exp(-max(depth - 3.0, 0.0) * 0.075);
  vec3 tint = mix(uColorDeep * 1.5, color.rgb, fog);
  vec3 hot = sparkle > 0.5 ? uColorHot : tint;
  // The nearest fade out before they reach the lens, so they never haze
  // over the picture.
  float close = smoothstep(0.35, 1.6, depth);
  vLight = hot * color.a * uSwarmGain * 2.4 * spread * close * (0.25 + 0.75 * fog)
    * (1.0 + 8.0 * sparkle);
}
