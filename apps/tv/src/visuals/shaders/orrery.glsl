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

// Seconds of the score's future the system holds at most.
const float AHEAD = 6.0;
// How much of a turn the beats to come take.
const float SWEEP = 0.86;
// The gate's angle round the sun: the front, toward the camera.
const float NOW = -1.5708;
// The floor under the system, and the sun's radius.
const float FLOOR_Y = -0.42;
const float SUN_R = 0.3;

// This frame's world, worked out once (`setup`) for every pixel or vertex.
highp vec3 gPos;
highp vec3 gFw;
highp vec3 gRt;
highp vec3 gUp;
float gF;
float gScale;
float gLook;
float gSign;
float gLitOrbit;
float gRadius[5];
float gTilt[5];
// The cover's average colour, a chrome near-white, and the last bar's
// tightening before a landing.
vec3 gAvg;
vec3 gChrome;
float gTight;

float beatSec() {
  return max(uBeatSeconds, 0.2);
}

float windUp() {
  return step(uCueIn, 98.0) * clamp(uCueBuild, 0.0, 1.0);
}

float landedBy() {
  return max(uDrop, smoothstep(0.0, 0.15, uCueLanded));
}

// How far through the two bars after the latest landing, 0 to 1.
float sinceLanding() {
  return clamp(uCueSince / (8.0 * beatSec()), 0.0, 1.0);
}

// The landing's blow: full on its frame, mostly gone in a beat.
float punch() {
  float t = max(uCueSince, 0.0) / beatSec();
  return landedBy() * exp(-t * 1.4) * step(uCueSince, 30.0);
}

// The last bar before a landing, 0 to 1: everything pulls in.
float tighten() {
  return step(uCueIn, 98.0) * smoothstep(4.0 * beatSec(), 0.0, uCueIn);
}

// The supernova shell's life over two bars.
float supernova() {
  return landedBy() * (1.0 - sinceLanding()) * step(0.0, uCueSince);
}

// The four bars after a landing: the drop holds a wider, open system.
float afterLanding() {
  return landedBy() * smoothstep(16.0, 10.0, uCueSince / beatSec());
}

// The programme for a block of eight bars in a part of the song: the
// camera's side (x), height (y, an elevation), distance (z), and which
// orbit is lit (w, 0 to 4).
vec4 programmeOf(highp float block) {
  float h = hash12(vec2(uSection * 7.31 + 1.7, block * 3.17 + 0.5 + uSeed));
  float k = hash12(vec2(block * 5.9 + 2.3, uSection * 1.3 + uSeed * 11.0));
  return vec4(1.5 * (h - 0.5), 0.3 + 0.42 * k, 2.35 + 0.75 * fract(h * 7.7), floor(fract(k * 5.3) * 5.0));
}

