// SWARM: a flock of particles flying in 3D in the cover's colors, forming
// shapes and breaking them on the music, seen by a camera moving through
// them (`swarm.rs` choreographs and moves the camera, `swarm_targets.glsl`
// makes the shapes, `particles_update.glsl` moves the particles,
// `particles.vert` projects them). A twisted ribbon, a tunnel of rings
// carrying the score at the camera, the cover in relief, the score as a
// landscape flown over low. Kicks push the camera in and swell the shape,
// snares twist it, hi-hats spark a few particles, the bass thickens it,
// the lead melody drags a stream through it, a build draws it into a
// gyroscope of rings spinning tighter, and a landing throws it onto a
// shockwave ahead of the lens with the lens punched wide.
//
// This pass draws what is under the particles, seen through the same
// camera: the sky (one of the cover's hues, darker at the top, glowing
// along the horizon, a light where the key light comes from, clouds
// turning as the camera turns), the tunnel's walls and the landscape's
// floor, the shape's glow at its heart, and the particles' trails (the
// last frame, fading). The particles are added on top.

// How much of the last frame stays (worked out for this frame's length).
uniform float uSwarmTrail;
uniform vec4 uSwarmForm;
uniform vec4 uSwarmMove;
uniform vec4 uSwarmEye;
uniform vec4 uSwarmRight;
uniform vec4 uSwarmUp;
uniform vec4 uSwarmForward;

const vec3 KEY = vec3(-0.48, 0.74, 0.47);
// As in swarm_targets.glsl: the tunnel's rings and the landscape's floor.
const float RING_GAP = 0.5;
const float TUNNEL_NEAR = 5.0;
const float FLOOR = -1.35;

// How much of the swarm is in shape `k` (0 to 1).
float shapeShare(float k) {
  float from = 1.0 - step(0.5, abs(uSwarmForm.x - k));
  float to = 1.0 - step(0.5, abs(uSwarmForm.y - k));
  return mix(from, to, uSwarmForm.z);
}

// The cover's own average light, and how much of it is colored at all
// (as in swarm_targets.glsl), from a few places on it. Every pixel reads
// the same texels, so they stay in the cache, but each is still a fetch:
// on the TV a 3 by 3 grid stands in for the film's 4 by 4.
#ifdef FILM
const int LOOK_GRID = 4;
#else
const int LOOK_GRID = 3;
#endif
vec2 coverLook() {
  float light = 0.0;
  float colored = 0.0;
  for (int i = 0; i < LOOK_GRID; i++) {
    for (int j = 0; j < LOOK_GRID; j++) {
      vec3 c = cover((vec2(float(i), float(j)) + 0.5) / float(LOOK_GRID));
      light += dot(c, vec3(0.3, 0.55, 0.15));
      colored += smoothstep(0.08, 0.2, peakOf3(c) - min(c.r, min(c.g, c.b)));
    }
  }
  return vec2(light, colored) / float(LOOK_GRID * LOOK_GRID);
}

// `c` greyed toward its own lightness, keeping its hue where it keeps
// any color: a black-and-white cover's sky is steel, not its accent.
vec3 asMuchColor(vec3 c, float colorful) {
  return mix(vec3(dot(c, vec3(0.3, 0.55, 0.15))), c, clamp(colorful * 1.6 - 0.1, 0.0, 1.0));
}

