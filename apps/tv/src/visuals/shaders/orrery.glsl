// ORRERY: a lit orrery of the next two bars, flown through by a moving
// camera. The cover is the sun, a sphere in the middle of the system
// lighting everything; round it, one orbit for each part of the band
// (kicks, snares, hats, the bass, the lead) as glowing tubes, each tilted
// a little about the line from the sun to the "now" gate at the front, so
// every orbit still passes through the gate; under them a polished floor
// that catches the sun, mirrors the orbits, and carries the spectrum to
// come as a turning ring of tiles; round the bass's orbit a fence of glass
// columns as tall as the bass to come. Every body on an orbit IS a hit to
// come (`orrery.vert`), as far round from the gate as it is in the future,
// so the system turns in time and each fires as it crosses the gate.
//
// Colours are the cover's own: one swatch for each part, made brighter or
// darker by more or less light (never past full, since the scene's target
// clips each channel on its own), never washed toward white or mixed with
// another hue; only the tiniest cores burn `uColorHot`.
//
// The camera (its side, height, distance) changes with each part of the
// song and every eight bars, snapping to its new place in half a beat,
// and drifts between. A build dives it to the floor and in while the
// orbits flatten, tighten, and wind faster; the landing throws it up and
// back with a wide lens, flings the orbits open like a gimbal, and sends a
// shell of the sun's light out through the system; the drop holds it
// wide and open. A kick pushes the camera in and swells the sun, a snare
// twists the orbits and runs a shock round its own, the hats glint on the
// tubes, the bass raises the fence.

// How much of a turn the beats to come take.
const float SWEEP = 0.86;
// The gate's angle round the sun: the front, toward the camera.
const float NOW = -1.5708;
// The floor under the system, and the sun's radius.
const float FLOOR_Y = -0.42;
const float SUN_R = 0.3;

// This frame's world, worked out once a frame on the CPU (`orrery.rs`,
// the lab's `orrery.ts`): the camera, its axes, and its lens; the system's
// scale, the beats round an orbit, the way the orbits turn; each orbit's
// radius and tilt (the sine, the cosine, the angle); the lit orbit, the
// last bar's tightening, the landing's punch, the shell after it; the
// shell's and the sun's radii, the seconds of score held, the build's
// wind-up; the cover's average colour and the chrome.
uniform highp vec4 uOrreryEye;
uniform highp vec4 uOrreryRight;
uniform highp vec4 uOrreryUp;
uniform highp vec4 uOrreryForward;
uniform highp vec4 uOrreryOrbits[5];
uniform highp vec4 uOrreryMoment;
uniform highp vec4 uOrreryMore;
uniform highp vec4 uOrreryBuild;
uniform highp vec4 uOrreryCover;

highp vec3 gPos;
highp vec3 gFw;
highp vec3 gRt;
highp vec3 gUp;
float gF;
float gScale;
float gLook;
float gSign;
float gLitOrbit;
vec3 gAvg;
vec3 gChrome;
float gTight;

float beatSec() {
  return max(uBeatSeconds, 0.2);
}

float punch() {
  return uOrreryMoment.z;
}

float supernova() {
  return uOrreryMoment.w;
}

float reach() {
  return uOrreryMore.z;
}

float windUp() {
  return uOrreryMore.w;
}

float orbitRadius(int i) {
  return uOrreryOrbits[i].x;
}

// A swatch at full strength (its brightest channel at one): light makes
// it brighter or darker by multiplying this, never past one.
vec3 swatch(vec3 c) {
  return c / max(peakOf3(c), 1e-3);
}

// Each part's own colour: the kick the cover's strong colour, the snare
// its second, the rest chrome (the bass's columns take theirs from the
// cover beneath them).
vec3 partHue(int part) {
  return part == 0 ? swatch(uColorA) : part == 1 ? swatch(uColorD) : gChrome;
}

