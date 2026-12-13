// LASERS: a true 3D headline festival rig seen from dynamic arena cameras,
// where the entire stage responds to the song. A 3D overhead & side-catwalk
// truss canopy carries 24 moving heads whose volumetric cones cut through
// deep cover-toned haze; 4 banks of 3D laser emitters project sweeping sheets,
// overhead tunnel arches, and converging build webs; a multi-panel 3D LED
// video wall displays the album cover with panels that physically lunge
// forward in depth on kicks, flanked by vertical spectrum pillars; a 3D
// melody ribbon arcs across the stage depth; a curved front LED stage lip
// and receding runway score rails carry upcoming kicks and snares in from
// the horizon; and a wet 3D stage floor mirrors the wall, beams, and lasers.
//
// Strictly cover-faithful palette: zero off-cover colors, zero fake hue
// complements. All camera rigs, trusses, fixtures, lasers, wall panels, and
// floor reflections share one exact 3D perspective camera (`Cam3D`).

const float STAGE_Y = -1.20;
const float TRUSS_Y = 1.92;
const float SIDE_X = 3.05;
const float WALL_Z = -2.35;
const float FRONT_ARCH_Z = 0.92;
const float MID_ARCH_Z = -0.65;
const float BACK_ARCH_Z = -2.18;
const float NEAR_Z = 0.22;
const int FIXTURES = 24;

// Where a build pulls every 3D beam and laser web.
highp vec3 focusPoint3D() {
  return vec3(0.0, 0.34, -0.35);
}

// 1 for a slow song (under ~100 BPM): a calm, luminous stage.
float slowSong() {
  return smoothstep(0.55, 0.6, uBeatSeconds);
}

// How hard the rig runs, 0 calm to 1 drop/climax.
float rigEnergy() {
  float e = uIntensity + 0.3 * (uEnergy - 0.5) + 0.3 * uCueClimax;
  e = e * mix(0.65, 1.0, clamp(uDrums * 2.0, 0.0, 1.0)) - 0.3 * slowSong();
  return clamp(e, 0.0, 1.0);
}

float building() {
  return uCueIn < 90.0 ? 1.0 : 0.0;
}

float landing() {
  highp float beats = uCueSince / max(uBeatSeconds, 0.2);
  float cue = uCueLanded * clamp(1.0 - beats / 8.0, 0.0, 1.0) * step(uCueSince, 90.0);
  return max(uDrop, cue);
}

float landed() {
  highp float beats = uCueSince / max(uBeatSeconds, 0.2);
  float fresh = step(uCueSince, 90.0) * step(0.15, uCueLanded);
  return fresh * (1.0 - smoothstep(1.0, 6.0, beats));
}

// Steps a beat at a time, landing on the beat's own frame (the shared
// beatSteps eases over a fifth of a beat, which reads as late).
highp float hitSteps() {
  return floor(uBeats) + smoothstep(0.0, 0.05, fract(uBeats));
}

float kickSnap() {
  return smoothstep(0.35, 0.9, uHit);
}

float kickNow() {
  return max(smoothstep(0.3, 0.85, uHit), smoothstep(0.35, 0.9, uKick));
}

float beatStruck() {
  highp float since = fract(uBeats) * uBeatSeconds;
  float k = score(SCORE_KICK, -since + 0.03);
  float s = score(SCORE_SNARE, -since + 0.03);
  return max(max(k, 0.7 * s), smoothstep(0.3, 0.8, uHit) * step(fract(uBeats), 0.3));
}

float fanOutOf(float drop) {
  return max(smoothstep(0.50, 0.9, drop), smoothstep(0.2, 0.7, landed()));
}

float beatsLeft() {
  return building() > 0.5 ? ceil(uCueIn / max(uBeatSeconds, 0.2) - 0.05) : 99.0;
}

// Stage architecture config per section & seed: wall placement/size + truss variant.
vec4 stageConfig() {
  float h = hash12(vec2(uSection * 5.0 + 3.0, uSeed * 17.0 + 1.0));
  if (h < 0.36) return vec4(0.0, 0.36, 1.42, 0.0);
  if (h < 0.68) return vec4(-0.24, 0.38, 1.34, 1.0);
  return vec4(0.24, 0.34, 1.40, 2.0);
}

// 1 for a cover that is nearly all black, white and grey (Madvillainy),
// 0 for a colourful one: how much of the cover is neutral, from nine of
// its points' chroma. Such a cover's rig runs in chrome and white, its
// one accent kept for one bank, one pillar, every fourth head.
float monoCache = -1.0;
float chromaCache = 0.0;
float coverMono() {
  if (monoCache >= 0.0) return monoCache;
#ifndef FILM
  // The TV reads it from the palette, which comes from the cover, not from
  // nine cover reads a pixel: the second most colourful swatch's chroma
  // (a black-and-white cover with one accent has only one colourful one).
  vec3 sw[6] = vec3[6](uColorA, uColorB, uColorC, uColorD, uColorE, uColorF);
  float best = 0.0;
  float second = 0.0;
  for (int j = 0; j < 6; j++) {
    float ch = peakOf3(sw[j]) - min(sw[j].r, min(sw[j].g, sw[j].b));
    second = max(second, min(best, ch));
    best = max(best, ch);
  }
  chromaCache = second * 0.5;
  monoCache = 1.0 - smoothstep(0.04, 0.1, chromaCache);
  return monoCache;
#else
  float chroma = 0.0;
  for (int j = 0; j < 9; j++) {
    vec2 at = vec2(float(j % 3), float(j / 3)) * 0.32 + 0.18;
    vec3 c = cover(at);
    chroma += peakOf3(c) - min(c.r, min(c.g, c.b));
  }
  chromaCache = chroma / 9.0;
  monoCache = 1.0 - smoothstep(0.04, 0.1, chromaCache);
  return monoCache;
#endif
}

// Chrome: plain silver-white (a warm hot would read yellow on a
// black-and-white cover).
vec3 chrome() {
  return vec3(1.0);
}

// The hot colour for cores and sparks: neutral on a neutral cover.
vec3 rigHot() {
  return mix(uColorHot, vec3(peakOf3(uColorHot)), coverMono());
}

// A rig colour `c` as this cover wants it: a colourful cover's swatches a
// little deeper (cores add white), a neutral cover's turned to chrome
// unless `accent`.
vec3 rigHue(vec3 c, bool accent) {
  float mono = coverMono();
  // A colourful cover's swatch deepened toward its strongest channel
  // (c * c / peak), so a lit beam keeps cobalt, crimson, emerald and does
  // not drift to sky, pink or mint once it glows.
  float p = max(peakOf3(c), 0.05);
  // Only a saturated swatch: a cream deepened would turn yellow.
  float sat = (p - min(c.r, min(c.g, c.b))) / p;
  vec3 deep = mix(c, c * c / p, 0.65 * smoothstep(0.55, 0.85, sat) * (1.0 - mono));
  return accent ? deep : mix(deep, chrome() * peakOf3(c) * 0.48, mono);
}

// Strict cover-only room haze tint: deep cover shadow mixed with anchor
// shade, grey for a neutral cover.
vec3 hazeTint() {
  vec3 deepBase = mix(uColorDeep, uColorC * 0.42, 0.28);
  vec3 calmBase = mix(uColorDeep * 1.4, uColorB * 0.42 + uColorD * 0.14, 0.46);
  vec3 t = mix(deepBase, calmBase, slowSong());
  // Dark haze in a hue reads muddy (dark gold is khaki, dark crimson
  // brown): mostly smoke grey, the beams carry the colour.
  return mix(t, vec3(dot(t, vec3(0.3, 0.5, 0.2))), mix(0.95, 0.85, coverMono()));
}

