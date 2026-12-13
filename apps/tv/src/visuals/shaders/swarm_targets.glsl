// SWARM's shapes, in 3D: where each particle belongs this frame (its
// target, see particles_update.glsl), worked out again every frame so the
// shapes move with the music, and the color it draws with, lit. Four,
// which `swarm.rs` moves between at phrases and drops, each with its own
// vantage for the camera:
//
// 0. A ribbon: a band of birds looping round, twisted, flowing along
//    itself, lit like a surface (a key light, its highlight in the hot
//    color).
// 1. A tunnel of rings coming at the camera, one past it each beat, each
//    ring's outline the spectrum that will be heard when it arrives (the
//    score), so the music comes down the tunnel before it plays.
// 2. The cover in relief: its pixels as points, raised by their light and
//    lit from the side, rippling out from the middle on each kick.
// 3. The score as a landscape the camera flies low over: each row the
//    spectrum some seconds ahead, so its peaks roll in and land as heard.
//
// The music on top: the kick swells each shape, the bass thickens its
// foundation, each snare twists it a step with the other color leading,
// a share of the flock streams behind the lead melody, a build squeezes
// it in and spins it, and a drop blows it out past the camera.

out uvec4 stateOut;

// The shape before and after (as numbers above), how far each particle
// has moved on (0 to 1), and, while a drop has blown the shape apart, 1
// and the seconds since it landed (0 otherwise).
uniform vec4 uSwarmForm;
// The snares' twist (radians), which color leads (0 to 1), the build's
// squeeze (0 to 1), and the spin (radians).
uniform vec4 uSwarmMove;
// The stream: where along its path, its lift, how strongly the lead
// melody stands out, and its reach.
uniform vec4 uSwarmStream;
// The blast (`swarm.rs`, `Forces`): while apart, xyz is the middle of the
// shockwave, a little ahead of the camera.
uniform vec4 uSwarmBlast;
// The camera (`swarm.rs`, `Camera`).
uniform vec4 uSwarmEye;
uniform vec4 uSwarmRight;
uniform vec4 uSwarmUp;
uniform vec4 uSwarmForward;

struct Spot {
  highp vec3 at;
  vec3 color;
  float bright;
};

// The key light, from up and to the left.
const vec3 KEY = vec3(-0.48, 0.74, 0.47);

// How much of the cover is colored at all (0 to 1), from a few places on
// it: a black-and-white cover with one orange square gives little, a
// painting all over gives most. Every particle reads the same texels, so
// it costs next to nothing.
float coverColorful() {
  float colored = 0.0;
  for (int i = 0; i < 4; i++) {
    for (int j = 0; j < 4; j++) {
      vec3 c = cover((vec2(float(i), float(j)) + 0.5) / 4.0);
      colored += smoothstep(0.08, 0.2, peakOf3(c) - min(c.r, min(c.g, c.b)));
    }
  }
  return colored / 16.0;
}

// The swatch a particle of `part` (0 or 1) draws in: the cover's strong
// color (`uColorA`) on as large a share of the flock as the cover is
// colored, the second (`uColorD`, a neutral on a monochrome cover) on the
// rest. Part 1 takes the strong color first; each snare swaps the parts.
// One swatch a particle, never a blend of two.
vec3 swatch(float part, uint id, float colorful) {
  float share = clamp(colorful, 0.1, 0.65);
  float first = min(1.0, 2.0 * share);
  float second = max(0.0, 2.0 * share - 1.0);
  float leads = abs(part - step(0.5, uSwarmMove.y));
  return unitU(id * 17u + 11u) < mix(second, first, leads) ? uColorA : uColorD;
}

// `base` lit at `at` with normal `n`: a soft key, a little from all round
// (both faces of a sheet catch it), a rim, and a tight highlight toward
// the camera.
vec3 lit(vec3 base, highp vec3 at, vec3 n, out float spec) {
  vec3 view = normalize(uSwarmEye.xyz - at);
  if (dot(n, view) < 0.0) n = -n;
  float key = max(dot(n, KEY), 0.0);
  vec3 h = normalize(KEY + view);
  spec = pow(max(dot(n, h), 0.0), 40.0);
  float rim = pow(1.0 - max(dot(n, view), 0.0), 3.0);
  // Brighter by more light on the same color, never mixed toward white,
  // which would wash a crimson pink.
  return base * (0.28 + 0.85 * key + 1.2 * spec + 0.3 * rim);
}

