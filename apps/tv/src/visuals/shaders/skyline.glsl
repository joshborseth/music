// SKYLINE: flying through a deep 3D architectural equalizer metropolis
// strictly painted in the album cover's own palette, under a razor-sharp
// cover moon. Each tower is a separated skyscraper or stepped setback
// driven by future spectrum rows (`uScore` / `uSpectrum`) with 3–5× height
// contrast and glowing `uColorHot` roof-cap stripes.
//
// Music mapping:
// - Kick (`uHit`/`uKick`): punches nearest towers up, lunges camera forward
//   and widens FOV, sends ripple waves down the wet avenue & up tower windows,
//   and fires cover-colored beacons on kick rows.
// - Snare (`uSnare`): swings searchlights into crossing sky fans, snaps
//   penthouse crown signs white-hot, and alternates window accent swatches.
// - Hats (`uHat`): strobes avenue streetlamps in running sequences, glints
//   corner/roof highlights, and shoots curb bars down the asphalt.
// - Bass (`uBass`): swells foreground bass foundations, dips camera suspension,
//   and pulses the moon's crisp outer halo.
// - Melody & Lead (`uMelody`/`uLead`): drives a bold, banking 3D sky-ribbon
//   floating down the center canyon at 1/3 frame height.
// - Builds (`uCueBuild`/`uCueIn`): pulls camera into the center canyon,
//   accelerates forward into a tense horizon tunnel dive while searchlights
//   converge and horizon towers rise.
// - Landings (`uDrop`/`uCueSince`/`uCueLanded`): snaps camera wide & low
//   into the canyon, erupts towers upward in 3D waves, fans searchlights
//   wide, and ignites windows & roof caps.

const highp float LOT = 0.56;
#ifdef FILM
const int ROWS = 32;
const int SIDE = 14;
const int BOXES = 6;
#else
const int ROWS = 14;
const int SIDE = 10;
const int BOXES = 1;
#endif
const int LAMPS = 2 * ROWS;
const float AVENUE = 0.72;
const float NEAR_PLANE = 0.1;
const float FAR_PLANE = 65.0;
// About 80 degrees across: wider stretched the towers at the frame's
// edges into leaning wedges.
const float FOCAL = 1.0;
const int MELODY = 48;
const highp float NOW_AHEAD = 1.5;
const highp float DIVE = 10.0;
// Salts the song's landing pose (see `camera`): 2.35 gives the four
// judging songs four different poses.
const float SONG_SALT = 2.35;
// The brightest any pixel gets: just under where `final.glsl` starts to
// burn a colour toward white, which turns crimson pink. Light here is
// only ever its own hue, brighter.
const float BURN = 1.1;

struct Cam {
  highp vec3 pos;
  highp vec3 right;
  highp vec3 up;
  highp vec3 fwd;
};

float chromaOf(vec3 c) {
  return peakOf3(c) - min(c.r, min(c.g, c.b));
}

// 1 when the cover's secondary swatches are neutral chrome/steel/paper
// (e.g. monochrome + accent covers), 0 when richly chromatic throughout.
float coverNeutrality() {
  return 1.0 - smoothstep(0.03, 0.15, chromaOf(uColorE));
}

// Light laid onto a surface: it covers the surface in proportion to its
// strength rather than adding to it, so a light of one hue over a surface
// of another never mixes into a hue the cover lacks.
vec3 lay(vec3 base, vec3 light) {
  return base * (1.0 - clamp(peakOf3(light), 0.0, 1.0)) + light;
}

// Distance haze: a dark surface takes the haze's colour, but a lit one
// only dims in its own hue, since blending a crimson light into a blue
// haze makes magenta.
vec3 hazeOver(vec3 color, vec3 fog, float f) {
  float lit = smoothstep(0.06, 0.3, peakOf3(color));
  return mix(mix(color, fog, f), color * (1.0 - 0.85 * f), lit);
}

float kickHit() {
  return max(uHit, uKick * (0.45 + 0.55 * uIntensity));
}

// How hard a landing is still hitting, 1 on its frame and falling away
// over two bars. A quiet landing counts nearly as much as a drop, so every
// landing changes the city.
float landing() {
  float bars = max(uBeatSeconds, 0.25) * 8.0;
  float size = step(0.05, uCueLanded) * mix(0.75, 1.0, uCueLanded);
  return max(uDrop, size * exp(-uCueSince / bars * 1.5));
}

// The landing's punch: 1 on its frame and gone within a beat. The lens
// snaps wide, the camera drops into the avenue looking up, and the towers
// spring up from their crouch.
float slam() {
  float beat = clamp(uBeatSeconds, 0.25, 1.2);
  float size = max(step(0.05, uCueLanded) * mix(0.8, 1.0, uCueLanded), uDrop);
  return size * exp(-uCueSince / beat * 1.8);
}

// The last stretch of a build: 0 until four seconds out, 1 at the landing.
float tipOf() {
  return uCueBuild * step(uCueIn, 60.0) * smoothstep(4.0, 0.1, uCueIn);
}

float building() {
  return uCueBuild * step(uCueIn, 60.0);
}

// The lens: widens dramatically on kicks and landings, tightens into
// tunnel-vision focus late in a build.
float focal() {
  float build = building();
  float land = landing();
  return FOCAL * (1.0 - 0.1 * kickHit() - 0.12 * land * land + 0.1 * build * build
    + 0.45 * tipOf() - 0.08 * slam());
}