// Strict cover-only hue selection across the cover's extracted swatches.
vec3 coverSwatchRaw(int slot) {
  int s = slot & 3;
  if (s == 0) return uColorA;
  if (s == 1) return uColorD;
  if (s == 2) return uColorE;
  return uColorF;
}

// A swatch for a lit surface: on a colourful cover a pale one (cream)
// gives way to the next, which lit up would otherwise read pale yellow.
vec3 coverSwatch(int slot) {
  vec3 c = coverSwatchRaw(slot);
  float p = max(peakOf3(c), 0.05);
  float sat = (p - min(c.r, min(c.g, c.b))) / p;
  if (sat < 0.5 && coverMono() < 0.5) {
    for (int k = 1; k < 4; k++) {
      vec3 n = coverSwatchRaw(slot + k);
      float pn = max(peakOf3(n), 0.05);
      if ((pn - min(n.r, min(n.g, n.b))) / pn >= 0.5) return n;
    }
  }
  return c;
}

// Desk look & programme clocks.
highp float lookNumber() {
  highp float bar = floor((uBeats - uBar * 4.0) / 4.0 + 0.5);
  float drumsy = step(0.3, uDrums) * (1.0 - slowSong());
  return drumsy > 0.5 ? bar * 2.0 + step(0.245, uBar) + step(0.745, uBar) : floor(bar / 2.0);
}

int programme() {
  highp float n = floor(uBeats / 16.0);
  float h = hash12(vec2(uSection * 7.0 + 1.0, uSeed * 31.0 + 1.0));
  float stride = h < 0.5 ? 1.0 : 3.0;
  return int(mod(n * stride + floor(h * 8.0), 4.0));
}

struct Cam3D {
  highp vec3 pos;
  highp vec3 fwd;
  highp vec3 right;
  highp vec3 up;
  float focal;
  float whip;
};

void rigPose(float idx, float side, highp float t, out highp vec3 pos, out highp vec3 tgt, out float focal, out float roll) {
  int r = int(mod(idx, 5.0));
  if (r == 0) {
    // Rig 0: Hero arena wide from the crowd center.
    pos = vec3(0.26 * sin(t * 0.6), -0.44, 4.65);
    tgt = vec3(0.0, 0.28, -1.75);
    focal = 1.04;
    roll = 0.015 * sin(t * 0.8);
  } else if (r == 1) {
    // Rig 1: Low floor-level upward hero camera skimming the wet stage deck.
    pos = vec3(-0.78 * side, -0.96, 2.55);
    tgt = vec3(0.16 * side, 0.68, -1.95);
    focal = 0.94;
    roll = -0.035 * side;
  } else if (r == 2) {
    // Rig 2: Elevated diagonal 3D side-crane sweep.
    pos = vec3(2.05 * side, 0.86, 3.30);
    tgt = vec3(-0.22 * side, 0.14, -1.65);
    focal = 1.12;
    roll = 0.045 * side;
  } else if (r == 3) {
    // Rig 3: High overhead catwalk / laser-cage tunnel looking into the rig.
    pos = vec3(0.20 * side * sin(t), 1.42, 4.20);
    tgt = vec3(0.0, -0.10, -1.80);
    focal = 0.98;
    roll = 0.0;
  } else {
    // Rig 4: Energetic pit close-up with angled Dutch roll.
    pos = vec3(1.10 * side, -0.56, 3.08);
    tgt = vec3(-0.12 * side, 0.36, -1.90);
    focal = 1.16;
    roll = 0.06 * side;
  }
}

Cam3D camera3D() {
  float calm = slowSong();
  float rigE = rigEnergy();
  highp float shotBeats = rigE > 0.68 ? 16.0 : 32.0;
  highp float shot = floor(uBeats / shotBeats);
  highp float phase = fract(uBeats / shotBeats);
  float whip = smoothstep(0.0, 0.28 / (shotBeats / 16.0), phase);
  float shotSpeed = 1.0 - smoothstep(0.0, 0.28 / (shotBeats / 16.0), phase);

  float idx0 = floor(hash12(vec2(shot - 1.0 + 13.0 * uSection, uSeed * 53.0 + 7.0)) * 5.0);
  float idx1 = floor(hash12(vec2(shot + 13.0 * uSection, uSeed * 53.0 + 7.0)) * 5.0);
  // Ensure consecutive shots change rig angle when sections or bars advance.
  if (abs(idx1 - idx0) < 0.5) idx1 = mod(idx0 + 1.0 + floor(hash12(vec2(shot, uSeed)) * 3.0), 5.0);

  float side0 = hash12(vec2(shot - 1.0, uSeed * 19.0)) > 0.5 ? 1.0 : -1.0;
  float side1 = hash12(vec2(shot, uSeed * 19.0)) > 0.5 ? 1.0 : -1.0;

  highp float t = uBeats * 0.08;
  highp vec3 p0, t0, p1, t1;
  float f0, r0, f1, r1;
  rigPose(idx1, side1, t, p1, t1, f1, r1);
  // The shot before is only needed while the camera still whips from it.
  if (whip < 1.0) {
    rigPose(idx0, side0, t, p0, t0, f0, r0);
  } else {
    p0 = p1;
    t0 = t1;
    f0 = f1;
    r0 = r1;
  }

  highp vec3 pos = mix(p0, p1, whip);
  highp vec3 tgt = mix(t0, t1, whip);
  float focal = mix(f0, f1, whip);
  float roll = mix(r0, r1, whip);

  // Calm ballads use a smooth crane glide instead of hard cuts.
  if (calm > 0.01) {
    highp float ct = uBeats * 0.045 + uSeed * 6.0;
    highp vec3 cPos = vec3(1.45 * sin(ct), -0.05 + 0.65 * cos(ct * 0.7), 4.15 + 0.45 * cos(ct));
    highp vec3 cTgt = vec3(0.0, 0.30, -1.75);
    pos = mix(pos, cPos, calm);
    tgt = mix(tgt, cTgt, calm);
    focal = mix(focal, 1.02, calm);
    roll = mix(roll, 0.025 * sin(ct * 0.5), calm);
  }

  // Bass sways the camera laterally & vertically for live 3D parallax.
  float groove = 1.0 - calm;
  pos.x += (0.4 * uBass * sin(uBeats * PI * 0.5 + uSeed * 4.0)) * groove * (1.0 - 0.6 * building());
  pos.y += (0.12 * uBass * cos(uBeats * PI)) * groove * (1.0 - 0.5 * building());

  // Kick punches forward in Z and dips slightly.
  float snap = kickSnap();
  highp vec3 dirNow = normalize(tgt - pos);
  pos += dirNow * (0.34 * snap * groove);
  pos.y -= 0.04 * snap * groove;
  focal *= 1.0 + 0.03 * snap * groove;

  // Build: smooth dolly-in & FOV compression onto the 3D vortex apex.
  float b = building() * uCueBuild;
  highp vec3 buildPos = vec3(0.18 * sin(uBeats * 0.7), -0.08 + 0.14 * b, mix(pos.z, 2.38, 0.82));
  highp vec3 buildTgt = focusPoint3D() * vec3(1.0, 1.0, 1.0) + vec3(0.0, 0.0, -1.0);
  pos = mix(pos, buildPos, b);
  tgt = mix(tgt, buildTgt, b * 0.85);
  focal *= 1.0 + 0.16 * b;
  // The last eight beats: a hard push in on every beat, and a tighter lens.
  float steps = building() * clamp(8.0 - beatsLeft(), 0.0, 7.0);
  // Each push lands whole on its beat's own frame, never eased in after it.
  float pushed = steps;
  pos += normalize(tgt - pos) * 0.14 * min(pushed, 4.0);
  focal *= 1.0 + 0.06 * min(pushed, 4.0);
  roll += 0.045 * sin(uBeats * PI * 0.5) * b;
  // The last four beats: a hard cut on each beat to a new angle on the
  // convergence point, swinging side to side, each nearer, lower and
  // tighter than the last, so every beat of the countdown is its own shot.
  float left = beatsLeft();
  float cutWhip = 0.0;
  if (building() > 0.5 && left <= 4.0) {
    highp vec3 f = focusPoint3D();
    highp vec3 cp[2];
    float cf[2];
    float cr[2];
    for (int j = 0; j < 2; j++) {
      float n = clamp(4.0 - left - float(j), 0.0, 3.0);
      float sideN = mod(n, 2.0) < 0.5 ? 1.0 : -1.0;
      highp float ang = sideN * (0.55 + 0.12 * n) + 0.3 * (hash12(vec2(uSection, uSeed)) - 0.5);
      highp float r = 3.4 - 0.4 * n;
      cp[j] = f + vec3(sin(ang) * r, -1.0 + 0.1 * n, cos(ang) * r);
      cf[j] = 0.9 + 0.14 * n;
      cr[j] = -sideN * (0.05 + 0.03 * n);
    }
    // A hard cut on the beat: no swing through the middle.
    float cut = 1.0;
    pos = mix(cp[1], cp[0], left > 3.5 ? 1.0 : cut);
    tgt = f;
    focal = mix(cf[1], cf[0], left > 3.5 ? 1.0 : cut);
    roll = mix(cr[1], cr[0], left > 3.5 ? 1.0 : cut);
    cutWhip = 1.0 - smoothstep(0.0, 0.25, fract(uBeats));
  }

  // Landing: explosive wide-angle pullback into full 3D cathedral scale.
  float land = landing();
  float burst = smoothstep(0.45, 1.0, land);
  pos.z += 0.65 * burst;
  pos.y = mix(pos.y, -0.52, 0.5 * burst);
  focal *= 1.0 - 0.18 * burst;

  Cam3D cam;
  cam.pos = pos;
  cam.fwd = normalize(tgt - pos);
  highp vec3 rBase = normalize(cross(cam.fwd, vec3(0.0, 1.0, 0.0)));
  highp vec3 uBase = cross(rBase, cam.fwd);
  float cr = cos(roll), sr = sin(roll);
  cam.right = rBase * cr + uBase * sr;
  cam.up = -rBase * sr + uBase * cr;
  cam.focal = focal;
  cam.whip = max(shotSpeed * (1.0 - calm), cutWhip);
  return cam;
}

