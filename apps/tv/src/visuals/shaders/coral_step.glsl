// CORAL, one step of its reaction-diffusion (Gray-Scott): two chemicals
// on a small grid (`coral.rs` sizes it), u fed in everywhere, v eating u
// to grow and dying off. Each texel of `uState` (RG32UI) holds u and v as
// float bits: Gray-Scott's patterns live in differences of a thousandth,
// which 8 bits can't hold. Several steps run each frame, so each reads as
// little as it can: five texels, nothing else. The grid wraps round at its
// edges, so the reef repeats without a seam and the camera (`coral.glsl`)
// flies over it for ever.
//
// The feed and kill rates choose the pattern: spots, worms, or a maze
// (`coral.rs` moves them with the bass). Over the grid they vary a little,
// so the reef is never one pattern, and a slow patch of stronger kill
// drifts across it, eating coral that grows back behind it. The music
// seeds new growth where the camera looks: a blob where each kick lands,
// a trail behind the melody's light as it glides over the reef, and on
// each landing (a drop, or a build's) rings of it burst out across the
// whole reef from the middle of the picture, which the reaction breaks
// into its own pattern over the next second or two.

out uvec4 stateOut;

// Feed and kill, how fast the reaction runs against the spreading (2.5
// times Gray-Scott's own: the same patterns, 1.6 times finer), and 1 on
// the frame's first step.
uniform vec4 uCoralFeed;
// A blob to seed: x, y (in texels from the grid's middle, which is put
// where the camera looks) and radius in texels, and how much.
uniform vec4 uCoralBlob;
// How much the melody's light seeds and its radius in texels, 1 for a
// drop's burst, and 1 when everything starts over.
uniform vec4 uCoralInk;