highp float timeZ() {
  highp float d = landing();
  return uBeats + DIVE * (1.0 - d * d);
}

highp float cityZ() {
  return timeZ() + 0.55 * kickHit();
}

float hash11f(highp float x) {
  return hash12(vec2(x, uSeed * 13.0 + 1.7));
}

// Snappy 4-bar / section camera choreography: cycles through 4 distinct 3D
// viewpoints (low canyon look-up, banking street sweep, rooftop flyover, and
// angled side-boulevard parallax) while builds dive toward the horizon and
// landings explode low & wide into the avenue.
Cam camera() {
  highp float beats = uBeats;
  float build = building();
  float tip = tipOf();
  float punch = slam();
  float land = landing();
  float landSnap = land * land;
  float lead = smoothstep(0.1, 0.5, uLead);
  float melody = mix(0.45, uMelody, lead);

  highp float bar4 = beats / 16.0;
  float phrIdx = floor(float(bar4)) + floor(uSection + 0.5) * 1.0;
  float mode = mod(phrIdx + floor(uSeed * 4.0), 4.0);
  float nextMode = mod(phrIdx + 1.0 + floor(uSeed * 4.0), 4.0);
  float trans = smoothstep(0.86, 1.0, float(fract(bar4)));

  // Per-mode base altitude, pitch, lateral offset, yaw, roll scale.
  // Mode 0: Low canyon look-up (dramatic towering walls & moon overhead).
  // Mode 1: Mid-low banking street sweep.
  // Mode 2: Elevated rooftop flyover above the glowing roof caps.
  // Mode 3: Offset side-avenue parallax sweep.
  vec4 m0 = vec4(0.72,  0.075, 0.0,  0.0);
  vec4 m1 = vec4(1.18, -0.025, 0.0,  0.0);
  vec4 m2 = vec4(2.15, -0.15,  0.0,  0.0);
  vec4 m3 = vec4(1.02,  0.02,  0.34 * (hash11f(phrIdx) > 0.5 ? 1.0 : -1.0), -0.15 * (hash11f(phrIdx) > 0.5 ? 1.0 : -1.0));

  vec4 cur = mode < 0.5 ? m0 : (mode < 1.5 ? m1 : (mode < 2.5 ? m2 : m3));
  vec4 nxt = nextMode < 0.5 ? m0 : (nextMode < 1.5 ? m1 : (nextMode < 2.5 ? m2 : m3));
  vec4 camPose = mix(cur, nxt, trans);

  float alt = camPose.x + 0.35 * (melody - 0.45) - 0.25 * uBass * (0.3 + 0.7 * uHit)
    + 0.16 * uIntensity * kickHit();
  // A build climbs over the city, which crouches below it, and tips nose
  // down over the countdown; the landing drops the camera into the avenue
  // looking up as the towers spring.
  // Each song lands in one of four poses (see `SONG_SALT`).
  // The cover image itself picks the song's pose: it never changes within
  // a song, unlike the palette, which breathes with the harmony, so every
  // landing in a song lands the same way and songs land differently.
  vec3 luma = vec3(0.3, 0.6, 0.1);
  float songKey = hash12(floor(vec2(dot(cover(vec2(0.3, 0.4)), luma), dot(cover(vec2(0.7, 0.6)), luma)) * 5.0) + SONG_SALT);
  float pose = floor(fract(songKey) * 4.0);
  // Low looking up the avenue, turned; a plunge straight down; upright
  // and high toward the moon; low and turned hard across the avenue.
  vec4 landPose = pose < 0.5 ? vec4(0.5, 0.15, 0.22, -0.1)
    : pose < 1.5 ? vec4(3.4, -1.05, 0.0, 0.0)
    : pose < 2.5 ? vec4(1.9, 0.12, 0.0, 0.0)
    : vec4(0.6, 0.08, -0.6, 0.16);
  vec2 settle = pose > 0.5 && pose < 1.5 ? vec2(2.2, -0.5) : vec2(0.78, 0.075);

  alt = mix(alt, 2.2 + 1.6 * tip, build * build);
  alt = mix(alt, settle.x, landSnap * 0.85);
  alt = mix(alt, landPose.x, punch);
  alt = max(alt, 0.3);

  float pitch = camPose.y + 0.06 * (melody - 0.45);
  pitch = mix(pitch, -0.24 - 0.42 * tip, build * build);
  pitch = mix(pitch, settle.y, landSnap * 0.9);
  pitch = mix(pitch, landPose.y, punch);

  highp float bank = sin(PI * beats / 4.0 + uSeed * 6.0);
  float busy = uIntensity * uIntensity;
  float yaw = camPose.z * (1.0 - build)
    + (0.07 + 0.06 * busy) * bank * (1.0 - 0.7 * build)
    + build * build * 0.28 * sin(beats * TAU / 16.0 + uSeed * 9.0);
  // Each bar its own shot: a quick move on the downbeat to a new angle
  // and side of the avenue, so a groove never holds one frame for long.
  highp float barN = floor(beats / 4.0);
  float barT = float(fract(beats / 4.0));
  float shot = mix(hash11f(barN - 1.0), hash11f(barN), smoothstep(0.0, 0.12, barT)) * 2.0 - 1.0;
  float calmShot = (1.0 - build) * (1.0 - landSnap);
  yaw += 0.16 * shot * calmShot;
  yaw = mix(yaw, 0.0, landSnap * 0.5);
  yaw += landPose.z * (punch + 0.4 * landSnap);

  float ph = float(fract(beats / 2.0)) * 2.0 - 1.0;
  float roll = (0.04 + 0.11 * busy) * bank * (1.0 - 0.6 * build)
    - 0.28 * busy * ph * (1.0 - abs(ph)) * (1.0 - build)
    + landPose.w * (punch + 0.5 * landSnap)
    // The snare knocks the horizon over, the other way each bar.
    + 0.07 * uSnare * (mod(barN, 2.0) < 0.5 ? 1.0 : -1.0) * calmShot;

  Cam c;
  highp float z = beats + DIVE * (1.0 - land * land) + 0.55 * kickHit();
  float swerve = -(0.08 + 0.16 * uIntensity) * cos(PI * beats / 4.0 + uSeed * 6.0);
  float lat = mix(camPose.w + swerve + 0.2 * shot * calmShot, 0.0, build * 0.85);
  c.pos = vec3(clamp(lat, -0.44, 0.44), alt, z);

  float y2 = yaw * yaw;
  float sy = yaw * (1.0 - y2 / 6.0 * (1.0 - y2 / 20.0));
  float cy = 1.0 - y2 / 2.0 * (1.0 - y2 / 12.0 * (1.0 - y2 / 30.0));
  float cp = cos(pitch);
  c.fwd = vec3(sy * cp, sin(pitch), cy * cp);
  vec3 right = vec3(cy, 0.0, -sy);
  vec3 up = cross(c.fwd, right);
  float r2 = roll * roll;
  float cr = 1.0 - 0.5 * r2, sr = roll * (1.0 - r2 / 6.0);
  c.right = cr * right + sr * up;
  c.up = -sr * right + cr * up;
  return c;
}