highp vec3 project3D(Cam3D c, highp vec3 w) {
  highp vec3 r = w - c.pos;
  highp float z = dot(r, c.fwd);
  highp float invZ = c.focal / max(z, 0.15);
  return vec3(dot(r, c.right) * invZ, dot(r, c.up) * invZ, z);
}

bool clipSegmentToNear(Cam3D c, inout highp vec3 a, inout highp vec3 b) {
  highp float az = dot(a - c.pos, c.fwd);
  highp float bz = dot(b - c.pos, c.fwd);
  if (az < NEAR_Z && bz < NEAR_Z) return false;
  if (az < NEAR_Z) {
    highp float t = (NEAR_Z - az) / max(bz - az, 1e-5);
    a = mix(a, b, t);
  } else if (bz < NEAR_Z) {
    highp float t = (NEAR_Z - bz) / max(az - bz, 1e-5);
    b = mix(b, a, t);
  }
  return true;
}

#ifdef LAYER
struct Fixture3D {
  highp vec3 lens;
  vec3 aimDir;
  float level;
  float lensLevel;
  vec3 color;
  float white;
  float width;
};

Fixture3D fixture3D(int i) {
  Fixture3D fx;
  float rigE = rigEnergy();
  float calm = slowSong();
  float build = building() * smoothstep(0.0, 0.45, uCueBuild);
  float drop = landing();
  highp vec3 focus = focusPoint3D();

  // 24 fixtures across 3 3D truss zones:
  // 0..11: front (Z=0.92) & mid (Z=-0.65) staggered overhead arch
  // 12..17: left catwalk depth truss (X=-3.00, Z=-1.75..1.35)
  // 18..23: right catwalk depth truss (X=+3.00, Z=-1.75..1.35)
  float xn;
  float side;
  int zone;
  if (i < 12) {
    zone = 0;
    xn = (float(i) + 0.5) / 12.0 * 2.0 - 1.0;
    side = xn < 0.0 ? -1.0 : 1.0;
    float archZ = (i % 2 == 0) ? FRONT_ARCH_Z : MID_ARCH_Z;
    float archY = TRUSS_Y - 0.05 + 0.08 * (1.0 - xn * xn);
    fx.lens = vec3(xn * 2.75, archY, archZ);
  } else if (i < 18) {
    zone = 1;
    int sIdx = i - 12;
    float zn = (float(sIdx) + 0.5) / 6.0;
    xn = -1.0;
    side = -1.0;
    fx.lens = vec3(-SIDE_X + 0.06, TRUSS_Y - 0.34, mix(-1.75, 1.35, zn));
  } else {
    zone = 2;
    int sIdx = i - 18;
    float zn = (float(sIdx) + 0.5) / 6.0;
    xn = 1.0;
    side = 1.0;
    fx.lens = vec3(SIDE_X - 0.06, TRUSS_Y - 0.34, mix(-1.75, 1.35, zn));
  }

  int pair = i < 12 ? min(i, 11 - i) : (i < 18 ? i - 12 : i - 18);
  int every = rigE > 0.65 || drop > 0.05 || build > 0.05 ? 1 : (rigE > 0.38 || calm > 0.5 ? 2 : 3);
#ifndef FILM
  // The TV lights a third of the heads: eight cones, not twenty-four
  // overlapping additive quads.
  every = max(every, 3);
#endif
  float shown = (i % every) == 0 ? 1.0 : 0.0;
  int k = i / every;

  highp float sixteenth = floor(uBeats * 4.0);
  highp float look = lookNumber() + 0.5 * step(0.35, uSnare);
  float h1 = hash12(vec2(look, uSeed * 91.0));
  float h2 = hash12(vec2(look + 17.0, uSeed * 13.0));
  float kind = mod(floor(look) * 2.0 + floor(h1 * 2.0) + 2.0 * step(0.25, fract(look)), 6.0);

  // Target point in 3D space (stays framing around & forward of the wall!).
  float spread = 0.8 + 1.8 * h2;
  vec3 tgt;
  float scoreLook = 0.0;
  if (zone == 0) {
    if (kind < 0.5) {
      // Wide framing outer cathedral wings (leaves center video wall crisp).
      tgt = vec3(side * (1.7 + spread * abs(xn)), -1.1 + 0.4 * abs(xn), 0.3 + 0.9 * sin(xn * 2.0));
    } else if (kind < 1.5) {
      // Diagonal 3D cathedral X crossing stage forward in Z.
      tgt = vec3(-side * (1.2 + 1.5 * abs(xn)), -1.15, 1.2 - 1.2 * abs(xn));
    } else if (kind < 2.5) {
      // Sweeping forward crowd canopy out over the audience.
      tgt = vec3(xn * 2.8 + (h2 - 0.5) * 1.6, -0.55 + 0.6 * cos(xn * 2.0), 2.4);
    } else if (kind < 3.5) {
      // Alternating high/low pyramid cage.
      float alt = step(0.5, fract(float(i) * 0.5));
      tgt = vec3(side * (1.9 - 0.8 * alt), mix(-1.2, 0.8, alt), mix(1.3, -1.0, alt));
    } else if (kind < 4.5) {
      // Side slash rake across Z depth.
      float dir = h2 > 0.5 ? 1.0 : -1.0;
      tgt = vec3(xn * 1.6 + dir * 2.2, -1.0, 0.8 + dir * 0.9);
    } else {
      scoreLook = hasScore();
      tgt = vec3(-side * (1.0 + 1.4 * abs(xn)), -1.15, 0.7);
    }
  } else {
    // Side-wing depth trusses slash across the stage & forward over the floor!
    float fz = fx.lens.z;
    if (kind < 2.0) {
      tgt = vec3(-side * 1.5, -1.15, fz + 0.8);
    } else if (kind < 4.0) {
      tgt = vec3(-side * 0.8, 0.35 + 0.7 * sin(fz), fz + 1.4);
    } else {
      tgt = vec3(side * 0.2, -1.15, fz + 1.7);
    }
  }

  // Eighth-note pan & strong bass sweep across the whole 3D rig.
  highp float eighth = floor(uBeats * 2.0);
  float stepT = smoothstep(0.0, 0.08, fract(uBeats * 2.0));
  float pan = mix(sin(eighth * 2.3 + uSeed), sin((eighth + 1.0) * 2.3 + uSeed), stepT);
  tgt.x += 0.75 * pan * (1.0 - calm) * (1.0 - build);
  tgt.x += side * 0.95 * uBass * sin(uBeats * PI + float(pair) * 0.5) * (1.0 - build);
  tgt.z += 0.85 * uBass * cos(uBeats * PI + float(pair) * 0.4) * (1.0 - build);

  // Programme overrides (active in grooves outside ballads & builds).
  int prog = calm > 0.5 ? 0 : programme();
  float specLevel = 1.0;
  if (prog == 1) {
    float sp = futureSpectrum(0.04 + 0.85 * abs(xn), 2.0 * uBeatSeconds);
    tgt = vec3(side * (1.3 + 2.4 * sp), -1.15 + 1.1 * sp, 1.5 - 2.2 * sp);
    specLevel = 0.45 + 1.4 * sp;
  } else if (prog == 2) {
    // 3D volumetric vortex tunnel rotating around stage depth.
    highp float turn = (float(i) / float(FIXTURES)) * TAU + hitSteps() * 0.42;
    vec3 ring = vec3(cos(turn) * (1.7 + 0.6 * uBass), 0.15 + sin(turn) * 1.05, 0.65 + 0.9 * sin(turn * 2.0));
    tgt = ring;
  } else if (prog == 3) {
    // Rolling 3D stadium wave across X and Z.
    float wv = sin(xn * 4.2 + fx.lens.z * 0.7 - uBeats * PI * 0.5);
    tgt = vec3(fx.lens.x * 0.7 + 1.3 * wv, -0.75 + 0.65 * abs(wv), 1.4 + 0.9 * cos(xn * 3.0 - uBeats * PI * 0.5));
  }

  // Calm ballad: wide, velvety slow beams framing the stage.
  if (calm > 0.5) {
    highp float ph = uBeats * TAU / 16.0 - float(pair) * 0.16;
    tgt = vec3(side * (1.6 + 1.4 * abs(xn)) + 0.6 * sin(ph), -1.05, 0.4 + 1.1 * cos(ph * 0.7) + 0.4 * uBass);
  }

  // Kick re-aims heads on the beat and throws beams outward.
  highp float beat = floor(uBeats);
  float reaim = hash12(vec2(float(pair) + 3.0 * side, beat + uSeed * 7.0)) - 0.5;
  float struck = beatStruck() * (1.0 - fanOutOf(drop));
  tgt.x += reaim * struck * mix(1.4, 0.45, calm) * (1.0 - build);
  tgt.x += side * (0.25 + 0.9 * rigE) * kickNow() * mix(1.0, 0.35, calm) * (1.0 - 0.6 * build);
  tgt.z += 0.65 * kickNow() * (1.0 - 0.5 * build);

  // Hero heads follow the vocal/lead pitch across the auditorium.
  float hero = float(i == 5 || i == 6) * smoothstep(0.15, 0.4, uLead) * (1.0 - calm);
  if (hero > 0.01) {
    vec3 heroTgt = vec3((uMelody - 0.5) * 4.4, -0.85 + 0.4 * uMelody, 1.35);
    tgt = mix(tgt, heroTgt, hero);
  }

  // Build: the heads wind around the 3D vortex apex, tighter each beat;
  // over the last eight beats they join it a group a beat (three heads),
  // the rest waiting dim, so each beat of the countdown looks different.
  float waiting = 0.0;
  if (build > 0.02) {
    float left = beatsLeft();
    float ringR = left <= 4.0 ? 0.04 + 0.1 * (left - 1.0) : 0.5 + 0.06 * (min(left, 16.0) - 4.0);
    highp float ang = (float(i) / float(FIXTURES)) * TAU + uBeats * 0.45;
    vec3 bTgt = focus + vec3(cos(ang) * ringR, sin(ang) * ringR * 0.65, 0.25 * sin(ang * 2.0));
    float joined = left > 8.0 ? 1.0 : step(mod(float(i) * 5.0, 8.0), 8.0 - left);
    waiting = build * (1.0 - joined);
    tgt = mix(tgt, bTgt, build * joined);
  }

  // Landing: all 24 detonate wide outward into a 3D starburst cathedral.
  float fanOut = fanOutOf(drop);
  if (fanOut > 0.02) {
    vec3 fanTgt = vec3(side * (2.4 + 1.8 * abs(xn)), -0.9 + 1.3 * abs(sin(float(i) * 1.1)), 1.9 - 1.5 * fract(float(i) * 0.37));
    tgt = mix(tgt, fanTgt, fanOut);
  }

  fx.aimDir = normalize(tgt - fx.lens);

  // Intensity & beat/hat/score modulation.
  float level = (0.44 + 0.32 * rigE) * (1.0 + 0.24 * uHit);
#ifdef FILM
  level *= max(shown, step(0.05, drop));
#else
  level *= shown;
#endif
  level *= every == 1 ? 0.44 : (every == 2 ? 0.72 : 1.0);
  level *= 1.0 + (0.15 * uCueBuild + 0.45 * onBeat(7.0) * uCueBuild + 0.1 * max(0.0, 5.0 - beatsLeft())) * building();
  // Gathered on one point the beams pile up: each a little dimmer.
  level *= 1.0 - 0.45 * build;
  level *= 1.0 - 0.75 * waiting;

  float chase = float(int(mod(float(k) + sixteenth, 3.0)) == 0);
  level *= 1.0 + smoothstep(0.15, 0.6, uHat) * (1.4 * chase - 0.4) * mix(1.0, 0.8, calm);

  if (scoreLook > 0.5) {
    highp float ahead = abs(xn) * 1.2 * uBeatSeconds;
    float coming = max(score(SCORE_KICK, ahead), 0.8 * score(SCORE_SNARE, ahead));
    level *= 0.25 + 1.8 * coming;
  }
  level *= specLevel;
  level = mix(level, max(level, 0.85), hero * shown);
  level *= 1.0 - 0.7 * uStop;
  // White beams read far brighter than coloured ones: a neutral cover's
  // heads run lower and thinner, so the black between them stays.
  level *= 1.0 - 0.4 * coverMono();
  fx.level = level;
  fx.lensLevel = max(level, 0.32 * shown);

  // 100% cover-faithful fixture colors: alternate cleanly between cover swatches,
  // snapping polarity on snare & chord changes (ZERO hueTurn, ZERO hardcoded colors).
  highp float roll = floor((uBeats + float(FIXTURES - 1 - i) * 0.04) / 8.0);
  float snared = step(0.35, uSnare);
  float part = hash12(vec2(uSection, 3.7 + uSeed));
  // One swatch a head, never a blend of two (a blend is a hue the cover lacks).
  int pick = int(float(k) * (1.0 + step(0.5, part))) + int(roll) + int(part * 4.0) + 2 * int(snared * (1.0 - calm));
  vec3 hue = coverSwatch(pick);
  if (calm > 0.5) {
    int barNo = int(floor(uBeats / 4.0)) + int(snared);
    int slot = (k + barNo) % 3;
    hue = slot == 0 ? uColorA : (slot == 1 ? uColorD : uColorE);
  } else if (k % 2 == 1 && snared > 0.5) {
    hue = uColorE;
  }
  fx.color = rigHue(hue, k % 4 == 0);

  float front = 1.0 - uChordChange;
  float flash = step(0.05, uChordChange) * exp(-pow((xn * 0.5 + 0.5) - front, 2.0) * 60.0);
  fx.white = max(max(max(smoothstep(0.45, 0.9, drop), landed()), 0.7 * flash), 0.75 * hero);
  fx.width = (0.22 + 0.26 * uBass + 0.25 * (1.0 - rigE) + 0.45 * calm) * (every == 1 ? 0.72 : 1.0);
  fx.width *= (1.0 - 0.6 * build) * (1.0 - 0.35 * fanOut);
  fx.width *= 1.0 - 0.3 * coverMono();
  return fx;
}
#endif