// This moment's programme: a new block snaps in over its first half beat.
vec4 programme() {
  highp float bars = floor(uBeats / 4.0);
  highp float block = floor(bars / 8.0);
  vec4 now = programmeOf(block);
  vec4 before = programmeOf(block - 1.0);
  float into = float((bars - block * 8.0) * 4.0 + mod(uBeats, 4.0));
  float ease = 1.0 - pow(1.0 - smoothstep(0.0, 0.5, into), 3.0);
  return vec4(mix(before.xyz, now.xyz, ease), now.w);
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

// A colour picked off the cover, kept at its own lightness but lifted
// enough to glow: black stays dark, a white or a red stays itself.
vec3 coverSwatch(vec3 c) {
  float peak = peakOf3(c);
  float chroma = (peak - min(c.r, min(c.g, c.b))) / max(peak, 1e-3);
  // A drab pick (a concrete, a khaki) reads as the grey it nearly is.
  c = mix(vec3(dot(c, vec3(0.3, 0.55, 0.15))), c, smoothstep(0.25, 0.5, chroma));
  return c / max(peak, 0.3);
}

vec3 coverAverage() {
  vec3 sum = vec3(0.0);
#ifdef FILM
  for (int i = 0; i < 3; i++) {
    for (int j = 0; j < 3; j++) {
      sum += cover(vec2(0.17 + 0.33 * float(i), 0.17 + 0.33 * float(j)));
    }
  }
  return sum / 9.0;
#else
  sum = cover(vec2(0.25, 0.25)) + cover(vec2(0.75, 0.25)) + cover(vec2(0.25, 0.75)) + cover(vec2(0.75, 0.75));
  return sum / 4.0;
#endif
}

void setup() {
  vec4 prog = programme();
  float w = windUp();
  float hit = punch();
  float after = afterLanding();
  float tight = tighten();
  float last = step(uCueIn, 98.0) * smoothstep(beatSec(), 0.0, uCueIn);
  gTight = tight;
  w = max(w, tight);
  gAvg = coverAverage();
  vec3 hot = swatch(uColorHot);
  gChrome = vec3(dot(hot, vec3(0.3, 0.55, 0.15)));
  gLitOrbit = prog.w;
  gSign = hash12(vec2(uSeed * 13.1, 4.2)) < 0.5 ? 1.0 : -1.0;
  gLook = 8.0 - 4.0 * w - 1.5 * tight - 1.0 * last;
  gScale = (1.0 - 0.15 * w - 0.2 * tight - 0.2 * last) * (1.0 + 0.7 * hit + 0.15 * after) * (1.0 + 0.07 * uHit);

  // The camera: a slow sway, the block's place, and the build and landing.
  highp float sway = 0.22 * sin(uSceneTime * 0.13 + uSeed * 6.0) + 0.6 * last * sign(prog.x + 1e-3);
  highp float side = prog.x + sway;
  highp float az = NOW + side + 0.45 * w * sign(side + 1e-3);
  float el = mix(prog.y, 0.08, w) + 0.55 * hit + 0.2 * after;
  float dist = prog.z * (1.0 - 0.22 * w - 0.1 * tight - 0.12 * last) * (1.0 - 0.18 * hit) * (1.0 - 0.1 * uHit);
  gPos = vec3(cos(az) * cos(el), sin(el), sin(az) * cos(el)) * dist;
  highp vec3 fw = normalize(-gPos);
  highp vec3 rt = normalize(cross(fw, vec3(0.0, 1.0, 0.0)));
  // The sun sits a little right of the middle, the system below the eye.
  highp vec3 target = -rt * 0.3 * dist / 2.6 + vec3(0.0, -0.08, 0.0);
  gFw = normalize(target - gPos);
  gRt = normalize(cross(gFw, vec3(0.0, 1.0, 0.0)));
  gUp = cross(gRt, gFw);
  gF = 1.2 * (1.0 + 0.15 * w) * (1.0 - 0.22 * hit);

  // The orbits: tilted about the gate's line, fanned a little in a
  // groove, laid flat by a build, flung open by the landing, twisted by
  // the snare.
  float fan = (0.06 + 0.1 * fract(prog.x * 3.7 + 0.5)) * (1.0 - w);
  float open = 0.6 * hit + 0.2 * after;
  for (int i = 0; i < 5; i++) {
    float k = float(i + 1);
    float alt = (i & 1) == 0 ? 1.0 : -1.0;
    float r = i == 0 ? 0.62 : i == 1 ? 0.85 : i == 2 ? 1.08 : i == 3 ? 1.32 : 1.58;
    gRadius[i] = r * gScale;
    gTilt[i] = i == 3 ? 0.0 : alt * (fan * 0.6 * k + open * (0.35 + 0.22 * k) + uSnare * (i == 1 ? 0.3 : 0.12));
  }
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

// The seconds of future the orbits hold.
float reach() {
  return min(AHEAD, gLook * beatSec());
}

highp vec3 tilted(highp vec3 p, float t) {
  float c = cos(t);
  float s = sin(t);
  return vec3(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
}

// A point round orbit `part`, `lift` above its plane.
highp vec3 orbitPoint(int part, highp float angle, float lift) {
  float r = gRadius[part] * (1.0 + 0.12 * uSnare);
  return tilted(vec3(cos(angle) * r, lift, sin(angle) * r), gTilt[part]);
}

// The bass to come at the fence's column `ahead` seconds out.
float bassAt(highp float ahead, float column) {
  if (hasScore() > 0.5) return score(SCORE_BASS, ahead);
  return uBass * (0.45 + 0.55 * hash12(vec2(column, 3.1)));
}

#ifndef LAYER
vec3 own3(vec3 c) {
  return coverSwatch(c) * 0.8;
}

// The orbits' light along a ray, up to `tMax`; past `tNear` (the fence's
// near face) dimmed by `veil`.
vec3 orbits(highp vec3 ro, highp vec3 rd, highp float tMax, highp float tNear, float veil, bool detail) {
  vec3 sum = vec3(0.0);
  highp float pixel = 1.0 / (gF * uRes.y);
  for (int i = 0; i < 5; i++) {
    float t = gTilt[i];
    float s = sin(t);
    float c = cos(t);
    highp vec3 n = vec3(-s, c, 0.0);
    highp float den = dot(rd, n);
    if (abs(den) < 1e-4) continue;
    highp float tp = -dot(ro, n) / den;
    if (tp <= 0.0) continue;
    highp vec3 q = ro + rd * tp;
    highp float r = gRadius[i];
    highp vec3 on = q * (r / max(length(q), 1e-4));
    highp vec3 v = on - ro;
    highp float tc = dot(v, rd);
    if (tc > tMax || tc < 0.05) continue;
    highp float d = length(v - rd * tc);
    float tube = (i == 0 ? 0.017 : 0.012) * gScale;
    float px = float(tc * pixel);
    float width = max(tube, 1.3 * px);
    float across = float(d) / width;
    if (across > 8.0) continue;
    float core = clamp(1.0 - across, 0.0, 1.0);
    // The tube lit as a round thing: its middle toward the eye brightest.
    float shade = sqrt(core);
    float halo = exp(-across * 0.9) * 0.12 * min(tube / width, 1.0);

    highp float angle = atan(on.z, on.x * c + on.y * s);
    highp float ahead = aheadAt(angle);
    float inReach = step(-0.9 * beatSec(), float(ahead)) * step(float(ahead), reach());
    highp float beatsAt = uBeats + ahead / beatSec();
    float tick = smoothstep(0.07, 0.0, abs(float(fract(beatsAt + 0.5)) - 0.5));
    tick *= mix(0.5, 1.0, step(float(fract(beatsAt / 4.0 + 0.03)), 0.06));
    float gate = exp(-abs(float(ahead)) / beatSec() * 4.0);
    float level = (i == int(gLitOrbit) ? 0.75 : 0.45) + 0.5 * tick * inReach + 0.45 * gate;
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
  highp float ahead = aheadAt(atan(p.z, p.x));
  if (ahead > reach() || ahead < -0.9 * beatSec()) return vec4(0.0);
  highp float quarters = (uBeats + ahead / beatSec()) * 4.0;
  highp float column = floor(quarters);
  float within = float(quarters - column);
  float gap = smoothstep(0.06, 0.12, within) * smoothstep(0.94, 0.88, within);
  if (gap <= 0.0) return vec4(0.0);
  highp float columnAhead = ((column + 0.5) / 4.0 - uBeats) * beatSec();
  float bass = bassAt(columnAhead, float(column));
  float tall = (0.04 + 0.6 * bass * bass * (1.0 + 0.3 * uBass)) * gScale * (1.0 - 0.75 * gTight) + 0.5 * punch();
  // Rising in at the far end of the reach.
  tall *= smoothstep(reach(), reach() - beatSec(), float(ahead));
  float y = float(p.y - FLOOR_Y);
  if (y < 0.0 || y > tall) return vec4(0.0);
  float up = y / max(tall, 1e-3);
  float rim = smoothstep(0.9, 1.0, up + 0.012 / max(tall, 1e-3));
  float edge = max(1.0 - smoothstep(0.0, 0.12, within) * smoothstep(1.0, 0.88, within), rim);
  float gate = exp(-abs(float(ahead)) / beatSec() * 3.0);
  // Each column's glass takes the cover's colour beneath it.
  highp float mid = angleAt(columnAhead);
  vec3 hue = coverSwatch(cover(vec2(cos(mid), sin(mid)) * gRadius[3] / (3.4 * gScale) + 0.5));
  float level = (0.12 + 0.4 * up * up) * (0.5 + 0.8 * bass) + 0.6 * edge + 0.4 * gate + 0.9 * uHat * rim;
  if (inner) {
    // The inside faces the sun.
    level += 0.3 / max(float(dot(p, p)), 0.4);
  }
  return vec4(hue * min(level, 1.0) * gap, gap * mix(0.25, 0.9, edge));
}

void main() {
  setup();
  highp vec2 uv = centered();
  highp vec3 ro = gPos;
  highp vec3 rd = normalize(gFw * gF + uv.x * gRt + uv.y * gUp);
  float nova = supernova();
  highp float shellR = SUN_R + sinceLanding() * 3.6 * gScale;

  // The sun.
  float sunR = SUN_R * gScale / (1.0 + 0.5 * punch()) * (1.0 + 0.16 * uHit + 0.03 * uBass);
  highp float b = dot(ro, rd);
  highp float cc = dot(ro, ro) - sunR * sunR;
  highp float hs = b * b - cc;
  highp float tSun = hs > 0.0 ? -b - sqrt(hs) : 1e4;
  highp float closest = sqrt(max(dot(ro, ro) - b * b, 0.0));

  // The floor.
  highp float tFloor = rd.y < -1e-4 ? (FLOOR_Y - ro.y) / rd.y : 1e4;

  // The fence's cylinder.
  highp float rb = gRadius[3];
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
    color = cover(cuv) * (0.62 + 0.3 * face) * (1.0 + 0.12 * uHit);
    color += light * pow(1.0 - face, 3.0) * 0.8;
  } else if (tFloor < 1e3) {
    highp vec3 p = ro + rd * tFloor;
    highp vec2 fp = p.xz;
    float rad = float(length(fp));
    float d2 = float(dot(p, p));
    // The sun's light on the floor: a wide pool in the anchor's colour.
    float lit = 0.5 * (-FLOOR_Y) / (d2 * sqrt(d2)) * (1.0 + 0.4 * uBass) * gScale;
    float pool = min(lit, 0.42);
    // The cover inlaid in the polished floor under the system, mirrored
    // beyond it, lit by the sun: the floor keeps the cover's own colours
    // in the cover's own proportions.
    highp vec2 iuv = rot(0.015 * uSceneTime) * fp / (3.4 * gScale) + 0.5;
    vec3 own = coverSwatch(gAvg) * 0.6;
    vec3 inlay = cover(iuv);
#ifdef FILM
    inlay = (inlay + cover(iuv + vec2(0.012, 0.0)) + cover(iuv + vec2(-0.006, 0.01)) + cover(iuv + vec2(-0.006, -0.01))) * 0.25;
#endif
    inlay = mix(inlay, gAvg, 0.35);
    float held = min(1.0, 0.42 / max(dot(gAvg, vec3(0.3, 0.55, 0.15)), 0.1));
    color = inlay * (0.12 + 0.85 * pool) * (1.0 - 0.4 * gTight) * held + gAvg * 0.08;
    // The spectrum to come as tiles on the floor beyond the orbits, a
    // ring of rings from the low (inside) to the high, each its own
    // swatch, turning in time with the orbits.
    float r0 = gRadius[4] + 0.22 * gScale;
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
      vec3 tile = coverSwatch(cover(rot(0.015 * uSceneTime) * tileAt / (3.4 * gScale) + 0.5));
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
#ifdef FILM
    color += orbits(p, rr, 1e4, 1e4, 1.0, false) * fres * 0.7;
#endif
    highp float rb2 = dot(p, rr);
    highp float rc2 = dot(p, p) - sunR * sunR;
    if (rb2 < 0.0 && rb2 * rb2 - rc2 > 0.0) {
      color = mix(color, own * 0.7, fres * 0.4);
    } else {
      highp float rClose = sqrt(max(dot(p, p) - rb2 * rb2, 0.0));
      color += own * fres * 0.35 * exp(-max(float(rClose) - sunR, 0.0) * 9.0) * step(float(rb2), 0.0);
    }
    // Into the distance, the sun's light hangs in the air.
    float fog = 1.0 - exp(-max(float(tFloor) - 3.2, 0.0) * 0.3);
    color = mix(color, own * 0.35, fog);
  } else {
    // The sky: the horizon lit in the anchor, darkening up into the deep,
    // and far stars that glint on the hats.
    float up = max(float(rd.y), 0.0);
    color = own3(gAvg) * 0.3 * exp(-up * 5.0) + uColorDeep * 0.5;
    highp vec2 sky = vec2(atan(rd.z, rd.x) * 30.0, rd.y * 60.0);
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
    float corona = exp(-edge * 12.0 / gScale) * (0.16 + 0.14 * uBass + 0.16 * uHit);
    color += light * corona * (1.0 - near.a);
  }

  color += orbits(ro, rd, tOpaque, tNear, 1.0 - near.a, true);

  // The gate: a rod of light from the sun out through every orbit.
  {
    highp vec3 a0 = vec3(0.0, 0.0, -sunR);
    highp vec3 dir = vec3(0.0, 0.0, -1.0);
    highp float len = gRadius[4] + 0.25 * gScale;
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
    color += light * shell * nova * 0.6;
  }

  // A stop freezes the picture.
  if (uStop > 0.01 && uSceneTime > 1.0) {
    vec3 prev = texture(uPrev, vUv).rgb;
    color = mix(color, prev, 0.97 * uStop);
  }
  // A breath of dither, so the floor's long falloffs never band.
  color += (hash12(gl_FragCoord.xy + fract(uTime * 7.0) * 91.0) - 0.5) / 160.0;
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