// 100% cover-faithful atmospheric horizon fog: obsidian/midnight shadow
// anchored in uColorDeep + cover atmospheric tint (uColorE chrome on monochrome
// covers; uColorC deep cover tone on chromatic covers). Zero purple/off-cover hues.
// The cover's coolest swatch, and how cool it is: a cover with a real
// blue in it takes its night sky from that blue rather than its anchor.
float daySky() {
  return smoothstep(0.15, 0.35, uColorA.b - uColorA.r) * smoothstep(0.35, 0.55, peakOf3(uColorA))
    * (1.0 - coverNeutrality());
}

vec4 coolSwatch() {
  vec3 c = uColorD.b - uColorD.r > uColorE.b - uColorE.r ? uColorD : uColorE;
  return vec4(c, smoothstep(0.1, 0.35, c.b - c.r));
}

vec3 fogColor() {
  float neutral = coverNeutrality();
  vec3 chromeAtm = uColorDeep * 0.55 + uColorE * 0.16 + uColorC * 0.04;
  vec4 cool = coolSwatch();
  vec3 chromaAtm = uColorDeep * 0.42 + (cool.a > 0.5 ? cool.rgb * 0.6 : uColorC * 0.5) * 0.36;
  // A sunlit cover (its anchor a light blue) hazes into its own day blue.
  chromaAtm = mix(chromaAtm, uColorA * 0.42, daySky());
  vec3 haze = mix(chromaAtm, chromeAtm, neutral);
  float b = building();
  if (b <= 0.0) return haze;
  vec3 tense = mix(uColorDeep * 0.4, uColorC * 0.25 + uColorDeep * 0.35, 1.0 - neutral);
  return mix(haze, tense, b * 0.7);
}

float fogAt(highp float dist, highp float alt) {
  float f = smoothstep(3.5, 17.5 + alt * 0.5, float(dist));
  return f * f * (3.0 - 2.0 * f);
}

// Moon sits cleanly in the upper canyon sky, framed above the skyline.
vec3 moonDir() {
  return normalize(vec3(0.16, 0.1 + 0.03 * uIntensity, 1.0));
}

// Separated lots: generous street/alley spacing (>= 0.8x tower width across x,
// >= 0.5x across z) so towers stand as distinct 3D monoliths, never a merged wall.
highp vec2 lotX(float k) {
  highp float x0 = AVENUE + k * LOT + floor(k / 3.0) * 0.24;
  return vec2(x0, x0 + 0.29);
}

highp vec2 lotZ(highp float row) {
  highp float z0 = row * LOT;
  return mod(row, 2.0) < 0.5 ? vec2(z0 + 0.07, z0 + 0.41) : vec2(z0 + 0.05, z0 + 0.39);
}

highp float aheadOf(highp float z) {
  highp float beat = clamp(uBeatSeconds, 0.25, 1.2);
  return (z - timeZ() - NOW_AHEAD) * beat;
}

struct Reading {
  float level;
  float kick;
  float band;
  float ahead;
};