#ifndef LAYER
highp vec2 toUv(highp vec2 p) {
  return vec2(p.x * uRes.y / uRes.x, p.y) + 0.5;
}

// Evaluate graded cover color at panel local UV.
vec3 sampleWallCover(highp vec2 cuv, float meanL) {
  vec3 c = cover(cuv);
#ifndef FILM
  // The TV: the cover lifted when dark, held down when pale, no grading.
  return clamp(c * mix(1.25, 0.9, smoothstep(0.14, 0.62, meanL)), 0.0, 0.95);
#endif
  const vec3 LUM = vec3(0.299, 0.587, 0.114);
  float lum = dot(c, LUM);
  // Gentle shadow lift for dark covers (Levels, Triceratops) without tinting greys.
  float darkCover = 1.0 - smoothstep(0.14, 0.36, meanL);
  float lifted = lum + darkCover * 0.16 * lum / (lum + 0.08);
  // Soft highlight compression so bright covers (Cobra) never clip pale white.
  float shoulder = lifted / (1.0 + 0.22 * max(lifted - 0.65, 0.0));
  c *= shoulder / max(lum, 1e-4);
  // A pale cover (Cobra) gets its contrast back: its darks pulled down by
  // multiplying, so its sky stays blue, not milk.
  float bright = smoothstep(0.38, 0.62, meanL);
  float l2 = dot(c, LUM);
  c *= mix(1.0, smoothstep(0.08, 0.95, l2) / max(l2, 1e-3) * 0.9, bright);
  // A cover of few colours (Levels) is graded toward its anchor swatch, so
  // its stray greens read as its gold, not teal-olive: luminance carried
  // in the anchor's hue.
  float grade = 0.4 * (1.0 - smoothstep(0.12, 0.25, chromaCache)) * (1.0 - coverMono());
  vec3 anchor = uColorA / max(peakOf3(uColorA), 0.05);
  c = mix(c, anchor * dot(c, LUM) * 1.3, grade);
  // Crisp LED contrast polish without neon frying (none on a dark cover,
  // whose greens would turn teal).
  c = saturate3(c, mix(1.0, 1.15, bright));
  return clamp(c, 0.0, 0.95);
}