// THE CAMERA, as `coral.glsl` has it: keep the two in step. Only where it
// looks matters here.
// Worked out once a pixel (each call is a dozen sines and a tangent).
struct CoralCamera {
  // How wound up a build is, 0 to 1 (its progress, and in any case the
  // last six seconds before it lands), and how hard the last landing hit.
  float build;
  float landing;
  // Which way it flies, where it is over the floor, how high, how far it
  // looks down, the point it looks at, and the melody's light.
  highp vec2 dir;
  highp vec2 ground;
  float altitude;
  float pitch;
  highp vec2 focus;
  highp vec2 lead;
};
CoralCamera coralCamera() {
  CoralCamera c;
  c.build = uCueIn < 60.0 ? max(clamp(uCueBuild, 0.0, 1.0), clamp(1.0 - uCueIn / 6.0, 0.0, 1.0)) : 0.0;
  float cue = uCueSince < 60.0 ? exp(-uCueSince * 1.6) * (0.45 + 0.55 * uCueLanded) : 0.0;
  c.landing = max(cue, 0.8 * uDrop * uDrop * uDrop);
  highp float a = uSeed * TAU + uSection * 2.3;
  c.dir = vec2(cos(a), sin(a));
  highp vec2 side = vec2(-c.dir.y, c.dir.x);
  float wound = c.build * c.build;
  highp float travel = uSceneTime * 0.07 + beatSteps() * 0.02 + 0.6 * wound + 0.03 * uHit;
  c.ground = uSeed * vec2(13.7, 5.3) + c.dir * travel + side * 0.1 * sin(uSceneTime * 0.17);
  // A build skims the camera down low toward the horizon; a landing
  // throws it up to look down on the reef; each kick dips it.
  c.altitude = 0.2 + 0.025 * sin(uSection * 1.7) - 0.045 * wound + 0.26 * c.landing - 0.025 * uHit;
  c.pitch = 0.37 - 0.09 * wound + 0.38 * c.landing;
  c.focus = c.ground + c.dir * (c.altitude / tan(c.pitch));
  c.lead = mix(c.ground, c.focus, 0.75)
    + side * ((uMelody - 0.5) * 0.32 + 0.07 * sin(uSceneTime * 0.53))
    + c.dir * 0.03 * sin(uSceneTime * 0.9);
  return c;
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

// How strongly a seed of radius `radius` texels covers a point `d` texels
// from its middle, 0 to 1.
float seedAt(float d, float radius) {
  return 1.0 - smoothstep(radius * 0.6, radius, d);
}

// The distance in texels from `here` to `there` on the wrapping grid.
float wrapped(highp vec2 here, highp vec2 there, vec2 side) {
  highp vec2 d = abs(mod(here - there + 0.5 * side, side) - 0.5 * side);
  return length(d);
}

void main() {
  ivec2 side = textureSize(uState, 0);
  vec2 sides = vec2(side);
  ivec2 texel = ivec2(gl_FragCoord.xy);
  highp vec2 here = gl_FragCoord.xy;
  highp vec2 uv = here / sides;

  if (uCoralInk.w > 0.5) {
    // A dish seeded thick, blobs on half of a fine grid of cells (which
    // repeats with the grid), which the reaction grows into its pattern
    // everywhere at once within the first second.
    ivec2 block = texel / 4;
    uint random = hashU(uint(block.y * 4096 + block.x) ^ seedU());
    vec2 middle = (vec2(block) + 0.25 + 0.5 * vec2(unitU(random + 1u), unitU(random + 2u))) * 4.0;
    float seeded = step(unitU(random), 0.5) * seedAt(distance(here, middle), 2.2);
    stateOut = uvec4(floatBitsToUint(vec2(1.0 - 0.5 * seeded, 0.25 * seeded)), 0u, 0u);
    return;
  }

  vec2 left, right, down, above;
  vec2 c = neighbours(texel, side, left, right, down, above);
  // The Laplacian from the four neighbors: half the reads of the usual
  // nine, for patterns a little finer. (0.22 a neighbor keeps a step
  // stable: a checkerboard would need under 0.25.)
  vec2 near = left + right + down + above;
  vec2 laplacian = 0.22 * (near - 4.0 * c);

  // The rates vary over the reef in slow waves that repeat with the grid,
  // and a patch of stronger kill drifts across it: worked out here, not
  // read, since this runs many times a frame.
  highp float phase = uSeed * 40.0;
  float waves = sin(uv.x * TAU * 2.0 + phase) * sin(uv.y * TAU - phase * 0.7);
  float ripple = sin(uv.x * TAU - uv.y * TAU * 2.0 + phase * 1.3);
  highp float drift = uTime * 0.05 + phase;
  highp vec2 eater = vec2(0.5 + 0.38 * sin(drift * 0.61), 0.5 + 0.3 * sin(drift * 0.83 + 1.0)) * sides;
  float eaten = exp(-pow(wrapped(here, eater, sides) / sides.y, 2.0) * 30.0);
  float feed = uCoralFeed.x + waves * 0.0025;
  float kill = uCoralFeed.y + ripple * 0.0015 + 0.0025 * eaten;
  float rate = uCoralFeed.z;

  float u = c.x;
  float v = c.y;
  float uvv = u * v * v;
  u += laplacian.x + (feed * (1.0 - u) - uvv) * rate;
  v += 0.5 * laplacian.y + (uvv - (feed + kill) * v) * rate;

  // The music seeds it, where the camera looks (in texels: a world unit
  // is the grid's height), on the frame's first step only: the camera's
  // sums are left out of every other step.
  if (uCoralFeed.w > 0.5) {
    CoralCamera camera = coralCamera();
    highp vec2 focus = camera.focus * sides.y;
    float seed = uCoralBlob.w * seedAt(wrapped(here, focus + uCoralBlob.xy, sides), uCoralBlob.z);
    // The melody's trail is a dotted one, a blob every half second, which
    // the reaction joins into worms: a solid line would set into a long
    // straight bar.
    float dotted = step(0.78, fract(uTime * 2.0));
    seed = max(seed, uCoralInk.x * dotted * seedAt(wrapped(here, camera.lead * sides.y, sides), uCoralInk.y));
    // Bare sea floor never stays bare: now and then a lone blob settles in
    // it, so a cleared patch fills back in with colonies growing out from
    // scattered points, never as straight fronts marching in from its edges.
    if (v < 0.02) {
      ivec2 block = texel / 6;
      uint random = hashU(uint(block.y * 4096 + block.x) ^ seedU() ^ (uint(uTime * 1.5) * 2654435761u));
      vec2 middle = (vec2(block) + 0.5) * 6.0;
      seed = max(seed, step(unitU(random), 0.05) * seedAt(distance(here, middle), 3.2));
    }
    // A landing: a drop's (from coral.rs), or a build's, on the frame it
    // lands.
    float landed = uCueSince < max(uDt, 1.0 / 60.0) && uCueLanded > 0.2 ? 1.0 : 0.0;
    if (max(uCoralInk.z, landed) > 0.0) {
      // Rings of new growth over the whole reef at once, out from the
      // middle of the picture, warped by the fractal noise so they break
      // into worms and loops, the old reef thinned between them. Dense from
      // the first frame; the reaction reorganizes it into its own pattern.
      // Only out to where the rings would meet themselves round the wrap.
      float far = wrapped(here, focus, sides) / sides.y;
      float reach = 1.0 - smoothstep(0.32, 0.46, far);
      float warp = fbm(uv * 8.0);
      float ring = abs(fract(far * 11.0 - warp * 1.2 + uSeed * 3.0) - 0.5);
      v *= 1.0 - 0.3 * reach;
      u = mix(u, 1.0, 0.3 * reach);
      seed = max(seed, reach * (1.0 - smoothstep(0.13, 0.22, ring)));
    }
    v = mix(v, 0.25, seed);
    u = mix(u, 0.5, seed);
  }

  stateOut = uvec4(floatBitsToUint(clamp(vec2(u, v), 0.0, 1.0)), 0u, 0u);
}