// The palette colour nearest a colour picked off the cover, at the
// pick's lightness: whatever a sample blends at an edge (red beside blue
// reading purple), what lights the scene is one of the cover's own.
vec3 nearestSwatch(vec3 c) {
  float peak = peakOf3(c);
  vec3 dir = c / max(peak, 1e-3);
  vec3 best = gChrome;
  float bestD = dot(dir - gChrome, dir - gChrome);
  vec3 options[5];
  options[0] = swatch(uColorA);
  options[1] = swatch(uColorB);
  options[2] = swatch(uColorD);
  options[3] = swatch(uColorE);
  options[4] = swatch(uColorF);
  for (int i = 0; i < 5; i++) {
    vec3 d = dir - options[i];
    float dd = dot(d, d);
    if (dd < bestD) {
      bestD = dd;
      best = options[i];
    }
  }
  return best * max(peak, 0.3);
}

void setup() {
  gPos = uOrreryEye.xyz;
  gF = uOrreryEye.w;
  gRt = uOrreryRight.xyz;
  gScale = uOrreryRight.w;
  gUp = uOrreryUp.xyz;
  gLook = uOrreryUp.w;
  gFw = uOrreryForward.xyz;
  gSign = uOrreryForward.w;
  gLitOrbit = uOrreryMoment.x;
  gTight = uOrreryMoment.y;
  gAvg = uOrreryCover.rgb;
  gChrome = vec3(uOrreryCover.w);
}

// Where a hit `ahead` seconds out is round its orbit, and back.
highp float angleAt(highp float ahead) {
  return NOW + gSign * TAU * SWEEP * (ahead / beatSec()) / gLook;
}

highp float aheadAt(highp float angle) {
  highp float a = (angle - NOW) * gSign;
  a = mod(a + 0.1 * TAU, TAU) - 0.1 * TAU;
  return a / (TAU * SWEEP) * gLook * beatSec();
}