// Compute the 3D LED video wall + flanking LED spectrum towers at wall plane.
void evalBackWall(highp vec3 camPos, highp vec3 rd, vec4 cfg, vec3 tint, vec3 spread,
                  float rigE, float land, float build, out vec3 wallCol, out float wallMask, out float hitDist) {
  wallCol = vec3(0.0);
  wallMask = 0.0;
  hitDist = 1e6;
  if (rd.z >= -0.02) return;

  highp float tBase = (WALL_Z - camPos.z) / rd.z;
  if (tBase < 0.1) return;
  highp vec3 hitBase = camPos + rd * tBase;

  vec2 wallCenter = cfg.xy;
  float wallS = cfg.z;
  vec2 wq = (hitBase.xy - wallCenter) / wallS;

  // Compute cover mean luminance once when near the wall.
  if (max(abs(wq.x), abs(wq.y)) < 1.18) {
    const vec3 LUM = vec3(0.299, 0.587, 0.114);
#ifdef FILM
    float meanL = 0.2 * dot(
      cover(vec2(0.5)) + cover(vec2(0.25)) + cover(vec2(0.75)) +
      cover(vec2(0.25, 0.75)) + cover(vec2(0.75, 0.25)), LUM);
#else
    float meanL = 0.5 * dot(cover(vec2(0.3)) + cover(vec2(0.7)), LUM);
#endif

    const float PANELS = 3.0;
    vec2 g = (wq * 0.5 + 0.5) * PANELS;
    vec2 panel = clamp(floor(g), 0.0, PANELS - 1.0);
    float h = hash12(panel + 17.0 * uSeed);
    float push = (smoothstep(0.25, 0.9, max(uHit, 0.8 * uKick)) + 0.35 * uBass) * (0.55 + 0.45 * h);

    // True 3D Z-parallax displacement for kicked panels!
    float dZ = 0.26 * push;
    highp float tPanel = (WALL_Z + dZ - camPos.z) / rd.z;
    highp vec3 hitP = camPos + rd * tPanel;
    vec2 wp = (hitP.xy - wallCenter) / wallS;
    vec2 gp = (wp * 0.5 + 0.5) * PANELS;
    vec2 panelP = clamp(floor(gp), 0.0, PANELS - 1.0);
    highp vec2 local = gp - panelP - 0.5;

    // Gentle 3D snare tilt (never hides panels below 72%).
    float flips = step(0.5, hash12(panelP + vec2(lookNumber(), 3.0)));
    float snareFlip = smoothstep(0.0, 0.85, uSnare) * flips * (1.0 - slowSong());
    float tiltScale = mix(1.0, 0.74, snareFlip);
    local.x /= tiltScale;

    float inPanel = step(abs(local.x), 0.475) * step(abs(local.y), 0.475)
                  * step(abs(wp.x), 1.02) * step(abs(wp.y), 1.02);

    if (inPanel > 0.5) {
      highp vec2 cuv = (panelP + 0.5 + local) / PANELS;
      vec3 c = sampleWallCover(cuv, meanL);
      float scan = exp(-abs(cuv.y - (1.0 - uBar)) * 28.0);
      float darkLift = mix(1.22, 0.96, smoothstep(0.10, 0.35, meanL)) * mix(1.0, 1.1, smoothstep(0.42, 0.7, meanL));
      float level = (0.58 + 0.10 * push + 0.16 * scan * rigE) * (1.0 - 0.18 * fanOutOf(land)) * darkLift;
      level *= 1.0 - 0.15 * build;

      // Crisp panel bevel highlight + snare edge accent.
      float edgeD = max(abs(local.x), abs(local.y));
      float border = smoothstep(0.42, 0.475, edgeD);
      vec3 rimCol = (flips > 0.5 ? uColorA : uColorD) * (0.25 * push + 0.55 * snareFlip) * border;
      float seamFade = smoothstep(0.475, 0.455, edgeD);
#ifdef FILM
      // Subtle micro-LED grid pitch attenuated with distance to prevent shimmer.
      float pxFade = exp(-tPanel * 0.12);
      float ledDot = 1.0 - 0.12 * pxFade * (0.5 - 0.5 * cos(gp.x * 48.0 * PI) * cos(gp.y * 48.0 * PI));
#else
      float ledDot = 1.0;
#endif

      wallCol = (c * level + rimCol + min(spread * 0.1, vec3(0.06))) * seamFade * ledDot;
      wallMask = 1.0;
      hitDist = tPanel;
      return;
    } else if (max(abs(wq.x), abs(wq.y)) < 1.05) {
      // Recessed dark steel frame & panel gaps behind pushed panels.
      wallCol = uColorDeep * (0.08 + 0.08 * (1.0 - push)) + spread * 0.12;
      wallMask = 1.0;
      hitDist = tBase;
      return;
    }
  }

  // Flanking 3D LED Equalizer Wing Pillars beside the main wall.
  float pillarDist = abs(abs(hitBase.x - wallCenter.x) - (wallS + 0.46));
  if (pillarDist < 0.24 && abs(hitBase.y - wallCenter.y) < wallS * 0.95) {
    float py = (hitBase.y - (wallCenter.y - wallS * 0.95)) / (wallS * 1.9);
    float px = (abs(hitBase.x - wallCenter.x) - (wallS + 0.46 - 0.24)) / 0.48;
    float barIdx = floor(py * 24.0);
    float cell = smoothstep(0.46, 0.34, abs(fract(py * 24.0) - 0.5)) * smoothstep(0.46, 0.34, abs(px - 0.5));
    float spec = spectrum(0.05 + py * 0.78) * (0.75 + 0.55 * uHit);
#ifdef FILM
    float fut = futureSpectrum(0.05 + py * 0.78, 1.5 * uBeatSeconds);
#else
    float fut = 0.0;
#endif
    float litBar = step(abs(px - 0.5) * 2.0, 0.3 + 0.7 * max(spec, 0.7 * fut));
    // During builds, both pillars fill upward with uCueBuild!
    float buildFill = step(py, uCueBuild);
    litBar = mix(litBar, buildFill, build);
    // One cover swatch a pillar, swapped by the snare, burning hot at the top.
    float leftSide = step(hitBase.x, wallCenter.x);
#ifdef FILM
    vec3 barHue = rigHue(coverSwatch(int(lookNumber()) + int(leftSide) * 2 + int(step(0.35, uSnare))), leftSide > 0.5);
#else
    vec3 barHue = rigHue(leftSide > 0.5 ? uColorA : uColorD, leftSide > 0.5);
#endif
    barHue *= 1.0 + 0.8 * smoothstep(0.6, 1.0, py);
    wallCol = uColorDeep * 0.15 + barHue * (0.18 + 1.15 * litBar) * cell;
    wallCol += rigHot() * 0.9 * build * step(abs(py - uCueBuild), 0.04) * cell;
    wallMask = 1.0;
    hitDist = tBase;
    return;
  }

  // Vertical rear steel support columns behind the wall wings.
  float colX = abs(abs(hitBase.x - wallCenter.x) - (wallS + 0.85));
  if (colX < 0.09 && hitBase.y > STAGE_Y && hitBase.y < TRUSS_Y) {
    float lattice = smoothstep(0.06, 0.02, abs(fract(hitBase.y * 2.6) - 0.5));
    float edge = smoothstep(0.09, 0.03, colX);
    wallCol = uColorDeep * 0.25 + (spread * 0.45 + uColorD * 0.08) * max(edge * 0.45, lattice);
    wallMask = edge;
    hitDist = tBase;
  }
}