// The ribbon: a band of birds a few units round, twisted, flowing along
// itself, at `u` (0 to 1 along) and `v` (-1 to 1 across), with its normal.
highp vec3 ribbonAt(highp float u, float v, out vec3 normal) {
  highp float around = u * TAU + uBeats * TAU / 48.0;
  float radius = 3.0 * (1.0 + 0.08 * uBass);
  // Three half twists round, the snares turning them a step more.
  highp float twist = around * 1.5 + uSwarmMove.x + uSwarmMove.w * 0.3;
  vec3 out_ = vec3(cos(around), 0.0, sin(around));
  vec3 across = cos(twist) * out_ + vec3(0.0, sin(twist), 0.0);
  normal = -sin(twist) * out_ + vec3(0.0, cos(twist), 0.0);
  float wide = 1.15 * (1.0 + 0.3 * uHit);
  highp vec3 centre = out_ * radius + vec3(0.0, 0.7 * sin(around * 2.0 + uBeats * PI / 16.0), 0.0);
  return centre + across * v * wide;
}

Spot ribbon(uint id, float colorful) {
  highp float u = unitU(id * 7u + 1u);
  float v = unitU(id * 7u + 2u) * 2.0 - 1.0;
  vec3 n;
  highp vec3 p = ribbonAt(u, v, n);
  vec3 jitter = vec3(unitU(id * 7u + 4u), unitU(id * 7u + 5u), unitU(id * 7u + 6u)) - 0.5;
  float loose = unitU(id * 7u + 3u);
  // The band thickens on the bass; a few birds stray round it.
  p += n * jitter.x * (0.04 + 0.3 * uBass) + jitter * (loose > 0.9 ? 1.6 : 0.02);
  Spot spot;
  spot.at = p;
  // The edges in the leading color, the middle in the other, lit.
  vec3 base = swatch(step(0.55, abs(v)), id, colorful);
  float spec;
  spot.color = lit(base, p, n, spec);
  spot.bright = (loose > 0.9 ? 0.4 : 0.3 + 0.25 * abs(v)) + 0.45 * spec;
  return spot;
}

// How far ahead of the camera a landing's shockwave starts (as
// `swarm.rs`'s `BURST_AHEAD`), how many rings it sends a second, and how
// wide each grows (past the frame's corners at that depth).
const float BURST_AHEAD = 1.7;
const float RING_RATE = 4.0;
const float RING_SECONDS = 0.45;
const float RING_REACH = 3.6;

// The tunnel: rings this far apart, this many, the eye's distance down it.
const float RING_GAP = 0.5;
const float RINGS = 72.0;
const float TUNNEL_NEAR = 5.0;

Spot tunnel(uint id, float colorful) {
  float ring = mod(float(id), RINGS);
  bool rail = unitU(id * 9u + 5u) < 0.2;
  // One ring passes the camera each beat; the rails run along the
  // corners between them.
  highp float along = rail ? unitU(id * 9u + 6u) * RINGS : ring;
  highp float z = TUNNEL_NEAR - RINGS * RING_GAP + mod(along * RING_GAP + uBeats * RING_GAP, RINGS * RING_GAP);
  float away = max(uSwarmEye.z - z, 0.0);
  float ahead = away * uBeatSeconds / RING_GAP;
  highp float angle = (rail ? floor(unitU(id * 9u + 3u) * 6.0) / 6.0 + 1.0 / 12.0 : unitU(id * 9u + 3u)) * TAU + uSwarmMove.x + uSwarmMove.w * 0.4 + z * 0.05 * uSwarmMove.z * 6.0;
  float x = abs(fract(angle / TAU + 0.25) - 0.5) * 2.0;
  float band = hasScore() > 0.0 ? futureSpectrum(x, ahead) : history(x, min(ahead * 0.2, 1.0));
  band = band * band * (3.0 - 2.0 * band);
  // A hexagonal corridor, its walls pushed out where the music is loud.
  float sector = mod(angle, TAU / 6.0) - TAU / 12.0;
  float hex = 0.866 / cos(sector);
  float r = (1.75 * hex * (1.0 + 0.2 * uBass) + 0.75 * band) * (1.0 - 0.6 * uSwarmMove.z);
  // The kick swells the rings nearest.
  r *= 1.0 + 0.22 * uHit * exp(-away * 0.2);
  Spot spot;
  spot.at = vec3(cos(angle) * r, sin(angle) * r, z);
  // Rings in fours: the leading color, then the other, a bar each.
  vec3 base = swatch(step(mod(ring, 8.0), 3.5), id, colorful);
  // The wall's facets lit as surfaces facing in.
  vec3 n = -normalize(vec3(cos(angle - sector), sin(angle - sector), 0.0));
  float spec;
  vec3 color = lit(base, spot.at, n, spec);
  spot.color = color * (1.0 + 1.2 * band * band);
  spot.bright = 0.75 + 0.25 * band + 0.3 * spec;
  return spot;
}