void main() {
  vec2 p = centered();
  // Kept highp: where to read the last frame, which must land on its
  // pixels or the trails smear.
  highp vec2 uv = gl_FragCoord.xy / uRes;
  float apart = step(0.5, uSwarmForm.w);
  // The trails stream outward a little, as when flying forward.
  // A landing streaks everything lit outward, as at warp speed.
  float warp = apart * exp(-(uSwarmForm.w - 1.0) * 3.0);
  highp vec2 back = 0.5 + (uv - 0.5) * (1.0 - 0.008 * uHit - 0.012 * apart - 0.03 * warp);
  vec3 trail = texture(uPrev, back).rgb;
  vec3 last = texture(uPrev, uv).rgb;
  // Fade, and take a step more so the last dim pixels go black instead of
  // sticking at the 8-bit floor.
  trail = max(trail * uSwarmTrail - 1.5 / 255.0, 0.0);

  // The ray through this pixel.
  highp vec3 eye = uSwarmEye.xyz;
  highp vec3 dir = normalize(uSwarmForward.xyz * uSwarmEye.w + uSwarmRight.xyz * p.x + uSwarmUp.xyz * p.y);
  float lift = 0.85 + 0.25 * uEnergy;
  vec2 look = coverLook();
  float toneLight = look.x;
  vec3 lead = asMuchColor(uColorA, look.y);

  // THE SKY, in the cover's own tone: a light cover gives a light sky, a
  // dark one a deep sky; the horizon glows in its strong color, the key
  // light burns where it comes from, and clouds turn with the camera.
  // The sky takes the cover's second color: blue under Triceratops'
  // red, concrete under Levels' gold. One hue, lit and darkened, never a
  // blend.
  vec3 skyHue = uColorD / max(peakOf3(uColorD), 0.3);
  vec3 grey = vec3(0.55, 0.57, 0.6) * (0.7 + 0.6 * toneLight);
  float horizon = exp(-abs(dir.y + 0.05) * 3.0);
  // A colored cover's sky is its deep shade; a black-and-white one's is
  // steel, and its horizon glows white, not in its one accent.
  float colored = smoothstep(0.15, 0.25, look.y);
  skyHue = colored > 0.5 ? skyHue : grey * 1.3;
  // Lit enough that a drop's frame is never mostly black, and more in a
  // drop.
  float drive = 1.0 + 0.5 * uDrop;
  vec3 high = (colored > 0.5 ? skyHue * (0.19 + 0.1 * toneLight) : grey * (0.11 + 0.14 * toneLight)) * drive;
  // Deep overhead, one band of haze along the horizon.
  vec3 sky = high * (0.35 + 0.45 * smoothstep(-0.6, 0.6, dir.y));
  sky += skyHue * (colored > 0.5 ? 0.3 : 0.15) * horizon * horizon * horizon * drive;
  float toward = max(dot(dir, KEY), 0.0);
  sky += lead * 0.14 * pow(toward, 5.0) + uColorHot * 0.5 * pow(toward, 80.0);
  highp vec2 q = vec2(atan(dir.z, dir.x) * 1.4, dir.y * 3.0 / (0.35 + abs(dir.y)));
  vec2 cloud = fbm2(q * 1.3 + vec2(uSeed * 8.0, uBeats * 0.01));
  float puff = smoothstep(0.3, 1.0, cloud.x);
  puff *= puff;
  sky += high * (0.4 + 0.25 * cloud.y) * puff * (0.5 + 0.8 * horizon);

  // THE FLOOR under the landscape: dark glass, the sky's glow in it.
  float floorShare = shapeShare(3.0);
  if (floorShare > 0.0 && dir.y < -0.01) {
    highp float t = (FLOOR - eye.y) / dir.y;
    highp vec3 at = eye + dir * t;
    float fade = exp(-t * 0.06);
    vec3 mirror = uColorDeep * 1.4 + skyHue * (0.1 + 0.25 * exp(-abs(dir.y) * 6.0)) * drive;
    // Lines across, flying past a step a beat, lit as each passes now.
    highp float z = at.z + uBeats * 1.6;
    float line = smoothstep(0.92, 1.0, abs(fract(z / 1.6) * 2.0 - 1.0)) * fade;
    vec3 floor_ = mirror * (0.6 + 0.4 * fade) + lead * line * (0.08 + 0.2 * uHit);
    sky = mix(sky, floor_, floorShare * smoothstep(-0.01, -0.06, dir.y));
  }

  // THE TUNNEL's walls: a hexagonal corridor, its panels dark and glossy,
  // lit by each ring as it passes and by the light at its far end.
  float tunnelShare = shapeShare(1.0);
  if (tunnelShare > 0.0) {
    float radius = 1.75 * 0.866 * (1.0 + 0.2 * uBass) * (1.0 - 0.6 * uSwarmMove.z) * 1.04;
    highp float turn = uSwarmMove.x + uSwarmMove.w * 0.4;
    highp float t = 1e4;
    float facet = 0.0;
    for (int k = 0; k < 6; k++) {
      highp float a = turn + (float(k) + 0.5) * TAU / 6.0 - TAU / 12.0 + TAU / 12.0;
      highp vec2 n = vec2(cos(a), sin(a));
      highp float toward_ = dot(dir.xy, n);
      if (toward_ > 1e-3) {
        highp float hit = (radius - dot(eye.xy, n)) / toward_;
        if (hit > 0.0 && hit < t) {
          t = hit;
          facet = float(k);
        }
      }
    }
    vec3 walls = uColorDeep * 0.6;
    if (t < 1e3) {
      highp vec3 at = eye + dir * t;
      // Where the nearest ring is.
      highp float phase = fract((at.z - TUNNEL_NEAR - uBeats * RING_GAP) / RING_GAP);
      float ring = exp(-pow(min(phase, 1.0 - phase) * 9.0, 2.0));
      // The corners between panels.
      highp vec2 n = at.xy / max(length(at.xy), 1e-3);
      highp float angle = atan(at.y, at.x) - turn;
      float corner = smoothstep(0.85, 1.0, abs(fract(angle / (TAU / 6.0)) * 2.0 - 1.0));
      float fade = exp(-t * 0.07);
      vec3 panel = mix(uColorDeep * 1.2, mod(facet, 2.0) < 1.0 ? lead * 0.22 : skyHue * 0.18, 0.7);
      walls = panel * (0.5 + 0.5 * fade) + lead * ring * fade * (0.12 + 0.25 * uHit) + lead * corner * fade * 0.3;
      // The light at the far end.
      walls += lead * (1.0 - fade) * 0.45;
    }
    sky = mix(sky, walls, tunnelShare);
  }
  sky *= lift;

  // The shape's heart glows, more as a build squeezes it in.
  highp vec3 rel = -uSwarmEye.xyz;
  float depth = dot(rel, uSwarmForward.xyz);
  if (depth > 0.2) {
    vec2 heart = vec2(dot(rel, uSwarmRight.xyz), dot(rel, uSwarmUp.xyz)) * uSwarmEye.w / depth;
    float squeeze = uSwarmMove.z;
    float reach = 0.1 + 0.08 * squeeze;
    vec2 off = p - heart;
    float glow_ = exp(-dot(off, off) / (reach * reach));
    vec3 heat = lead * (1.0 + squeeze);
    sky += heat * glow_ * 0.4 * squeeze * squeeze;
    // And everything round it darkens, so the knot is all there is.
    sky *= 1.0 - 0.55 * squeeze * squeeze * (1.0 - glow_);
  }

  // The particles are added on: over a sky of another hue they would mix
  // into one the cover lacks (crimson over blue reads pink). Where they
  // lit the last frame, the sky gives way to dark, so each keeps its own
  // color, standing out the stronger.
  float before = max(peakOf3(last) - peakOf3(sky), 0.0);
  sky *= 1.0 - 0.85 * smoothstep(0.04, 0.3, before);
  // While a landing's shockwave flies, the sky turns to warp: light in
  // the strong color only, rays rushing out from the middle past the
  // frame's edges, so the rings and debris over it burn in their own
  // color and the whole frame moves.
  if (apart > 0.5) {
    float since = uSwarmForm.w - 1.0;
    float r = length(p);
    highp float angle = atan(p.y, p.x);
    // Each showing its own: how many rays, and how they spiral.
    float look_ = hash12(vec2(floor(uSeed * 61.0), 3.7));
    float rays = floor(90.0 + 120.0 * look_);
    highp float swirl = (hash12(vec2(floor(uSeed * 61.0), 9.1)) - 0.5) * 3.0;
    highp float turned = angle + swirl * log(r + 0.05);
    // Counted round, so the rays meet where the angle wraps.
    float ray = mod(floor(turned / TAU * rays + 0.5), rays);
    float lane = hash12(vec2(ray, floor(uSeed * 97.0)));
    float across = abs(fract(turned / TAU * rays + 0.5) - 0.5) * 2.0;
    // Each ray in one of the cover's colors: mostly the strong one, some
    // in its second and its others (Triceratops' denim, teal and cream,
    // All Caps' chrome), never two mixed.
    float pick = hash12(vec2(ray, 17.0 + floor(uSeed * 97.0)));
    vec3 rayColor = pick < 0.55 ? uColorA : pick < 0.75 ? uColorD : pick < 0.88 ? uColorE : uColorF;
    // A black-and-white cover with one accent (All Caps): chrome rays
    // over obsidian, its accent in a few.
    vec3 field = uColorA;
    if (colored < 0.5) {
      rayColor = pick < 0.3 ? uColorA : uColorHot;
      field = uColorD * 0.5;
    }
    highp float run = log(r + 0.02) * 2.2 - since * (3.0 + 2.0 * lane) + lane * 7.0;
    float dash = smoothstep(0.6, 0.97, fract(run)) * (1.0 - smoothstep(0.1, 0.7, across)) * step(0.35, lane);
    float near = smoothstep(0.02, 0.5, r);
    float strength = 0.8 + 0.2 * exp(-since * 2.5);
    vec3 warp = (field * (0.2 + 0.2 * near) + rayColor * 0.9 * dash * near * (0.4 + lane)) * strength;
    // The landing's own frame burns a core in the strong color at the
    // middle, gone within half a beat: the color of the debris flying out
    // over it, so the two never add up to a hue the cover lacks.
    float core = exp(-r * r / 0.015) * exp(-since * 10.0);
    sky = uColorDeep * 0.5 + warp * (1.0 - core) + uColorA * 1.1 * core;
  }

  // A little noise, so the sky's slow gradients don't step.
#ifdef FILM
  sky += (hash12(gl_FragCoord.xy + fract(uTime) * 91.0) + hash12(gl_FragCoord.yx * 1.37 + fract(uTime * 1.7) * 57.0) - 1.0) * (6.0 / 255.0);
#else
  // On the TV one hash: present.glsl's grain covers the rest.
  sky += (hash12(gl_FragCoord.xy + fract(uTime) * 91.0) - 0.5) * (6.0 / 255.0);
#endif
  fragColor = vec4(max(trail, sky), 1.0);
}