// Compute 3D overhead truss canopy + left/right vertical side truss towers.
void evalTrusses(highp vec3 camPos, highp vec3 rd, vec3 tint, vec3 spread,
                 float maxDist, out vec3 trussCol, out float trussMask) {
  trussCol = vec3(0.0);
  trussMask = 0.0;
  float bestT = maxDist;

  // 1. Overhead ceiling truss grid plane at Y = TRUSS_Y.
  if (rd.y > 0.01) {
    highp float tc = (TRUSS_Y - camPos.y) / rd.y;
    if (tc > 0.2 && tc < bestT) {
      highp vec3 hc = camPos + rd * tc;
      if (abs(hc.x) < SIDE_X + 0.18 && hc.z > -2.55 && hc.z < 2.2) {
        float px = clamp(tc * 0.004, 0.012, 0.06);
#ifdef FILM
        float zFront = smoothstep(0.11 + px, 0.04, abs(hc.z - FRONT_ARCH_Z));
        float zMid = smoothstep(0.11 + px, 0.04, abs(hc.z - MID_ARCH_Z));
        float zBack = smoothstep(0.11 + px, 0.04, abs(hc.z - BACK_ARCH_Z));
        float bridge = max(zFront, max(zMid, zBack));
        float rail = smoothstep(0.12 + px, 0.04, abs(abs(hc.x) - SIDE_X));
#else
        float dz = min(abs(hc.z - FRONT_ARCH_Z), min(abs(hc.z - MID_ARCH_Z), abs(hc.z - BACK_ARCH_Z)));
        float bridge = clamp((0.11 + px - dz) / (0.07 + px), 0.0, 1.0);
        float rail = clamp((0.12 + px - abs(abs(hc.x) - SIDE_X)) / (0.08 + px), 0.0, 1.0);
#endif
        // Cross lattice struts along the bridges and side rails.
#ifdef FILM
        float zigB = smoothstep(0.04 + px, 0.015, abs(abs(fract(hc.x * 2.2) - 0.5) * 0.16 - 0.08));
        float zigR = smoothstep(0.04 + px, 0.015, abs(abs(fract(hc.z * 2.2) - 0.5) * 0.16 - 0.08));
#else
        float zigB = step(0.5, fract(hc.x * 4.4));
        float zigR = step(0.5, fract(hc.z * 4.4));
#endif
        float metal = max(bridge * (0.55 + 0.45 * zigB), rail * (0.55 + 0.45 * zigR));
        if (metal > 0.05) {
          float fog = exp(-tc * 0.07);
          vec3 steel = uColorDeep * 0.35 + spread * 0.65 + uColorD * 0.10 + rigHot() * 0.08 * metal;
          trussCol = mix(tint * 0.1, steel, fog);
          trussMask = metal * fog;
          bestT = tc;
        }
      }
    }
  }

  // 2. Left & right side vertical truss towers at X = +-SIDE_X.
  if (abs(rd.x) > 0.01) {
    float sgn = rd.x > 0.0 ? 1.0 : -1.0;
    highp float ts = (sgn * SIDE_X - camPos.x) / rd.x;
    if (ts > 0.2 && ts < bestT) {
      highp vec3 hs = camPos + rd * ts;
      if (hs.y > STAGE_Y && hs.y < TRUSS_Y + 0.08 && hs.z > -2.4 && hs.z < 1.6) {
        float px = clamp(ts * 0.004, 0.012, 0.06);
#ifdef FILM
        float c0 = smoothstep(0.10 + px, 0.04, abs(hs.z - FRONT_ARCH_Z));
        float c1 = smoothstep(0.10 + px, 0.04, abs(hs.z - MID_ARCH_Z));
        float c2 = smoothstep(0.10 + px, 0.04, abs(hs.z - BACK_ARCH_Z));
        float topBar = smoothstep(0.10 + px, 0.04, abs(hs.y - (TRUSS_Y - 0.25)));
        float post = max(max(c0, c1), max(c2, topBar));
        float brace = smoothstep(0.05 + px, 0.015, abs(fract(hs.y * 2.4) - 0.5));
#else
        float dp = min(min(abs(hs.z - FRONT_ARCH_Z), abs(hs.z - MID_ARCH_Z)), min(abs(hs.z - BACK_ARCH_Z), abs(hs.y - (TRUSS_Y - 0.25))));
        float post = clamp((0.10 + px - dp) / (0.06 + px), 0.0, 1.0);
        float brace = step(0.5, fract(hs.y * 4.8));
#endif
        float metal = post * (0.55 + 0.45 * brace);
        if (metal > 0.05) {
          float fog = exp(-ts * 0.07);
          vec3 steel = uColorDeep * 0.35 + spread * 0.65 + uColorD * 0.10 + rigHot() * 0.07 * metal;
          trussCol = mix(tint * 0.1, steel, fog);
          trussMask = metal * fog;
        }
      }
    }
  }
}