Spot coverRelief(uint id, uint count) {
  float side = floor(sqrt(float(count)));
  float n = float(id);
  highp vec2 uv;
  if (n < side * side) {
    // A jittered grid over the whole cover.
    vec2 cell = vec2(mod(n, side), floor(n / side));
    uv = (cell + vec2(unitU(id * 5u + 1u), unitU(id * 5u + 2u))) / side;
  } else {
    uv = vec2(unitU(id * 5u + 1u), unitU(id * 5u + 2u));
  }
  vec3 color = cover(uv);
  float light = dot(color, vec3(0.3, 0.55, 0.15));
  // The relief's slope, for its light.
  const float E = 0.014;
  float lx = dot(cover(uv + vec2(E, 0.0)), vec3(0.3, 0.55, 0.15)) - light;
  float ly = dot(cover(uv + vec2(0.0, E)), vec3(0.3, 0.55, 0.15)) - light;
  // Height from the light, the broad shapes most (a coarse look round the
  // point), so the picture stands out in forms rather than grain.
#ifdef FILM
  const float F = 0.06;
  float broad = 0.25 * (
    dot(cover(uv + vec2(F, 0.0)), vec3(0.3, 0.55, 0.15)) +
    dot(cover(uv - vec2(F, 0.0)), vec3(0.3, 0.55, 0.15)) +
    dot(cover(uv + vec2(0.0, F)), vec3(0.3, 0.55, 0.15)) +
    dot(cover(uv - vec2(0.0, F)), vec3(0.3, 0.55, 0.15)));
#else
  // On the TV the point's own light stands in: four fewer looks a particle.
  float broad = light;
#endif
  float lift = 1.15 * (1.0 + 1.4 * uBass);
  vec3 normal = normalize(vec3(-lx / E * lift * 0.14, -ly / E * lift * 0.14, 1.0));
  float d = length(uv - 0.5);
  highp vec3 p = vec3((uv - 0.5) * 3.7, (0.4 * light + 0.6 * broad - 0.4) * lift);
  // Bowed out toward the camera like a lens, its edges falling away and
  // breaking up into loose particles, so it sits in the space rather than
  // standing in it like a sign.
  p.z -= 0.16 * dot(p.xy, p.xy);
  normal = normalize(normal + vec3(p.xy * 0.32, 0.0));
  vec2 inset = min(uv, 1.0 - uv);
  float edge = smoothstep(0.0, 0.12, min(inset.x, inset.y));
  vec3 loose = vec3(unitU(id * 5u + 3u), unitU(id * 5u + 4u), unitU(id * 5u + 6u)) - 0.5;
  p += (vec3((uv - 0.5) * 1.2, -0.8) + loose * 1.4) * (1.0 - edge) * (1.0 - edge);
  // Each kick sends a ring out from the middle, lifting what it passes.
  float front = fract(uBeats) * 1.1;
  p.z += 1.0 * uHit * exp(-pow((d - front) * 6.0, 2.0));
  // Each kick also pushes the relief out toward the camera, the light
  // parts most, so the picture swells in depth.
  p += normal * 0.6 * uHit * (0.3 + light);
  // Each snare swings it the other way.
  float bend = 0.45 * (uSwarmMove.y * 2.0 - 1.0);
  p.xz = rot(bend) * p.xz;
  normal.xz = rot(bend) * normal.xz;
  Spot spot;
  spot.at = p;
  float spec;
  // Even a black cover keeps its shape: its darkest parts glow faintly in
  // its strong color.
  vec3 base = max(color, uColorA * 0.3);
  spot.color = mix(base, lit(base, p, normal, spec), 0.5);
  spot.bright = (0.45 + 0.12 * light + 0.15 * spec) * (0.35 + 0.65 * edge);
  return spot;
}