Reading readMusic(float k, highp float z, float h) {
  Reading r;
  r.band = clamp((k + 0.5) / float(SIDE) + (h - 0.5) * 0.12, 0.0, 1.0);
  highp float ahead = aheadOf(z);
  r.ahead = float(ahead);
  float far = 0.0;
  if (hasScore() > 0.5) {
    r.level = futureSpectrum(r.band, clamp(ahead, -0.4, 5.9));
    far = smoothstep(5.0, 6.0, float(ahead));
    r.kick = 0.0;
  } else {
    r.level = history(r.band, clamp(float(z - cityZ()) / (float(ROWS) * float(LOT)), 0.0, 1.0));
    r.kick = 0.0;
  }
  r.level = mix(r.level, 0.12, far);
  return r;
}

struct Tower {
  highp vec3 lo;
  highp vec3 hi;
  float hash;
  float hash2;
  float built;
  Reading music;
};

Tower lotAt(highp float row, float k, float side, int sub, int subs) {
  Tower t;
  highp vec2 xr = lotX(k);
  if (side < 0.0) xr = vec2(-xr.y, -xr.x);
  highp vec2 zr = lotZ(row);
  if (subs > 1) {
    // Two separated towers per lot in FILM with an unmistakable 0.10 alley gap.
    highp float zLen = zr.y - zr.x;
    zr = sub == 0 ? vec2(zr.x, zr.x + zLen * 0.38) : vec2(zr.y - zLen * 0.38, zr.y);
  }
  t.hash = hash12(vec2(row * 2.0 + float(sub), k * side - 17.0));
  // Subtle varied lot widths on outer towers while keeping avenue edge aligned.
  if (k > 0.5) {
    highp float inset = (xr.y - xr.x) * 0.16 * fract(t.hash * 7.13);
    xr.x += inset;
    xr.y -= inset;
  }
#ifdef FILM
  float density = 0.48 + 0.36 * uEnergy + 0.16 * landing() + (k < 2.5 ? 1.0 : 0.0);
  density = min(density, 0.86 + (k < 1.5 ? 0.14 : 0.0));
#else
  float density = k < 1.5 ? 1.0 : 0.85;
#endif
  t.built = step(hash12(vec2(row + 0.5, k * side + 90.0)), density);
  t.lo = vec3(xr.x, 0.0, zr.x);
  t.hi = vec3(xr.y, 0.0, zr.y);
  return t;
}

const float CHART = 4.5;
float avenueBand(highp float row) {
  return float(row * LOT - cityZ() - 0.55) / CHART;
}

highp float phrase() {
  return floor(uBeats / 16.0);
}

float kickAt(highp float row) {
  highp float rowAhead = aheadOf(row * LOT);
  return hasScore() * max(score(SCORE_KICK, rowAhead), score(SCORE_KICK, rowAhead + 0.06))
    * (1.0 - smoothstep(5.0, 6.0, float(rowAhead)));
}

void raise(inout Tower t, highp float row, float k, float side, int sub) {
  float lotHash = hash12(vec2(row, k * side + 31.0));
  t.hash2 = hash12(vec2(row * 3.1 + float(sub), k * side + 5.0));
  t.music = readMusic(k, 0.5 * (t.lo.z + t.hi.z), lotHash);
  highp float rowAhead = aheadOf(row * LOT);
  t.music.ahead = float(rowAhead);
  float level = t.music.level;
  float land = landing();
  float landSurge = land * land;
  float kh = kickHit();
  float far = float(row * LOT - cityZ());
  float near = 1.0 - smoothstep(1.2, 4.8, far);

  if (k < 0.5) {
    // Avenue front row: high-contrast 3D equalizer chart of the live + near-future
    // spectrum. Neighboring bars jump 3–5× in height, capped near the camera so
    // rooftops and glowing roof-cap stripes always read cleanly against the sky.
    float band = avenueBand(row) + float(sub) * 0.45 * LOT / CHART;
    float b01 = clamp(band, 0.0, 1.0);
    float now = hasScore() > 0.5
      ? mix(futureSpectrum(b01, 0.04), spectrum(b01), 0.55)
      : spectrum(b01);
    now = pow(smoothstep(0.14, 0.84, now), 1.85);
    float inChart = step(0.0, band) * step(band, 1.0);
    level = mix(pow(smoothstep(0.14, 0.85, level), 1.8), now, inChart);
    t.music.band = b01;
    t.music.level = level;
    float h = (0.14 + 1.85 * level) * (0.72 + 0.06 * max(far, 0.0));
    h *= 0.72 + 0.6 * uBass;
    h += near * kh * 0.55;
    h += landSurge * (0.35 + 0.85 * level + 0.35 * t.hash);
    h *= 1.0 - 0.7 * tipOf();
    h *= 1.0 + 0.8 * slam();
    // Cap nearest avenue towers so 3D rooftops & moon remain unobstructed.
    float nearCap = mix(1.05, 3.2, smoothstep(0.4, 4.2, far)) * (1.0 + slam());
    // The bass after the cap, so even the nearest bars breathe with it.
    t.hi.y = min(inChart > 0.5 ? h : h * 0.72, nearCap) * (0.78 + 0.45 * uBass);
    return;
  }

  // City blocks beyond the avenue: deep 3D skyline ridges rolling forward from
  // future spectrum bands, with 3–5× height variance between active & quiet bands.
  float spec = pow(smoothstep(0.12, 0.86, level), 1.85);
  float slope = mix(0.88, 0.42, (k + 0.5) / float(SIDE));
  float h = (0.10 + 0.08 * t.hash + spec * 2.15 * (0.75 + 0.5 * t.hash)) * slope
    + 1.35 * spec * spec * step(0.90, t.hash) * step(2.5, k);
  // Low right beside the avenue, so the chart's outline stands clear.
  h *= mix(0.4, 1.0, smoothstep(1.2, 4.5, k));
  h *= 0.85 + 0.32 * uBass;
  h = h * mix(1.0, 0.68, near) + near * kh * (0.45 + 0.55 * t.hash);
  // Build coiling tension & landing tower eruption wave.
  // The city crouches flat over a build's countdown and springs up past
  // its height on the landing, nearest rows first.
  h *= 1.0 - 0.75 * tipOf();
  h += landSurge * (0.4 + 1.45 * spec + 0.85 * t.hash * t.hash);
  h *= 1.0 + 1.1 * slam() * smoothstep(9.0, 1.0, far);
  // Keep very close towers from colliding with the lens.
  float lensClear = mix(0.62, 4.5, smoothstep(0.0, 3.2, far)) * (1.0 + 0.6 * slam());
  t.hi.y = min(h, lensClear);
}