// `p` tilted by the orbit whose tilt has sine `s` and cosine `c`.
highp vec3 tilted(highp vec3 p, float s, float c) {
  return vec3(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
}

// A point round orbit `part`, `lift` above its plane.
highp vec3 orbitPoint(int part, highp float angle, float lift) {
  highp vec4 orbit = uOrreryOrbits[part];
  float r = orbit.x * (1.0 + 0.12 * uSnare);
  return tilted(vec3(cos(angle) * r, lift, sin(angle) * r), orbit.y, orbit.z);
}

// The bass to come at the fence's column `ahead` seconds out.
float bassAt(highp float ahead, float column) {
  if (hasScore() > 0.5) return score(SCORE_BASS, ahead);
  return uBass * (0.45 + 0.55 * hash12(vec2(column, 3.1)));
}

#ifndef LAYER
// The orbits' light along a ray, up to `tMax`; past `tNear` (the fence's
// near face) dimmed by `veil`.
vec3 orbits(highp vec3 ro, highp vec3 rd, highp float tMax, highp float tNear, float veil, bool detail) {
  vec3 sum = vec3(0.0);
  highp float pixel = 1.0 / (gF * uRes.y);
  // Every orbit's test is scalar: with b the ray's run along the eye's
  // line to the sun and rr the eye's distance squared (the same for the
  // frame), where the ray meets an orbit's plane, the nearest point of
  // the circle to it, and how far the ray passes from that point.
  highp float b = dot(ro, rd);
  highp float rr = dot(ro, ro);
  // A ray that passes wide of the outermost orbit meets none of them.
  highp float wide = orbitRadius(4) * 1.25 + 0.1;
  if (rr - b * b > wide * wide) return sum;
  for (int i = 0; i < 5; i++) {
#ifndef FILM
    // On the TV the bass's tube is left to the tops of its columns.
    if (i == 3) continue;
#endif
    highp vec4 orbit = uOrreryOrbits[i];
    float s = orbit.y;
    float c = orbit.z;
    highp float den = c * rd.y - s * rd.x;
    if (abs(den) < 1e-4) continue;
    highp float tp = (s * ro.x - c * ro.y) / den;
    if (tp <= 0.0) continue;
    highp float r = orbit.x;
    highp float qq = max(rr + tp * (2.0 * b + tp), 1e-8);
    highp float k = r * inversesqrt(qq);
    highp float tc = k * (b + tp) - b;
    if (tc > tMax || tc < 0.05) continue;
    highp float d = sqrt(max(r * r + rr - 2.0 * k * (rr + tp * b) - tc * tc, 0.0));
    float tube = (i == 0 ? 0.017 : 0.012) * gScale;
    float px = float(tc * pixel);
    float width = max(tube, 1.3 * px);
    float across = float(d) / width;
#ifdef FILM
    if (across > 8.0) continue;
#else
    if (across > 3.5) continue;
#endif
    float core = clamp(1.0 - across, 0.0, 1.0);
    // The tube lit as a round thing: its middle toward the eye brightest.
    float shade = sqrt(core);
#ifdef FILM
    float halo = exp(-across * 0.9) * 0.06 * min(tube / width, 1.0);
#else
    float halo = 0.06 / (1.0 + across * across) * min(tube / width, 1.0);
#endif

    highp vec3 on = (ro + rd * tp) * k;
    highp float angle = atan(on.z, on.x * c + on.y * s);
    highp float ahead = aheadAt(angle);
    float inReach = step(-0.9 * beatSec(), float(ahead)) * step(float(ahead), reach());
    highp float beatsAt = uBeats + ahead / beatSec();
    float tick = smoothstep(0.07, 0.0, abs(float(fract(beatsAt + 0.5)) - 0.5));
    tick *= mix(0.5, 1.0, step(float(fract(beatsAt / 4.0 + 0.03)), 0.06));
    float gate = exp(-abs(float(ahead)) / beatSec() * 4.0);
    float level = (i == int(gLitOrbit) ? 0.75 : 0.45) + 0.5 * tick * inReach + 0.45 * gate + (i == 2 ? 1.2 * uHat : 0.0) + 0.9 * uOrreryBuild.x;
    float shock = 0.0;
    if (i == 1) {
      // The snare's shock, round its orbit both ways from the gate, in
      // the snare's colour.
      float from = abs(float(angle - NOW));
      from = min(from, TAU - from);
      float front = (1.0 - uSnare) * 3.1;
      shock = 1.5 * uSnare * exp(-abs(from - front) * 5.0);
    }
    float glint = 0.0;
    if (detail) {
      // The hats glint off the tubes, at places that move with the beat.
      highp float cell = floor(angle * 26.0 + float(i) * 7.0);
      float g = hash12(vec2(cell, floor(uBeats * 2.0) + float(i)));
      glint = step(0.8, g) * uHat * pow(shade, 6.0);
    }
    // The lit orbit glows in its part's colour, the rest are chrome,
    // with studs of the part's colour on the beats.
    vec3 hue = partHue(i);
    vec3 tubeHue = i == int(gLitOrbit) ? hue : gChrome;
    float stud = (0.9 * tick * inReach + 0.6 * gate + shock) * core;
    vec3 light = tubeHue * min(level * (0.35 + 0.65 * shade), 1.0) * core * (1.0 - min(stud, 1.0)) + hue * min(stud, 1.0)
      + tubeHue * halo * level;
    light += gChrome * glint * 0.8 + hue * pow(core, 10.0) * gate * 0.3;
    sum += light * (tc > tNear ? veil : 1.0);
  }
  return sum;
}

// The fence: glass columns round the bass's orbit, a quarter beat each,
// as tall as the bass then. `t` is the ray's distance to the cylinder;
// returns its light (rgb) and how much it covers (a), 0 if the ray
// passes between or over the columns.
vec4 fence(highp vec3 ro, highp vec3 rd, highp float t, bool inner) {
  if (t <= 0.0) return vec4(0.0);
  highp vec3 p = ro + rd * t;
  // Above the tallest a column can be, or under the floor: nothing here.
  float highest = (0.03 + 1.05 * 1.7) * gScale + 0.5 * punch();
  if (p.y < FLOOR_Y || p.y > FLOOR_Y + highest) return vec4(0.0);
  highp float ahead = aheadAt(atan(p.z, p.x));
  if (ahead > reach() || ahead < -0.9 * beatSec()) return vec4(0.0);
  highp float quarters = (uBeats + ahead / beatSec()) * 4.0;
  highp float column = floor(quarters);
  float within = float(quarters - column);
  float gap = smoothstep(0.06, 0.12, within) * smoothstep(0.94, 0.88, within);
  if (gap <= 0.0) return vec4(0.0);
  highp float columnAhead = ((column + 0.5) / 4.0 - uBeats) * beatSec();
  float bass = bassAt(columnAhead, float(column));
  float tall = (0.03 + 1.05 * bass * sqrt(bass) * (1.0 + 0.7 * uBass)) * gScale * (1.0 - 0.75 * gTight) + 0.5 * punch();
  // Rising in at the far end of the reach.
  tall *= smoothstep(reach(), reach() - beatSec(), float(ahead));
  float y = float(p.y - FLOOR_Y);
  if (y < 0.0 || y > tall) return vec4(0.0);
  float up = y / max(tall, 1e-3);
  float rim = smoothstep(0.9, 0.97, up + 0.012 / max(tall, 1e-3));
  // The hats light a band round the tops, three times the rim, in chrome.
  float cap = smoothstep(1.0 - 0.3 * uHat, 1.0 - 0.25 * uHat, up) * step(0.05, uHat);
  float edge = 1.0 - smoothstep(0.0, 0.1, within) * smoothstep(1.0, 0.9, within);
  float gate = exp(-abs(float(ahead)) / beatSec() * 3.0);
  // Brushed silver, its edges and top lit in one of the cover's colours
  // (one a column, in turn): one hue a surface, never a tint over grey.
  vec3 hue = swatch(uPalette[int(mod(float(column), 4.0))]);
  float metal = (0.18 + 0.32 * up) * (0.55 + 0.7 * bass) + 0.3 * gate;
  if (inner) {
    // The inside faces the sun.
    metal += 0.25 / max(float(dot(p, p)), 0.4);
  }
  float lit = max(edge, rim);
  // The build's riser lights every rim at once, faster as it nears.
  lit = max(lit, smoothstep(0.75, 0.97, up) * uOrreryBuild.x);
  vec3 color = gChrome * min(metal, 0.9) * (1.0 - lit) + hue * min(0.75 + 0.4 * gate, 1.0) * lit;
  color = mix(color, gChrome, cap * 0.95);
  return vec4(color * gap, gap * mix(0.82, 1.0, max(lit, cap)));
}

void main() {
  setup();
  highp vec2 uv = centered();
  highp vec3 ro = gPos;
  highp vec3 rd = normalize(gFw * gF + uv.x * gRt + uv.y * gUp);
  float nova = supernova();
  highp float shellR = uOrreryMore.x;

  // The sun.
  float sunR = uOrreryMore.y;
  highp float b = dot(ro, rd);
  highp float cc = dot(ro, ro) - sunR * sunR;
  highp float hs = b * b - cc;
  highp float tSun = hs > 0.0 ? -b - sqrt(hs) : 1e4;
  highp float closest = sqrt(max(dot(ro, ro) - b * b, 0.0));

  // The floor.
  highp float tFloor = rd.y < -1e-4 ? (FLOOR_Y - ro.y) / rd.y : 1e4;

  // The fence's cylinder.
  highp float rb = orbitRadius(3);
  highp float fa = dot(rd.xz, rd.xz);
  highp float fb = dot(ro.xz, rd.xz);
  highp float fc = dot(ro.xz, ro.xz) - rb * rb;
  highp float fh = fb * fb - fa * fc;
  highp float tNear = 1e4;
  highp float tFar = 1e4;
  if (fh > 0.0) {
    tNear = (-fb - sqrt(fh)) / fa;
    tFar = (-fb + sqrt(fh)) / fa;
  }

  highp float tOpaque = min(tSun, tFloor);
  vec3 color;
  vec3 light = swatch(uColorA);
  if (tSun < tFloor) {
    // The cover on the sun, facing the eye, lit from within, its limb in
    // the cover's colour.
    highp vec3 n = normalize(ro + rd * tSun);
    float face = clamp(float(-dot(n, rd)), 0.0, 1.0);
    highp vec2 cuv = 0.5 + 0.5 * vec2(dot(n, gRt), dot(n, gUp)) / 0.92;
    color = cover(cuv) * (0.56 + 0.26 * face) * (1.0 + 0.1 * uHit + 0.3 * uOrreryBuild.x);
    color += light * pow(1.0 - face, 3.0) * 0.8;
  } else if (tFloor < 1e3) {
    highp vec3 p = ro + rd * tFloor;
    highp vec2 fp = p.xz;
    float rad = float(length(fp));
    float d2 = float(dot(p, p));
    // The sun's light on the floor: a wide pool in the anchor's colour.
    float lit = 0.5 * (-FLOOR_Y) / (d2 * sqrt(d2)) * (1.0 + 0.4 * uBass) * gScale;
    // Saturating smoothly: a clamp would leave a flat disc with an edge.
    float pool = 0.42 * lit / (lit + 0.42);
    // Polished steel lit by the sun in a smooth pool: the floor stays
    // neutral, and the colours are the light's.
    vec3 own = gChrome * 0.55;
    float held = min(1.0, 0.42 / max(dot(gAvg, vec3(0.3, 0.55, 0.15)), 0.1));
    float px = float(tFloor) / (gF * uRes.y);
    // Steel where the sun doesn't reach, and the sun's own hue where it
    // does: one light on the floor, never its colour over a grey.
    float pooled = pool / 0.42;
    pooled *= pooled * pooled;
    color = (own * 0.24 * (1.0 - pooled) + light * 0.5 * pooled) * (1.0 - 0.3 * windUp() - 0.3 * gTight) * (1.0 - 0.45 * punch()) * held;
    if (uSnare > 0.05) {
      // The snare flashes spokes across the floor, turning with each hit.
      highp float spoke = atan(fp.y, fp.x) * 8.0 / TAU + floor(uBeats) * 0.37;
      float line = abs(fract(float(spoke)) - 0.5) * rad * 6.28 / 8.0;
      color += swatch(uColorD) * uSnare * smoothstep(0.03 + px, 0.0, line) * smoothstep(orbitRadius(4) * 1.5, orbitRadius(0), rad) * 0.8;
    }
    // The spectrum to come as tiles on the floor beyond the orbits, a
    // ring of rings from the low (inside) to the high, each its own
    // swatch, turning in time with the orbits.
    float r0 = orbitRadius(4) + 0.22 * gScale;
    float tileH = 0.16 * gScale;
    float ring = (rad - r0) / tileH;
    if (ring > 0.0 && ring < 14.0) {
      highp float ahead = aheadAt(atan(fp.y, fp.x));
      highp float halves = (uBeats + ahead / beatSec()) * 2.0;
      highp float cell = floor(halves);
      float along = float(halves - cell);
      float across = fract(ring);
      float band = floor(ring);
      float inside = smoothstep(0.04, 0.1, along) * smoothstep(0.96, 0.9, along)
        * smoothstep(0.05, 0.12, across) * smoothstep(0.95, 0.88, across);
      highp float cellAhead = ((cell + 0.5) / 2.0 - uBeats) * beatSec();
      float x = (band + 0.5) / 14.0;
      float v = hasScore() > 0.5 ? futureSpectrum(x, cellAhead) : spectrum(x) * 0.8;
      v *= step(-0.9 * beatSec(), float(ahead)) * step(float(ahead), reach());
      // Each tile the cover's colour where it lies.
      highp float tileAngle = angleAt(cellAhead);
      highp vec2 tileAt = vec2(cos(tileAngle), sin(tileAngle)) * (r0 + (band + 0.5) * tileH);
#ifdef FILM
      vec3 tile = nearestSwatch(cover(rot(0.015 * uSceneTime) * tileAt / (3.4 * gScale) + 0.5));
#else
      // The TV paints each band one of the cover's swatches in turn.
      vec3 tile = swatch(uPalette[int(mod(band + cell, 4.0))]);
#endif
      float gate = exp(-abs(float(ahead)) / beatSec() * 3.0);
      float level = 0.07 + 0.9 * v * v * (1.0 + 0.6 * gate) + 0.2 * gate * v;
      color = mix(color, tile * min(level, 1.0) + gAvg * 0.05, inside);
    }
    // The kick's shock out across the floor, and the landing's shell.
    float kr = (SUN_R + (1.0 - uHit) * 1.9) * gScale;
    color += light * uHit * uHit * 0.9 * (exp(-abs(rad - kr) * 30.0) + 0.5 * exp(-abs(rad - kr * 0.8) * 40.0));
    if (nova > 0.003) {
      float sr = float(sqrt(max(shellR * shellR - FLOOR_Y * FLOOR_Y, 0.0)));
      color += light * nova * exp(-abs(rad - sr) * 18.0) * 0.6;
    }
    // A polished floor: the orbits and the sun mirrored in it.
    highp vec3 rr = vec3(rd.x, -rd.y, rd.z);
    float fres = 0.3 + 0.5 * pow(1.0 - float(-rd.y), 4.0);
    highp float rb2 = dot(p, rr);
    highp float rc2 = dot(p, p) - sunR * sunR;
    if (rb2 < 0.0 && rb2 * rb2 - rc2 > 0.0) {
      color = mix(color, own * 0.7, fres * 0.4);
    } else {
      highp float rClose = sqrt(max(dot(p, p) - rb2 * rb2, 0.0));
      color += light * fres * 0.3 * exp(-max(float(rClose) - sunR, 0.0) * 9.0) * step(float(rb2), 0.0);
    }
    // Into the distance, the sun's light hangs in the air.
    float fog = 1.0 - exp(-max(float(tFloor) - 3.2, 0.0) * 0.3);
    color = mix(color, own * 0.35, fog);
  } else {
    // The sky: the horizon lit in the anchor, darkening up into the deep,
    // and far stars that glint on the hats.
    float up = max(float(rd.y), 0.0);
    color = uColorDeep * (0.5 + 0.5 * exp(-up * 5.0));
#ifdef FILM
    highp vec2 sky = vec2(atan(rd.z, rd.x) * 30.0, rd.y * 60.0);
#else
    highp vec2 sky = rd.xz / (rd.y + 0.35) * 22.0;
#endif
    highp vec2 cellS = floor(sky);
    float star = hash12(cellS);
    float dot2 = length(vec2(fract(sky) - 0.5));
    color += swatch(uColorE) * step(0.93, star) * smoothstep(0.25, 0.05, dot2) * (0.35 + 0.65 * uHat);
  }

  // The fence's far (inner) face, then the orbits, then its near face.
  vec4 far = fence(ro, rd, tFar < tOpaque ? tFar : -1.0, true);
  color = color * (1.0 - far.a) + far.rgb;
  vec4 near = fence(ro, rd, tNear < tOpaque ? tNear : -1.0, false);

  // The corona round the sun, when nothing is in front of it.
  if (-b > 0.0 && -b < tOpaque + 0.5 && tSun > 1e3) {
    float edge = max(float(closest) - sunR, 0.0);
    float corona = exp(-edge * 18.0 / gScale) * (0.07 + 0.06 * uBass + 0.08 * uHit);
    color += light * corona * (1.0 - near.a);
  }

  color += orbits(ro, rd, tOpaque, tNear, 1.0 - near.a, true);

  // The gate: a rod of light from the sun out through every orbit.
  {
    highp vec3 a0 = vec3(0.0, 0.0, -sunR);
    highp vec3 dir = vec3(0.0, 0.0, -1.0);
    highp float len = orbitRadius(4) + 0.25 * gScale;
    highp vec3 w0 = ro - a0;
    highp float bb = dot(rd, dir);
    highp float dd = dot(rd, w0);
    highp float ee = dot(dir, w0);
    highp float den = 1.0 - bb * bb;
    if (den > 1e-4) {
      highp float sRod = clamp((ee - bb * dd) / den, 0.0, len);
      highp float tRay = dot(a0 + dir * sRod - ro, rd);
      if (tRay > 0.0 && tRay < tOpaque) {
        highp float miss = length(ro + rd * tRay - (a0 + dir * sRod));
        float px = float(tRay) / (gF * uRes.y);
        float across = float(miss) / max(0.008 * gScale, 1.3 * px);
        float rod = exp(-across * across) + 0.15 * exp(-across * 0.6);
        vec3 rodHue = uSnare > 0.25 ? swatch(uColorD) : light;
        color += rodHue * rod * (0.5 + 0.8 * uSnare) * (tRay > tNear ? 1.0 - near.a : 1.0);
      }
    }
  }

  color = color * (1.0 - near.a) + near.rgb;

  // The landing's shell of the sun's light, thrown out through it all.
  if (nova > 0.003) {
    float shell = exp(-abs(float(closest) - float(shellR)) * 22.0 / gScale) * step(0.0, float(-b));
    color += light * shell * nova * 0.45;
  }

  // A stop freezes the picture.
  if (uStop > 0.01 && uSceneTime > 1.0) {
    vec3 prev = texture(uPrev, vUv).rgb;
    color = mix(color, prev, 0.97 * uStop);
  }
  // A breath of dither, so the floor's long falloffs never band.
  color += (hash12(gl_FragCoord.xy + fract(uTime * 7.0) * 91.0) - 0.5) / 110.0;
  fragColor = vec4(clamp(color, 0.0, 1.0), 1.0);
}
#endif

#ifdef LAYER
// The bodies: instrument 0 kick, 1 snare, 2 hat, 3 the lead, one slot for
// each row of the score.
const int SCORE_TEXELS = 128;

float scoreTexel(float column, int row) {
  return texelFetch(uScore, ivec2(int(column), clamp(row, 0, SCORE_TEXELS - 1)), 0).r;
}

struct Body {
  bool on;
  // Seconds until it is heard (negative: since).
  float ahead;
  float strength;
  float pitch;
  // 1 on a lead note's first row, 0 along the rest of it.
  float accent;
  float seed;
};

float rowAhead(int row) {
  return (float(row) - uScoreBehind - uScoreShift - 0.5) / max(uScoreRate, 1.0);
}

Body bodyAt(int instrument, int row) {
  Body b;
  float column = instrument == 0 ? SCORE_KICK
    : instrument == 1 ? SCORE_SNARE
    : instrument == 2 ? SCORE_HAT : SCORE_MELODY;
  float v = scoreTexel(column, row);
  float before = scoreTexel(column, row - 1);
  b.ahead = rowAhead(row);
  b.strength = v;
  b.pitch = 0.0;
  b.accent = 1.0;
  if (instrument < 3) {
    b.on = v > 0.1 && v > before * 1.25 + 0.04;
  } else {
    bool first = before == 0.0 || abs(v - before) > 0.02;
    b.on = v > 0.0 && scoreTexel(SCORE_LEAD, row) > 0.2;
    b.accent = first ? 1.0 : 0.0;
    b.pitch = v;
    b.strength = scoreTexel(SCORE_LEAD, row);
  }
  b.on = b.on && hasScore() > 0.5 && b.ahead < reach() && b.ahead > -0.5;
  b.seed = hash12(vec2(float(row) * 1.37 + float(instrument) * 31.0, v * 97.0));
  return b;
}
#endif