// The landscape: dots across, its length, and how far the camera flies a
// beat.
const float TERRAIN_ACROSS = 128.0;
const float TERRAIN_LENGTH = 34.0;
const float TERRAIN_NOW = 2.5;
const float FLOOR = -1.35;

float terrainHeight(float x, highp float z) {
  float ahead = (TERRAIN_NOW - z) * uBeatSeconds / 1.6;
  float band = clamp(abs(x) / 7.0, 0.0, 1.0);
  float h = hasScore() > 0.0
    ? futureSpectrum(band, ahead)
    : history(band, clamp(abs(ahead) * 0.15, 0.0, 1.0));
  return h * h * (3.0 - 2.0 * h);
}

Spot terrain(uint id, uint count, float colorful) {
  float rows = floor(float(count) / TERRAIN_ACROSS);
  float column = mod(float(id), TERRAIN_ACROSS);
  float row = floor(float(id) / TERRAIN_ACROSS);
  // Rows spaced as the camera sees them, evenly up the picture: close
  // together near, far apart in the distance, so the land is as dense
  // near as far. The rows stay; the score flows through them.
  float u = (row + unitU(id * 3u + 2u)) / rows;
  float away = 1.0 / (1.0 / 1.2 - u * (1.0 / 1.2 - 1.0 / TERRAIN_LENGTH));
  highp float z = 4.6 - away;
  float jx = unitU(id * 3u + 1u) - 0.5;
  float x = ((column + 0.5 + 0.9 * jx) / TERRAIN_ACROSS - 0.5) * 2.0 * (0.8 + 1.25 * away);
  float h = terrainHeight(x, z) * smoothstep(0.6, 3.5, away);
  float hx = terrainHeight(x + 0.2, z) - h;
  float hz = terrainHeight(x, z - 0.3) - h;
  float tall = 1.15 * (1.0 + 0.8 * uBass) * (1.0 - 0.5 * uSwarmMove.z);
  float near = exp(-abs(z - TERRAIN_NOW) * 0.35);
  highp vec3 p = vec3(x, FLOOR + h * tall + 0.3 * uHit * near, z);
  // Each snare banks the land the other way.
  p.xy = rot(0.24 * (uSwarmMove.y * 2.0 - 1.0)) * p.xy;
  vec3 n = normalize(vec3(-hx / 0.2 * tall, 1.0, hz / 0.3 * tall));
  Spot spot;
  spot.at = p;
  vec3 base = swatch(step(0.45, h), id, colorful) * mix(0.55, 1.0, smoothstep(0.02, 0.35, h));
  float spec;
  vec3 color = lit(base, p, n, spec);
  spot.color = color * (1.0 + 0.9 * smoothstep(0.55, 1.0, h));
  spot.bright = 0.3 + 0.55 * h + 0.3 * spec;
  return spot;
}

Spot shape(float which, uint id, uint count, float colorful) {
  if (which < 0.5) return ribbon(id, colorful);
  if (which < 1.5) return tunnel(id, colorful);
  if (which < 2.5) {
    // GLSL ES has no ?: on structs.
    if (uHasCover > 0.5) return coverRelief(id, count);
    return ribbon(id, colorful);
  }
  return terrain(id, count, colorful);
}