void main() {
  highp vec2 p = centered();
  Cam3D cam = camera3D();
  highp vec3 rd = normalize(cam.fwd * cam.focal + cam.right * p.x + cam.up * p.y);

  float rigE = rigEnergy();
  float land = landing();
  float calm = slowSong();
  float snap = kickSnap();
  float build = building() * smoothstep(0.0, 0.4, uCueBuild);
  vec3 tint = hazeTint();
  // Smoke lit enough to read: a dark cover's haze lifted by multiplying.
  tint *= max(1.0, 0.2 / max(peakOf3(tint), 0.02));
  vec4 cfg = stageConfig();

  // Atmospheric 3D volumetric haze projected along the view ray.
  highp vec2 rayAng = rd.xy / (0.45 + abs(rd.z));
  highp vec2 hq = rayAng * vec2(1.45, 2.2) + vec2(0.04, -0.02) * uDrive * 0.55;
#ifdef FILM
  hq += 0.32 * fbmSlope(hq * 0.5 + 3.0);
#endif
  vec2 hz = fbm2(hq);
  float haze = 0.3 + 0.45 * (hz.x * 0.72 + hz.y * 0.35);
  float density = 0.62 + 0.42 * uBass + 0.22 * (1.0 - rigE);
  float lift = smoothstep(0.65, -0.45, rd.y);
  // Keep chorus/drop atmosphere luminous so zero >35% dead-black traps occur.
  vec3 room = tint * (0.09 + 0.06 * calm + 0.12 * rigE + 0.1 * fanOutOf(land) + (0.14 + 0.10 * calm) * haze * density) * (0.75 + 0.55 * lift);
  // Subtle stage cyclorama uplight behind the center rig.
  float stageGlow = exp(-dot(rayAng - vec2(0.0, 0.05), rayAng - vec2(0.0, 0.05)) * 2.2);
  room += rigHue(uColorC, false) * (0.06 + 0.09 * rigE + 0.08 * land) * stageGlow;

  // Temporal haze trails & scatter from uPrev around the projected 3D focus.
  highp vec3 fProj = project3D(cam, focusPoint3D());
  highp vec2 fUv = fProj.xy;
  float step60 = uDt * 60.0;
  float zoom = 1.0 - (0.004 + 0.006 * rigE + 0.01 * snap) * step60;
  highp vec2 q = fUv + (p - fUv) * zoom;
  vec3 prev = texture(uPrev, toUv(q)).rgb;
  float keep = (0.38 + 0.10 * rigE - 0.18 * land) * (1.0 - 0.65 * cam.whip);
  keep = mix(keep, 0.82, uStop);
  keep = pow(max(keep, 0.0), step60);

#ifdef FILM
  vec3 spread = vec3(0.0);
  for (int k = 0; k < 6; k++) {
    float a = float(k) * 2.39996 + haze * 3.0;
    float r = 0.014 + 0.015 * float(k);
    spread += texture(uPrev, toUv(q + r * vec2(cos(a), sin(a)))).rgb;
  }
  spread /= 6.0;
#else
  vec3 spread = prev;
#endif
  vec3 glowing = max(spread - room, 0.0);
  float lum = dot(glowing, vec3(0.3, 0.5, 0.2));
  float scatter = (0.16 - 0.04 * rigE) * (0.55 + haze) * density * (1.0 - 0.55 * land);
#ifdef FILM
  vec3 lit = glowing * scatter + glowing * (lum / (1.0 + 2.2 * lum)) * (0.06 + 0.16 * uHit) * haze * (1.0 - 0.7 * land);
  // The haze never piles up into fog: what it scatters stays under the beams.
  lit /= 1.0 + 2.0 * dot(lit, vec3(0.3, 0.5, 0.2));
#else
  vec3 lit = glowing * scatter / (1.0 + 2.0 * lum * scatter);
#endif
  vec3 color = room + lit + max(prev - room, 0.0) * keep;

  // Rear 3D video wall & flanking spectrum pillars.
  vec3 wallCol;
  float wallMask;
  float wallDist;
  evalBackWall(cam.pos, rd, cfg, tint, spread, rigE, land, build, wallCol, wallMask, wallDist);
  if (wallMask > 0.001) {
    color = mix(color, wallCol, wallMask);
  }

  // 3D overhead trusses & vertical side towers.
  vec3 trussCol;
  float trussMask;
  evalTrusses(cam.pos, rd, tint, spread, wallDist, trussCol, trussMask);
  if (trussMask > 0.001) {
    color = mix(color, trussCol, trussMask);
  }

  // 3D wet reflective stage & arena floor at Y = STAGE_Y.
  if (rd.y < -0.005) {
    highp float tf = (STAGE_Y - cam.pos.y) / rd.y;
    if (tf > 0.1 && tf < wallDist && tf < 24.0) {
      highp vec3 fh = cam.pos + rd * tf;
      float fog = exp(-tf * 0.065);

      // Perspective stage floor ripple.
#ifdef FILM
      float ripple = fbm(vec2(fh.x * 1.15, fh.z * 1.45 - uTime * 0.45)) - 0.5;
      // Reprojected reflection from uPrev + direct analytic reflection of the 3D wall!
      highp vec3 refRd = normalize(vec3(rd.x + ripple * 0.035 * (1.0 + 1.5 * snap), -rd.y, rd.z));
#else
      // The TV's floor is still water: a plain mirror.
      highp vec3 refRd = vec3(rd.x, -rd.y, rd.z);
#endif
      highp vec3 refPt = fh + refRd * 3.5;
      highp vec3 refProj = project3D(cam, refPt);
      vec3 prevRef = refProj.z > NEAR_Z ? texture(uPrev, toUv(refProj.xy)).rgb : vec3(0.0);

#ifdef FILM
      vec3 wallRefCol;
      float wallRefMask;
      float wallRefDist;
      evalBackWall(fh + vec3(0.0, 0.01, 0.0), refRd, cfg, tint, spread, rigE, land, build, wallRefCol, wallRefMask, wallRefDist);
      vec3 refCombined = max(prevRef * 0.72, wallRefCol * wallRefMask * 0.75);
#else
      // The TV reflects only last frame's picture (the wall included).
      vec3 refCombined = prevRef * 0.85;
#endif
      float graze = 1.0 - clamp(-rd.y, 0.0, 1.0);
      float fresnel = 0.35 + 0.65 * graze * graze;
      // A black wet floor: its reflections keep the colours they reflect.
      vec3 floorTint = vec3(1.0);

      // Subtle architectural stage deck grid lines for strong 3D horizon cues.
#ifdef FILM
      float grid = max(
        smoothstep(0.035, 0.01, abs(fract(fh.x * 0.8) - 0.5)),
        smoothstep(0.035, 0.01, abs(fract(fh.z * 0.8) - 0.5))
      ) * exp(-tf * 0.14);
#else
      vec2 gl2 = abs(fract(fh.xz * 0.8) - 0.5);
      float grid = step(max(gl2.x, gl2.y), 0.02) / (1.0 + 0.14 * tf);
#endif

      vec3 floorCol = tint * (0.1 + 0.05 * calm + 0.08 * haze + 0.1 * fanOutOf(land))
                    + refCombined * floorTint * (0.48 + 0.35 * land + 0.25 * snap) * fresnel
                    + uColorD * grid * (0.08 + 0.10 * rigE);

      // Expanding 3D radial kick shockwave across (fh.x, fh.z).
      float ringR = length(fh.xz - vec2(0.0, -0.35));
      float ringWave = exp(-abs(ringR - (1.0 - uHit) * 3.6) * 6.0) * uHit * 0.65;
      floorCol += uColorA * 1.5 * ringWave;

      // 3D Curved Stage Front LED Score Lip along zEdge = 1.08 - 0.065 * x^2.
      float zEdge = 1.08 - 0.065 * fh.x * fh.x;
      float lipDist = abs(fh.z - zEdge);
      if (lipDist < 0.13 && abs(fh.x) < 3.45) {
        float sx = abs(fh.x) / 3.45;
        float row = clamp((fh.z - (zEdge - 0.13)) / 0.26 * 4.0, 0.0, 3.99);
        float bulb = smoothstep(0.48, 0.28, abs(fract(fh.x * 9.0) - 0.5))
                   * smoothstep(0.48, 0.28, abs(fract(row) - 0.5));
        vec3 ledColor;
        if (row < 2.5) {
          float lv = spectrum(0.04 + sx * 0.8) * (0.75 + 0.6 * uHit);
          float on = step((2.5 - row) * 0.33, lv * 1.2);
          float fill = building() * clamp(1.0 - (beatsLeft() - 1.0) / 16.0, 0.0, 1.0);
          on = mix(on, step(1.0 - fill, sx), building());
          ledColor = rigHue(mix(uColorA, uColorD, step(0.5, fract(floor(fh.x * 9.0) * 0.25 + floor(uBeats / 4.0) * 0.5))), true) * (0.20 + (1.35 + 1.1 * fill) * on);
          ledColor += rigHot() * 2.2 * building() * step(0.02, fill) * step(abs(sx - (1.0 - fill)), 0.035);
#ifdef FILM
          highp float n16 = floor(uBeats * 4.0);
          float at = mod(floor(fh.x * 9.0) - n16 * 3.0, 24.0);
          ledColor += rigHot() * step(at, 2.5) * (0.25 + 1.5 * uHat) * rigE;
#endif
        } else {
#ifdef FILM
          highp float ahead = sx * 2.0;
          float kScore = score(SCORE_KICK, ahead);
          float sScore = score(SCORE_SNARE, ahead);
          float nowPulse = exp(-sx * 24.0);
          ledColor = uColorE * kScore * 2.4 + uColorF * sScore * 2.4;
          ledColor += rigHot() * nowPulse * (0.35 + 1.5 * uHit);
#else
          // The TV's lip: its front row only shows now's kick.
          ledColor = uColorE * (0.2 + 2.0 * uHit);
#endif
        }
        floorCol = mix(floorCol, ledColor * bulb + tint * 0.04, 0.92);
      }

      // 3D Receding Runway Score Rails at X = +-2.45 (perspective speed lines into stage!).
#ifdef FILM
      float railDist = abs(abs(fh.x) - 2.45);
#else
      // The TV leaves the score rails out.
      float railDist = 9.0;
#endif
      if (railDist < 0.095 && fh.z > -2.35 && fh.z < 3.6) {
        float tz = (fh.z + 2.35) / 5.95;
        highp float ahead = tz * 2.2;
        float kRun = score(SCORE_KICK, ahead);
        float sRun = score(SCORE_SNARE, ahead);
        float dash = smoothstep(0.46, 0.24, abs(fract(fh.z * 5.0) - 0.5)) * smoothstep(0.095, 0.04, railDist);
        vec3 runCol = uColorA * (0.25 + 2.2 * kRun) + uColorD * 2.0 * sRun * (1.0 - kRun);
        floorCol += runCol * dash;
      }

      color = mix(room, floorCol, fog);
    }
  }

  // Crowd silhouettes only when camera is near audience height, framing bottom edge.
  float showCrowd = smoothstep(0.35, -0.30, cam.pos.y) * (1.0 - calm * 0.5);
  if (showCrowd > 0.05 && p.y < -0.34) {
    highp float cx = p.x * 13.0 + uSeed * 17.0;
    float headCell = floor(cx);
    float dx = (fract(cx) - 0.5 - 0.25 * (hash12(vec2(headCell, 5.0)) - 0.5)) / 13.0;
    float jump = 0.011 * uHit * step(0.4, hash12(vec2(headCell, floor(uBeats))));
    float headH = 0.036 + 0.03 * hash12(vec2(headCell, 3.0));
    float r = 0.019;
    float head = headH + jump - r + sqrt(max(r * r - dx * dx, 0.0)) - step(r, abs(dx));
    float shoulders = headH + jump - 0.040 - 0.22 * max(abs(dx) - 0.025, 0.0);
    float up = 0.05 + 0.5 * land + 0.25 * rigE * clamp(uDrums * 2.0, 0.0, 1.0);
    float hand = step(hash12(vec2(headCell, 7.0)), up);
    float armX = dx * 13.0 - (hash12(vec2(headCell, 9.0)) - 0.5) * 0.5;
    float arm = hand * smoothstep(0.11, 0.06, abs(armX)) * (0.10 + 0.025 * uHit);
    float top = -0.46 + max(max(head, shoulders), arm) + 0.003 * sin(p.x * 180.0);
    float crowd = smoothstep(top + 0.002, top - 0.002, p.y) * showCrowd;
    vec3 rim = (lit + spread * 0.55) * 1.4 * exp(-max(top - p.y, 0.0) * 80.0);
    color = mix(color, uColorDeep * 0.06 + rim, crowd);
  }

  // A soft shoulder, so piled-up light rolls off instead of going to cream.
  float L = dot(color, vec3(0.3, 0.5, 0.2));
  color *= L > 0.8 ? (0.8 + (L - 0.8) / (1.0 + 1.5 * (L - 0.8))) / L : 1.0;

  // Subtle dither against dark gradient banding.
  color += (hash12(gl_FragCoord.xy + fract(uTime) * 91.0) - 0.5) / 128.0;
  fragColor = vec4(max(color, 0.0), 1.0);
}
#endif