Tower towerAt(highp float row, float k, float side, int sub, int subs) {
  Tower t = lotAt(row, k, side, sub, subs);
  raise(t, row, k, side, sub);
  return t;
}

highp vec4 project(Cam c, highp vec3 w) {
  highp vec3 r = w - c.pos;
  highp float z = dot(r, c.fwd);
  highp float aspect = uRes.x / uRes.y;
  return vec4(
    dot(r, c.right) * focal() * 2.0 / aspect,
    dot(r, c.up) * focal() * 2.0,
    (z * (FAR_PLANE + NEAR_PLANE) - 2.0 * FAR_PLANE * NEAR_PLANE) / (FAR_PLANE - NEAR_PLANE),
    z);
}

// 100% cover-faithful roof/district accent color: strictly sampled from
// `uPalette` / `pal()` and `uColorA..F`. Zero hue shifting.
vec3 districtHue(highp float row, float k, float side) {
  float neutral = coverNeutrality();
  highp float dz = row * LOT - cityZ();
  float sweepFront = (1.0 - uChordChange) * 22.0;
  float sweep = step(0.03, uChordChange) * smoothstep(1.8, 0.0, abs(float(dz) - sweepFront));
  if (k < 0.5) {
    // The chart's bars step through the cover's swatches, bass to
    // treble: the anchor, then the three apart from its family.
    float step4 = floor(clamp(avenueBand(row), 0.0, 0.99) * 4.0);
    vec3 bar = step4 < 0.5 ? uColorA : step4 < 1.5 ? uColorF : step4 < 2.5 ? uColorE : uColorD;
    // A monochrome cover's chart is chrome; its accent comes with the kick.
    bar = mix(bar, mod(step4, 2.0) < 0.5 ? uColorD : uColorE, coverNeutrality());
    return bar * (1.0 + 0.8 * sweep);
  }
  float h = sqrt((k + 0.5) / float(SIDE)) * 0.75
    + 0.18 * hash12(vec2(floor(row / 4.0), floor(k / 2.0) + side * 7.0));
  // Each district one of the cover's own swatches (the anchor and the
  // three apart from its family), so a cover with several colours shows
  // them all side by side.
  float pick = floor(hash12(vec2(floor(row / 3.0) + 3.0, k + side * 11.0)) * 4.0);
  vec3 base = pick < 0.5 ? uColorA : pick < 1.5 ? uColorD : pick < 2.5 ? uColorE : uColorF;
  // Under a day sky the city's lights stay pale (no deep teal).
  base = mix(base, uColorD, daySky() * step(1.5, pick) * step(pick, 2.5));
  // And a sunlit cover's anchor districts burn its own near-white, so a
  // city of one blue has a second light in it.
  base = mix(base, uColorHot, daySky() * step(pick, 0.5));
  if (neutral > 0.5) {
    // On monochrome+accent covers (e.g. Madvillainy), keep most districts
    // crisp silver/chrome (`uColorD`/`uColorE`) and ignite focal ridges in
    // the cover's signature accent (`uColorA`).
    float isAccent = step(0.82, hash12(vec2(floor(row / 3.0), floor(k) + side * 5.0)));
    base = mix(base, isAccent > 0.5 ? uColorA : (fract(h * 3.0) < 0.5 ? uColorE : uColorD), neutral);
  }
  return base * (1.0 + 0.9 * sweep);
}

float lampLight(highp float i) {
  highp float runner = floor(uBeats * 4.0);
  float seq = step(mod(i - runner * 2.0, 8.0), 1.5);
  return 0.28 + uHat * (1.1 + 2.0 * seq) + 0.22 * uHit;
}

#ifndef LAYER