// The build's core: rings of beads round the middle like a gyroscope's,
// each tilted its own way and precessing, spinning faster and drawing in
// tighter as the landing comes.
Spot gyroscope(uint id, float squeeze, float colorful) {
  float k = floor(unitU(id * 31u + 2u) * 5.0);
  float radius = (0.5 + 0.3 * k) * (1.3 - 1.0 * squeeze) * (1.0 + 0.12 * uHit);
  float way = mod(k, 2.0) < 1.0 ? 1.0 : -1.0;
  // Eight beads a ring, so its spin shows.
  float bead = floor(unitU(id * 31u + 3u) * 8.0) + 0.35 * (unitU(id * 31u + 4u) - 0.5);
  highp float a = bead / 8.0 * TAU + uSwarmMove.w * (0.8 + 0.5 / (k + 1.0)) * way;
  vec3 tube = (vec3(unitU(id * 31u + 5u), unitU(id * 31u + 6u), unitU(id * 31u + 7u)) - 0.5) * (0.05 + 0.1 * uBass);
  highp vec3 q = vec3(cos(a) * radius, 0.0, sin(a) * radius) + tube;
  q.yz = rot(k * 0.9 + uSwarmMove.w * (0.3 + 0.08 * k)) * q.yz;
  q.xy = rot(k * 1.7 + uSwarmMove.w * 0.2 * way) * q.xy;
  Spot spot;
  spot.at = q;
  spot.color = swatch(mod(k, 2.0), id, colorful) * 1.3;
  spot.bright = 0.32 - 0.2 * squeeze;
  return spot;
}

// The stream's path at `t`, lifted by `lift`: a slow figure through the
// middle of every shape.
highp vec3 streamAt(highp float t, float lift) {
  return vec3(
    2.0 * sin(t * 0.53) + 0.4 * sin(t * 1.37),
    lift + 0.55 * sin(t * 0.81 + 1.3),
    1.4 * sin(t * 0.37 + 0.5)
  );
}

