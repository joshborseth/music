// THE PARTICLES, one step: each texel is a particle, read from the last
// state and written to the next. Each is pulled toward its target like a
// spring, swirled by curl noise, blown out by blasts, and caught by the
// stream, then moves, in 3D. Drawn once a frame over as many pixels as
// there are particles: a few thousandths of a scene.
//
// A particle here (`uState`, RGBA32UI) is its place in space (x, y, z, as
// float bits) and its velocity, three fixed-point numbers in one uint
// (`packVelocity`). Its target (`uState2`, written by the scene's
// formation pass, `swarm_targets.glsl`) is where it is pulled (x, y as
// float bits; z and how hard as two halves) and the color and brightness
// it draws with (`packColor`).
//
// Whatever shape the targets make, these forces keep it alive: a scene
// only says where each particle belongs and how the music pushes them
// (the uniforms below, from `swarm.rs`).

out uvec4 stateOut;

// How hard targets pull (a spring's stiffness, a second squared), how
// hard the curl noise swirls, how fast motion dies away (a second), and
// the step's length in seconds.
uniform vec4 uSwarmForce;
// A blast: from (x, y, z), how hard it throws particles outward (units a
// second).
uniform vec4 uSwarmBlast;
// The stream (`swarm.rs`); only its last value is read here: 2 while a
// drop holds the shape apart; between 1 and 2 on a hit's own frame (a
// change of shape, a snare), how far past 1 each particle jumps toward
// its place at once.
uniform vec4 uSwarmStream;
// 1 on the first step: every particle starts over, from the seed.
uniform float uSwarmReset;
#ifdef FILM
// Never set (0): declared only in a film, which is how the engine tells
// it may make more particles (`Particles::new`).
uniform float uSwarmFilm;
#endif

// The fastest a particle goes, units a second, each way.
const float SWARM_SPEED = 24.0;

// A velocity as one uint: x and y in 11 bits, z in 10, each with zero
// exactly representable.
uint packVelocity(highp vec3 v) {
  highp vec3 n = clamp(v / SWARM_SPEED, -1.0, 1.0);
  uvec3 q = uvec3(floor(n * vec3(1023.0, 1023.0, 511.0) + vec3(1023.0, 1023.0, 511.0) + 0.5));
  return q.x | (q.y << 11) | (q.z << 22);
}

highp vec3 unpackVelocity(uint bits) {
  highp vec3 q = vec3(float(bits & 2047u), float((bits >> 11) & 2047u), float(bits >> 22));
  return (q - vec3(1023.0, 1023.0, 511.0)) / vec3(1023.0, 1023.0, 511.0) * SWARM_SPEED;
}

void main() {
  ivec2 side = textureSize(uState, 0);
  ivec2 texel = ivec2(gl_FragCoord.xy);
  uint id = texelId(texel, side);
  uvec4 target = texelFetch(uState2, texel, 0);
  vec2 zAndPull = unpackHalf2x16(target.z);
  highp vec3 goal = vec3(uintBitsToFloat(target.xy), zAndPull.x);

  if (uSwarmReset > 0.5) {
    // Every particle bursts out of a point toward where it belongs, so a
    // scene coming on blooms into its first shape.
    uint seed = hashU(id ^ seedU());
    highp vec3 dir = normalize(vec3(unitU(seed), unitU(seed + 1u), unitU(seed + 2u)) - 0.5 + 1e-3);
    highp vec3 at = goal * 0.15 + dir * 0.05 * unitU(seed + 3u);
    highp vec3 velocity = dir * (1.0 + 5.0 * unitU(seed + 4u)) + (goal - at) * 1.5;
    stateOut = uvec4(floatBitsToUint(at), packVelocity(velocity));
    return;
  }

  uvec4 state = texelFetch(uState, texel, 0);
  highp vec3 at = uintBitsToFloat(state.xyz);
  highp vec3 velocity = unpackVelocity(state.w);
  highp float dt = uSwarmForce.w;
#ifdef FILM
  dt *= 1.0 + uSwarmFilm;
#endif
  // Each particle its own: some lag, some lead, so a shape forms like a
  // flock settling rather than all at once.
  float own = unitU(id * 3u + 7u);

  // The spring toward the target, never so stiff that a long step (a slow
  // frame) would swing it past further than it started.
  float stiff = min(uSwarmForce.x * zAndPull.y * (0.55 + 0.9 * own), 1.5 / (dt * dt));
  highp vec3 accel = (goal - at) * stiff;

  // Curl noise in 3D: two flat curls, one across and up, one up and in,
  // each of which swirls without bunching particles up or spreading them.
  highp vec3 q = at * 0.55 + vec3(uSeed * 7.0, uTime * 0.05, -uTime * 0.04);
  vec2 a = fbmSlope(q.xy);
#ifdef FILM
  vec2 b = fbmSlope(q.yz + 3.7);
#else
  // On the TV one look at the noise does for both: cheaper, and the
  // swirl still turns in depth.
  vec2 b = vec2(a.y, -a.x) * 0.8;
#endif
  accel += vec3(a.y, -a.x + b.y, -b.x) * uSwarmForce.y;

  // A blast throws everything outward, the near harder, each particle a
  // little differently.
  highp vec3 away = at - uSwarmBlast.xyz;
  float distance_ = length(away) + 0.1;
  // A landing's blast (the only one this strong) puts every particle
  // straight onto its place in the burst and flings it outward, so the
  // frame it lands on already shows the shockwave, crisp.
  // Apart (`uSwarmStream.w` 2), the burst moves faster than any spring
  // could follow: each particle sits on its place, moving as it moves.
  if (uSwarmStream.w > 1.0 && uSwarmStream.w < 1.99) {
    // A hit: most of the move happens on its own frame, the spring
    // finishes the rest.
    at = mix(at, goal, uSwarmStream.w - 1.0);
    velocity = (goal - at) * 3.0;
    stateOut = uvec4(floatBitsToUint(at), packVelocity(velocity));
    return;
  }
  if (uSwarmStream.w > 1.0) {
    velocity = (goal - at) / max(dt, 1e-3);
    float speed = length(velocity);
    velocity *= min(speed, 4.0) / max(speed, 1e-3);
    stateOut = uvec4(floatBitsToUint(goal), packVelocity(velocity));
    return;
  }
  if (uSwarmBlast.w > 12.0) {
    highp vec3 out_ = goal - uSwarmBlast.xyz;
    at = goal;
    velocity = out_ / max(length(out_), 0.1) * 3.0 * (0.7 + 0.6 * own);
    stateOut = uvec4(floatBitsToUint(at), packVelocity(velocity));
    return;
  }
  // A kick's blast moves each particle out on the kick's own frame, so the
  // flock is widest then; the spring draws it back in.
  highp vec3 kick = away / distance_ * uSwarmBlast.w * (0.5 + own) * (0.35 + 0.65 * exp(-distance_ * 0.4));
  at += kick * 0.25;
  velocity += kick * 0.3;

  velocity += accel * dt;
  velocity *= exp(-uSwarmForce.z * dt);
  at += velocity * dt;
  // Far out a soft wall turns particles back, so a blast never loses them.
  highp vec3 past = at - clamp(at, vec3(-20.0, -20.0, -40.0), vec3(20.0));
  velocity -= past * 30.0 * dt;
  stateOut = uvec4(floatBitsToUint(at), packVelocity(velocity));
}