vec3 sky(highp vec3 d, vec3 fog) {
  float up = float(d.y);
  highp float az = atan(d.x, d.z);
  float neutral = coverNeutrality();

  // Zenith & atmospheric sky strictly from cover swatches:
  // obsidian/midnight (`uColorDeep`) + atmospheric cover glow (`uColorC` / `uColorE`).
  vec4 cool = coolSwatch();
  // One hue for the sky: the cover's blue when it has one, else a dark
  // shade of its deep tone (an amber cover's sky goes obsidian, not khaki).
  vec3 skyTone = cool.a > 0.5 ? cool.rgb * 0.55 : uColorC * 0.3;
  float day = daySky();
  vec3 zenith = mix(uColorDeep * 0.34 + skyTone * 0.08, uColorDeep * 0.36 + uColorE * 0.05, neutral);
  vec3 midSky = mix(uColorDeep * 0.30 + skyTone * 0.32, uColorDeep * 0.44 + uColorE * 0.14, neutral);
  // A sunlit cover's sky is its own day blue, light at the horizon and
  // deeper overhead.
  zenith = mix(zenith, uColorB * 0.7, day);
  midSky = mix(midSky, uColorA * 0.95, day);
  vec3 col = mix(fog, midSky, smoothstep(0.0, 0.14, up));
  col = mix(col, zenith, smoothstep(0.10, 0.38, up));

  // Crisp horizon atmospheric band in cover tone.
  vec3 horizonGlow = mix(cool.a > 0.5 ? cool.rgb : uColorA, uColorE, neutral);
  horizonGlow = mix(horizonGlow, uColorA * 1.4, day);
  col += horizonGlow * 0.28 * exp(-up * 16.0);

#ifdef FILM
  // Crisp cover-hot starfield in upper sky.
  {
    highp vec2 sp = vec2(az, up) * 260.0;
    highp vec2 cell = floor(sp);
    float star = hash12(cell + 17.0);
    vec2 off = fract(sp) - 0.5 - (vec2(hash12(cell + 3.1), hash12(cell + 9.7)) - 0.5) * 0.6;
    float twinkle = 0.65 + 0.35 * sin(float(uTime) * 3.0 + star * 50.0);
    col += uColorHot * step(0.984, star) * exp(-dot(off, off) * 42.0) * twinkle
      * smoothstep(0.05, 0.28, up) * 0.72;
  }
#endif

  // Clouds: subtle atmospheric streaks drifting high, masked away from the moon
  // so cover art inside the moon stays razor-sharp.
  highp vec2 cuv = vec2(az * 2.2 + uTime * 0.012, up * 15.0 + uSeed * 5.0);
  float cloud = smoothstep(0.54, 0.82, fbm(cuv)) * smoothstep(0.03, 0.12, up) * (1.0 - smoothstep(0.28, 0.48, up));

  vec3 md = moonDir();
  highp vec3 mr = normalize(vec3(md.z, 0.0, -md.x));
  highp vec3 mu = cross(md, mr);
  highp vec2 mp = vec2(dot(d, mr), dot(d, mu));
  float facing = step(0.0, dot(d, md));
  float radius = 0.21;
  float ang = length(mp);
  float disc = smoothstep(radius, radius - 0.004, ang) * facing;

  // Clouds pass behind/around the moon, never washing out the cover disc.
  vec3 cloudTone = mix(fog * 1.35, uColorD * 0.45, 0.35);
  col = mix(col, cloudTone, cloud * 0.38 * (1.0 - disc));

  // How bright the cover is: a sunlit cover's moon burns white and lights
  // the sky around it.
  float coverLum = 0.0;
  if (ang < radius * 3.0) {
    coverLum = dot(cover(vec2(0.3, 0.3)) + cover(vec2(0.7, 0.3)) + cover(vec2(0.3, 0.7))
      + cover(vec2(0.7, 0.7)) + cover(vec2(0.5, 0.5)), vec3(0.07));
  }
  float sunny = smoothstep(0.35, 0.65, coverLum);
  // The key light's glow, wide and low, so the skyline stands against it
  // in silhouette; laid over the sky, not added, so a crimson moon in a
  // blue sky glows crimson, not pink.
  float keyGlow = sunny * 0.5 * exp(-max(ang - radius, 0.0) * 7.0)
    + 0.35 * exp(-max(ang - radius, 0.0) * 4.0) * (0.8 + 0.4 * uBass);
  col = lay(col, uColorA * keyGlow * facing);
  // Crisp outer rim & bass halo (kept outside the disc so interior art never blooms!).
  vec3 rimHue = uColorA * 1.4;
  float halo = exp(-max(ang - radius, 0.0) * (18.0 - 6.0 * uBass)) * facing * (1.0 - disc);
  col = lay(col, glowIn(0.55, rimHue) * halo * (0.20 + 0.34 * uBass));

  // Razor-sharp cover moon: gentle contrast grade, faithful cover colors, and
  // brightness capped below the bloom knee (~0.56) so `bright.glsl` NEVER smears it!
  if (disc > 0.0) {
    vec3 art = cover(mp / (2.0 * radius) + 0.5);
    vec3 crisp = mix(art, smoothstep(vec3(0.04), vec3(0.96), art), 0.32);
    // Keep true deep blacks and crisp cover highlights without blowing out white flares.
    vec3 moon = max(crisp, uColorDeep * 0.22) * (0.64 + 0.2 * sunny + 0.06 * uBass);
    // Subtle dark inner limb vignette for 3D spherical moon presence.
    float limb = smoothstep(radius, radius * 0.72, ang);
    moon *= mix(0.84, 1.0, limb);
    col = mix(col, moon, disc);
  }
  float edgeD = (ang - radius) * 180.0;
  col += rimHue * 1.3 * exp(-edgeD * edgeD) * facing * (0.72 + 0.38 * uBass);

  // Far horizon silhouette behind the 3D skyline.
  highp float sx = az * 90.0;
  float tower = hash12(vec2(floor(sx), 4.0));
  float sil = (0.005 + 0.026 * tower * tower + 0.016 * step(0.92, tower)) * (1.0 + 0.55 * uEnergy + 0.65 * landing());
  if (up < sil + 0.004) {
    vec3 farCity = fog * 0.72;
#ifdef FILM
    highp vec2 wg = vec2(sx * 6.0, up * 900.0);
    float win = step(0.74, hash12(floor(wg) + floor(sx) * 3.0)) * step(0.32, fract(wg.x)) * step(0.35, fract(wg.y));
    farCity += uColorA * 1.3 * win * 0.30 * (0.6 + 0.5 * uEnergy);
    col += uColorA * 1.3 * 0.42 * smoothstep(0.0035, 0.0, abs(up - sil));
#endif
    col = up < sil ? farCity : col;
  }
  return col;
}