void main() {
  ivec2 side = textureSize(uState, 0);
  ivec2 texel = ivec2(gl_FragCoord.xy);
  uint id = texelId(texel, side);
  uint count = uint(side.x * side.y);

  // Each particle moves on to the next shape at its own moment.
  float colorful = coverColorful();
  float moment = unitU(id ^ 0x5bd1e995u);
  float which = moment < uSwarmForm.z ? uSwarmForm.y : uSwarmForm.x;
  Spot spot = shape(which, id, count, colorful);
  float pull = 1.0;

  // A change of shape on the beat flashes on its own frame (`uSwarmForm.w`
  // is then 0, and counts down the seconds after); one without a beat
  // sweeps through, dim while the flock is packed so it never burns.
  float flash = uSwarmForm.w > 0.5 ? 0.0 : exp(min(uSwarmForm.w, 0.0) * 9.0);
  spot.bright *= (0.4 + 0.6 * smoothstep(0.0, 1.0, uSwarmForm.z)) * (1.0 + 0.3 * flash);

  // A build draws the shape in a little and, more and more of it, into
  // the gyroscope at its middle.
  float squeeze = uSwarmMove.z;
  if (which < 0.5 || which > 1.5) spot.at *= 1.0 - 0.25 * squeeze;
  if (unitU(id * 31u + 1u) < smoothstep(0.05, 0.6, squeeze)) {
    spot = gyroscope(id, squeeze, colorful);
    pull = 4.0;
  }

  // A share follows the lead melody, strung out along its path.
  if (unitU(id * 13u + 5u) < 0.05 * uSwarmStream.z) {
    // Fewer near the head, so it burns without blowing out.
    float behind = sqrt(unitU(id * 13u + 6u));
    highp float t = uSwarmStream.x - behind * 4.5;
    vec3 jitter = vec3(unitU(id * 13u + 7u), unitU(id * 13u + 8u), unitU(id * 13u + 9u)) - 0.5;
    spot.at = streamAt(t, uSwarmStream.y) + jitter * (0.03 + 0.2 * behind);
    spot.color = swatch(1.0, id, colorful) * (1.6 - 0.8 * behind);
    spot.bright = 0.45 - 0.3 * behind;
    pull = 2.0;
  }

  // A drop blows the shape out into a shockwave around the camera's
  // view, all in the strong color: rings racing out from a point ahead of
  // the lens, one after another, each swelling past the frame's edges in a
  // quarter of a second, and debris flying out from the same point past
  // the camera, so every frame until the shape re-forms is full. Built in
  // the camera's own frame, so it is never seen edge-on. The update pass
  // puts each particle exactly here (`uSwarmStream.w`).
  if (uSwarmForm.w > 0.5) {
    float since = uSwarmForm.w - 1.0;
    float r1 = unitU(id * 23u + 1u);
    float r2 = unitU(id * 23u + 2u);
    float r3 = unitU(id * 23u + 3u);
    float r4 = unitU(id * 23u + 4u);
    highp vec3 centre = uSwarmEye.xyz + uSwarmForward.xyz * BURST_AHEAD;
    highp vec3 right = uSwarmRight.xyz;
    highp vec3 up = uSwarmUp.xyz;
    highp vec3 ahead = uSwarmForward.xyz;
    // A head start, so the landing's own frame already shows the first ring.
    float t = since + 0.06;
    if (r3 < 0.4) {
      // The rings: a wave every quarter second, four in turn, each
      // swelling out over RING_SECONDS and then waiting for its next turn.
      float wave = floor(r4 * 4.0);
      float start = wave / RING_RATE;
      float phase = t < start ? 0.0 : fract((t - start) * RING_RATE / 4.0) * 4.0 / RING_RATE / RING_SECONDS;
      float live = t < start || phase > 1.0 ? 0.0 : 1.0;
      phase = min(phase, 1.0);
      float radius = 0.15 + RING_REACH * pow(phase, 0.7);
      highp float a = r1 * TAU + wave * 1.3 + since * 0.6;
      float tilt = 0.35 * sin(wave * 2.1 + uSeed * 6.0);
      vec2 around = vec2(cos(a), sin(a));
      float thick = (r2 - 0.5) * 0.14 * radius;
      spot.at = centre + (right * around.x + up * around.y) * (radius + thick)
        + ahead * (around.y * tilt * radius + (r2 - 0.5) * 0.05);
      // Each wave in one of the cover's colors: the strong one, then its
      // second, then the strong one, then its highlight.
      float w = mod(wave, 4.0);
      spot.color = w == 1.0 ? uColorD : w == 3.0 ? uColorHot * 0.8 : uColorA;
      // Bright as it leaves, gone as it passes the edges.
      spot.bright = 0.42 * (1.0 - smoothstep(0.6, 1.0, phase)) * smoothstep(0.0, 0.08, phase) * live;
    } else {
      // The debris: out from the middle along every way, the fastest past
      // the lens, starting again from the middle when they are gone.
      highp vec3 way = normalize(vec3(r1, r2, r4) - 0.5 + 1e-3);
      float phase = fract(since * (0.9 + 0.8 * r3) + r4);
      float reach = 0.5 + 3.5 * phase;
      spot.at = centre + way * reach;
      float pick = unitU(id * 23u + 9u);
      bool spark = pick < 0.06;
      spot.color = spark ? uColorHot : pick < 0.6 ? uColorA : uColorD;
      spot.bright = (spark ? 0.8 : 0.6) * (0.4 + 0.6 * phase);
    }
    // In the last beat before the shape re-forms (`swarm.rs` holds it
    // apart three and a half beats, then waits for the next beat, the
    // fourth), it all falls back into the point it burst from, faster and
    // faster, tightest on the beat itself, when the next shape slams out
    // of it most of the way at once.
    float collapse = smoothstep(3.0, 4.0, since / max(uBeatSeconds, 0.1));
    // Not quite to a point, and dimming, so the packed ball never burns.
    spot.at = mix(spot.at, centre, 0.8 * collapse * collapse);
    spot.bright *= 1.0 - 0.6 * collapse;
    pull = 4.0;
  }

  // A color brighter than 1 would clip channel by channel as it packs,
  // turning its hue (a lit blue going teal): keep its hue and carry the
  // extra as brightness.
  float over = max(peakOf3(spot.color), 1.0);
  spot.color /= over;
  spot.bright *= over;
  stateOut = uvec4(
    floatBitsToUint(spot.at.xy),
    packHalf2x16(vec2(spot.at.z, pull)),
    packColor(vec4(spot.color, clamp(spot.bright, 0.0, 1.0)))
  );
}