vec3 streets(Cam c, highp vec3 d, vec3 fog) {
  highp float t = c.pos.y / max(-d.y, 1e-4);
  highp float gx = c.pos.x + d.x * t;
  highp float gz = c.pos.z + d.z * t;
  float fogF = fogAt(t, c.pos.y);
  if (fogF > 0.995) return fog;

  float neutral = coverNeutrality();
  vec3 ground = uColorDeep * 0.24 + fog * 0.14;
  float ax = float(abs(gx));

  highp float k = max(floor((abs(gx) - AVENUE) / LOT), 0.0);
  highp vec2 lx = lotX(k);
  highp float row = floor(gz / LOT);
  highp vec2 lz = lotZ(row);
  float inLot = min(
    min(float(abs(gx) - lx.x), float(lx.y - abs(gx))),
    min(float(gz - lz.x), float(lz.y - gz)));
  float avenue = step(AVENUE, ax);
  float lot = step(0.0, inLot) * avenue;
  float edge = exp(max(-inLot, 0.0) * -120.0) * avenue * (1.0 - lot);

#ifdef FILM
  vec3 district = districtHue(row, float(k), gx < 0.0 ? -1.0 : 1.0);
#else
  vec3 district = mod(float(k), 2.0) < 0.5 ? uColorD : uColorA;
#endif
  ground = mix(ground, uColorDeep * 0.45 + district * 0.03, lot);
  ground += district * edge * 0.22;

  // Wet asphalt planar reflection from previous frame (`uPrev`).
  vec3 moonPath = vec3(0.0);
  highp vec3 m = vec3(d.x, -d.y, d.z);
  highp float mz = dot(m, c.fwd);
  if (mz > 0.05) {
    highp float aspect = uRes.x / uRes.y;
    highp vec2 mp2 = vec2(dot(m, c.right), dot(m, c.up)) * focal() / mz;
    highp vec2 ruv = vec2(mp2.x / aspect, mp2.y) + 0.5;
    float kh = kickHit();
    float ring = float(gz - c.pos.z) - 1.0 - 6.0 * (1.0 - kh);
    ruv.x += sin(ring * 9.0) * exp(-ring * ring * 2.0) * 0.01 * kh;
    vec3 refl = vec3(0.0);
#ifdef FILM
    float ripple = noise(vec2(gx * 14.0, gz * 0.8)) - 0.5;
    ruv.x += ripple * 0.004;
    // Spread across as well as down, so the mirrored window grids blur
    // into wet light instead of beating against the road's own pattern.
    for (int i = 0; i < 4; i++) {
      highp float o = float(i) * 0.025;
      refl += texture(uPrev, ruv + vec2(-0.006, o)).rgb + texture(uPrev, ruv + vec2(0.006, o + 0.012)).rgb;
    }
    refl *= 0.125;
#else
    refl = texture(uPrev, ruv + vec2(0.0, 0.02)).rgb;
#endif
    // The moon is the scene's one key light: its path lies down the wet
    // road toward the camera, broken by the ripples.
    {
      vec3 md = moonDir();
      highp float dx = m.x / max(m.z, 0.05) - md.x / md.z;
      highp float dy = m.y / max(m.z, 0.05) - md.y / md.z;
      float path = exp(-dx * dx * 260.0 - dy * dy * 3.0);
#ifdef FILM
      path *= 0.6 + 0.8 * noise(vec2(gx * 30.0, gz * 2.0 - uTime));
#endif
      moonPath = uColorA * path * (0.6 + 0.4 * uBass) * (1.0 - 0.6 * lot);
    }
    float graze = 1.0 - min(float(-d.y) * 2.0, 1.0);
    float fresnel = 0.35 + 0.55 * graze * graze;
    ground = lay(ground, refl * fresnel * mix(0.78, 0.22, lot) * (1.0 - 0.85 * landing()));
    ground = lay(ground, moonPath);
  }

  if (ax < AVENUE + 0.12) {
    // Center dashed lane markings & cover-colored traffic streaks.
    float dash = step(0.5, fract(float(gz) * 2.0));
    vec3 laneHue = uColorA;
    ground += laneHue * 0.28 * dash * exp(-ax * ax * 9000.0);
    float laneX = float(gx) / 0.21 + 2.0;
    float lane = clamp(floor(laneX), 0.0, 3.0);
    float across = (laneX - lane - 0.5) * 0.21;
    float toward = lane < 1.5 ? 1.0 : -1.0;
    highp float flow = gz * 0.85 + lane * 0.37 + toward * uTime * (1.4 + 1.2 * uEnergy);
    float car = smoothstep(0.45, 0.97, float(fract(flow)));
    car *= car;
    vec3 lamp = toward > 0.0 ? mix(uColorA, uColorHot, coverNeutrality()) : uColorA;
    ground += lamp * car * exp(-across * across * 2800.0) * (0.65 + 0.55 * uEnergy + 1.3 * uHat) * step(ax, AVENUE);

    // Kerb mirror reflections of avenue equalizer towers.
    {
      float sgn = gx < 0.0 ? -1.0 : 1.0;
      float out_ = AVENUE - ax;
      highp vec3 up = vec3(sgn * (AVENUE + 0.16), 0.05 + out_ * 1.4, gz + 0.1 * sin(float(gz) * 7.0 + float(uTime) * 3.0) * kickHit());
      highp vec4 pc = project(c, up);
      if (pc.w > NEAR_PLANE && out_ > 0.0) {
        highp vec2 tuv = pc.xy / pc.w * 0.5 + 0.5;
        vec3 mirror = texture(uPrev, tuv).rgb;
#ifdef FILM
        mirror = 0.5 * mirror + 0.5 * texture(uPrev, tuv + vec2(0.0, 0.02)).rgb;
#endif
        ground += mirror * exp(-out_ * 1.8) * 0.55 * (1.0 - 0.65 * landing());
      }
    }

    // The landing's ring of light racing out along the road.
    {
      float beat = clamp(uBeatSeconds, 0.25, 1.2);
      float landed = step(0.05, max(uCueLanded, uDrop)) * step(uCueSince, 3.0 * beat);
      // A sharp band on dark asphalt, never a fill, on the same front as
      // the wall sweeping the towers.
      float ringD = float(length(vec2(gx - c.pos.x, gz - c.pos.z))) - 2.5 - uCueSince / beat * 10.0;
      float fresh = exp(-0.7 * uCueSince / beat);
      ground = lay(ground, uColorHot * landed * (1.0 - smoothstep(0.25, 0.35, abs(ringD))) * 1.1 * fresh * step(ax, AVENUE + 0.02));
    }
    // The kick's band runs down the road with the wave of lit floors.
    {
      float kick = kickHit();
      float waveD = (float(gz - c.pos.z) - (0.8 + (1.0 - kick) * 9.0)) * 1.5;
      ground = lay(ground, uColorA * exp(-waveD * waveD) * smoothstep(0.05, 0.3, kick) * 1.4 * step(ax, AVENUE + 0.02));
    }

    // Glowing kerb edge & hi-hat asphalt pulse bar.
    float kerb = ax - (AVENUE - 0.018);
    ground += district * exp(-kerb * kerb * 32000.0) * 0.85;
    float pulse = fract(float(gz - c.pos.z) * 0.5 - float(fract(uBeats * 2.0)));
    ground += uColorD * smoothstep(0.86, 0.95, pulse) * smoothstep(0.15, 0.5, uHat) * 0.6
      * (1.0 - 0.7 * landing()) * step(ax, AVENUE + 0.02);

    // Streetlight pools along both kerbs.
    highp float li = floor(gz / LOT + 0.5);
    vec2 lampD = vec2(ax - (AVENUE - 0.05), float(gz - li * LOT)) * vec2(1.0, 0.35);
    ground = lay(ground, uColorA * exp(-dot(lampD, lampD) * 140.0) * lampLight(li));
  }

  // Beyond drawn lots: distant lit city grid fading cleanly into horizon fog.
  float beyond = max(
    smoothstep(float(lotX(float(SIDE)).x), float(lotX(float(SIDE)).x) + 0.6, ax),
    smoothstep(float(ROWS) * float(LOT) - 3.5, float(ROWS) * float(LOT) - 2.0, float(gz - c.pos.z)));
  highp vec2 cell = floor(vec2(gx, gz) * 4.5);
  float roofHash = hash12(cell);
  highp vec2 inCell = fract(vec2(gx, gz) * 4.5);
  float roofLit = step(0.82, roofHash) * step(0.28, float(min(inCell.x, inCell.y)));
  vec3 roof = uColorDeep * 0.35 + district * 0.04;
  ground += beyond * (roof + uColorA * roofLit * 0.4);

  return hazeOver(ground, fog, fogF);
}

void main() {
  highp vec2 p = centered();
  Cam c = camera();
  highp vec3 d = normalize(c.fwd * focal() + c.right * p.x + c.up * p.y);
  vec3 fog = fogColor();
  vec3 col = d.y >= 0.0 ? sky(d, fog) : streets(c, d, fog);
  col *= 1.0 - 0.6 * uStop;
  col *= min(1.0, BURN / max(peakOf3(col), 1e-4));
  // Dithered by a step of the 8-bit target, so the wide glow of a bright
  // sun shades smoothly instead of in rings.
  col += (hash12(gl_FragCoord.xy + float(fract(uTime)) * 61.0) - 0.5) * (1.5 / 255.0);
  fragColor = vec4(col, 1.0);
}

#endif
