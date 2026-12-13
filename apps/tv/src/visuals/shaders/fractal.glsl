// FRACTAL: a flight down the nave of an endless 3D fractal cathedral.
// Two distinct architectural worlds alternate on every landing:
//   World 1 — Gothic Menger Monolith Nave (rectilinear stepped monoliths,
//             beveled stone arches, coffered side-aisle bays)
//   World 2 — Crystalline Octagonal KIFS Vault (sweeping diagonal flying
//             buttresses, faceted octagonal domes, arched spire ribs)
// Both worlds fly cleanly down a clear central 3D nave axis toward a recessed
// leaded stained-glass rose window cut directly from the album cover (`uCover`),
// whose real cover light spills onto the surrounding 3D fractal ribs.
//
// 100% cover-faithful color shading: obsidian crevices in `uColorDeep`, brushed
// metal/stone/cover panels across `uColorB..E`, glowing accent filigree in
// `uColorA` / `uColorF`, and razor-sharp specular highlights in `uColorHot`.
//
// Music mapping:
//   - `uKick` / `m.kick`: expands fold aperture, pulses structural ribs, punches
//     camera FOV wider, and floods rose-window spill onto nearby vaults.
//   - `uSnare` / `m.snareStep`: snaps internal fold twist symmetry, alternates
//     cover swatch emphasis, and sweeps crisp cross-vault rim light.
//   - `uHat`: drives metallic filigree glints along high-frequency creases.
//   - `uBass`: swells deep architectural foundations & thickens cover-lit fog.
//   - `uLead` & `uMelody`: sweeps a sculpted 3D helical energy ribbon along the
//     nave walls and gently banks camera roll.
//   - `uChordChange`: sweeps a chromatic cover-swatch wave from far to near.
//   - `uScore` (`SCORE_KICK`): projects approaching 3D kinetic arch gates down
//     the nave ahead of the camera that rush in and flash on beat.
//   - `uCueBuild` / `uCueIn`: accelerates travel, tightens nave radius, zooms
//     lens toward the luminous rose window while keeping walls brightly lit.
//   - `uDrop` / `uCueLanded`: switches world, slams FOV wide open, expands
//     vault scale, and fires a radial shockwave ring down the cathedral.
//
// Memory alpha (bottom-left pixels y=0, x=0..6): snare count/prev, chord
// count/prev, active world (1 or 2), previous landing level, eased kick.

// ---------------------------------------------------------------------------
// Memory & musical envelopes
// ---------------------------------------------------------------------------

struct FractalMemory {
  float snares;
  float chords;
  float snareStep;
  float chordStep;
  float world;     // 1.0 = Menger Monolith, 2.0 = KIFS Vault
  float lastLand;
  float kick;
};

FractalMemory fractalMemory() {
  FractalMemory m;
  float fresh = step(uSceneTime, 0.05);
  float snares = texelFetch(uPrev, ivec2(0, 0), 0).a * (1.0 - fresh);
  float lastSnare = texelFetch(uPrev, ivec2(1, 0), 0).a * (1.0 - fresh);
  float chords = texelFetch(uPrev, ivec2(2, 0), 0).a * (1.0 - fresh);
  float lastChord = texelFetch(uPrev, ivec2(3, 0), 0).a * (1.0 - fresh);
  float snareOn = step(0.55, uSnare) * step(lastSnare, 0.55);
  float chordOn = step(0.6, uChordChange) * step(lastChord, 0.6);
  m.snares = fract(floor(snares * 8.0 + 0.5) / 8.0 + snareOn / 8.0);
  m.chords = fract(floor(chords * 8.0 + 0.5) / 8.0 + chordOn / 8.0);
  m.snareStep = floor(m.snares * 8.0 + 0.5);
  m.chordStep = m.chords * 8.0;

  float stored = texelFetch(uPrev, ivec2(4, 0), 0).a;
  m.lastLand = texelFetch(uPrev, ivec2(5, 0), 0).a * (1.0 - fresh);
  float first = uBeatSeconds > 0.68 ? 2.0 : (uBeatSeconds < 0.465 || fract(uSeed * 3.7) > 0.5 ? 1.0 : 2.0);
  m.world = fresh > 0.5 || stored < 0.05 ? first : floor(stored * 4.0 + 0.01) - 1.0;

  float lastKick = texelFetch(uPrev, ivec2(6, 0), 0).a * (1.0 - fresh);
  m.kick = max(uHit * uHit, lastKick - uDt / max(0.55 * uBeatSeconds, 0.05));
  return m;
}

float fractalLanding() {
  float landed = uCueLanded * (1.0 - smoothstep(0.0, 8.0 * uBeatSeconds, uCueSince)) * step(uCueSince, 98.0);
  return max(uDrop, landed);
}

float fractalBuild() {
  return smoothstep(8.0, 0.35, uCueIn) * step(uCueIn, 98.0);
}

float fractalHold() {
  return smoothstep(uBeatSeconds * 1.05, uBeatSeconds * 0.55, uCueIn) * step(uCueIn, 98.0);
}

highp float fractalTravel() {
  highp float f = fract(uBeats);
  float lunge = 1.0 - (1.0 - f) * (1.0 - f) * (1.0 - f);
  // One of the lattice's modules a beat (0.22 * pace, about 0.57 units),
  // lunging on the beat: the room comes round again each beat instead of
  // sliding past faster than it can be read.
  return 0.22 * (floor(uBeats) + mix(f, lunge, 0.5 + 0.42 * uIntensity)) + 0.04 * uDrive;
}

float fractalRoll(FractalMemory m, float build) {
  float sway = 0.18 * sin(uDrive * 0.11 + uSeed * 20.0);
  float melRoll = clamp((uMelody - 0.5) * 0.42 * uLead, -0.32, 0.32);
  // Each snare snaps the view over, alternately left and right, and it
  // settles back as the snare decays; nothing else rolls it.
  float snareBank = (mod(m.snareStep, 2.0) - 0.5) * 0.55 * smoothstep(0.1, 0.7, uSnare);
  // Straighten cleanly into the final build iris so the rose window centers.
  return (0.05 * sway + 0.4 * melRoll + snareBank) * (1.0 - 0.8 * build);
}

float fractalChamber() {
  return hash12(vec2(floor(uBeats / 32.0) + 5.0 * uSection, uSeed * 13.0));
}

// Smooth maximum for sculpted beveled stone/crystal arch transitions.
float sMax(float a, float b, float k) {
  float h = clamp(0.5 + 0.5 * (a - b) / k, 0.0, 1.0);
  return mix(b, a, h) + k * h * (1.0 - h);
}

// Camera flight path: gentle organic nave curve, pulled straight during build.
highp vec2 fractalPath(highp float z, float straight) {
  float amp = 1.0 - 0.78 * straight;
  return vec2(
    0.34 * amp * sin(z * 0.16 + uSeed * 9.0),
    0.24 * amp * sin(z * 0.12 + uSeed * 4.0)
  );
}

// ---------------------------------------------------------------------------
// Shared Rose Window + Cover Spill + Musical Lighting Helpers
// ---------------------------------------------------------------------------

// Grades `uCover` cleanly into stained glass without inventing off-cover hues.
vec3 stainedCover(highp vec2 uv, vec3 tint, float tintMix) {
  vec3 raw = cover(uv);
  // Lift rich contrast gently while protecting bright clouds/highlights.
  vec3 graded = pow(max(raw, 0.0), vec3(1.16)) * 1.12;
  vec3 glass = mixVivid(graded, graded * (0.45 + 0.75 * tint), tintMix);
  return mix(graded, glass, uHasCover * 0.65 + 0.35);
}

// Evaluates the 3D stained-glass rose window in angular coordinates `rwUv`
// relative to the nave apse, returning RGB and coverage alpha in `.a`.
vec4 roseWindow(highp vec2 rwUv, float open, float build, float kick, float hat, float spin, float lens) {
  float r = length(rwUv);
  float angle = atan(rwUv.y, rwUv.x);
  // Radius shrinks smoothly during build, surges wide on landing/kick.
  // Sized on screen: the build's narrowing lens would otherwise grow it.
  float outerR = (0.175 * (1.0 - 0.5 * build) + 0.05 * open + 0.05 * kick) * (0.92 / lens);
  float innerR = outerR * 0.54;

  // Inner circular medallion: real album cover artwork, crisp & backlit.
  highp vec2 covUv = vec2(0.5) + rwUv / max(2.0 * innerR, 1e-3);
  vec3 heart = stainedCover(covUv, uColorHot, 0.10) * (0.95 + 0.25 * open + 0.18 * kick);

  // Outer ring: 12 leaded lancet panes sampled symmetrically from the cover.
  const float SECTORS = 12.0;
  float aTurn = angle + spin;
  float sectorStep = TAU / SECTORS;
  float sectorIdx = floor(mod(aTurn, TAU) / sectorStep);
  float aLocal = mod(aTurn, sectorStep) - 0.5 * sectorStep;
  float aFold = abs(aLocal);
  float radNorm = clamp((r - innerR) / max(outerR - innerR, 1e-3), 0.0, 1.0);
  highp vec2 lancetUv = vec2(0.5) + vec2(cos(aFold * 1.6 + sectorIdx * 0.52), sin(aFold * 1.6 + sectorIdx * 0.52)) * (0.14 + 0.32 * radNorm);
  vec3 sectorSwatch = uPalette[int(mod(sectorIdx + floor(uSection), 4.0))];
  vec3 lancetGlass = stainedCover(lancetUv, sectorSwatch, 0.28);
  // Backlight falloff from center to rim + subtle trefoil arched bevel per pane.
  float paneCup = 1.0 - 0.45 * radNorm * radNorm;
  lancetGlass *= (0.78 + 0.35 * open + 0.22 * kick) * paneCup;

  // Wrought-iron leading (spokes + concentric rings + Gothic cusps).
  float spokeDist = aFold * r;
  float spokes = 1.0 - smoothstep(0.0025, 0.006, spokeDist);
  float ringMid = 1.0 - smoothstep(0.0025, 0.006, abs(r - innerR));
  float ringSub = 1.0 - smoothstep(0.0018, 0.0045, abs(r - mix(innerR, outerR, 0.52)));
  // Pointed Gothic cusp tips inside the outer rim.
  float cuspR = outerR * (0.86 + 0.09 * cos(aLocal * SECTORS));
  float cuspLead = 1.0 - smoothstep(0.002, 0.005, abs(r - cuspR));
  float leadMask = clamp(spokes + ringMid + 0.7 * ringSub + 0.75 * cuspLead, 0.0, 1.0);
  float innerCross = 1.0 - smoothstep(0.0018, 0.0042, min(abs(rwUv.x), abs(rwUv.y)));
  leadMask = r < innerR ? clamp(ringMid + 0.35 * innerCross, 0.0, 1.0) : leadMask;

  vec3 leadCol = uColorDeep * 0.55 + uColorHot * (0.12 + 0.35 * hat) * smoothstep(0.35, 0.9, leadMask);
  vec3 glassCol = r < innerR ? heart : lancetGlass;
  vec3 winCol = mix(glassCol, leadCol, leadMask * 0.92);

  // Outer carved stone bezel & hot rim glint.
  float bezel = smoothstep(outerR + 0.012, outerR, r) * (1.0 - smoothstep(outerR - 0.004, outerR - 0.012, r));
  winCol = mix(winCol, uColorA * (0.35 + 1.2 * bezel), bezel * 0.75);
  float rimGlow = exp(-abs(r - outerR) * 140.0);
  winCol += uColorA * 2.2 * rimGlow * (0.45 + 0.45 * open + 0.25 * hat);

  float mask = smoothstep(outerR + 0.010, outerR - 0.003, r);
  return vec4(winCol, mask);
}

// 3D cover-derived surface shading: shades strictly across `uColorDeep` ->
// `uColorE`/`uColorD`/`uColorB`/`uColorC` -> `uColorA`/`uColorF` -> `uColorHot`.
// The cover's swatches, never blended into one another (a blend of orange
// and paper-white reads salmon): the plainest swatch is the stone, the most
// colored one only trims, and the rest take bands in turn.
int fBody;
int fAccent;
// How many of the swatches are real colors (not neutrals).
int fColored;

float fractalChroma(vec3 c) {
  return peakOf3(c) - min(c.r, min(c.g, c.b));
}

void fractalPickSwatches() {
  float lo = 9.0;
  float hi = -1.0;
  fBody = 0;
  fAccent = 0;
  fColored = 0;
  for (int i = 0; i < 4; i++) {
    float c = fractalChroma(uPalette[i]) / max(peakOf3(uPalette[i]), 0.05);
    // Of two plain swatches the darker is the stone (chrome, not paper).
    float cb = c + 0.03 * peakOf3(uPalette[i]);
    if (cb < lo) { lo = cb; fBody = i; }
    float raw = fractalChroma(uPalette[i]);
    if (c > 0.2) fColored++;
    if (raw > hi) { hi = raw; fAccent = i; }
  }
}

// A swatch lit `gain` times over. A colored swatch tops out near its own
// lightness (crimson pushed past it reads pink, cobalt sky-cyan, emerald
// mint); a plain one (chrome, cream, concrete) may go on toward white.
vec3 lightUp(vec3 swatch, float gain) {
  float colored = smoothstep(0.12, 0.45, fractalChroma(swatch) / max(peakOf3(swatch), 0.05));
  return swatch * min(gain, mix(1.15, 0.88, colored));
}

vec3 coverArchMaterial(vec4 trap, float zCell, float snareFlip, float chordSweep, float world) {
  // Which swatch a face takes follows its shape and the chamber only, so the
  // walls keep their colors while the camera flies and the drums play.
  float fBand = fract(1.15 * sqrt(max(trap.w, 0.0)) + 0.65 * trap.x + 0.37 * zCell);
  vec3 body = uPalette[fBody];
  // Banded faces walk through the other swatches by cell; the snare shifts them.
  int k = int(mod(zCell + world * 2.0, 3.0)) + 1;
  int other = (fBody + k) & 3;
  vec3 band = uPalette[other];
  // A paler copy of the accent's own hue (the engine adds one to sparse
  // covers) would wash the stone in it; such bands take the stone instead.
  vec3 hueBand = band - vec3((band.r + band.g + band.b) / 3.0);
  vec3 hueTrim = uPalette[fAccent] - vec3(dot(uPalette[fAccent], vec3(1.0 / 3.0)));
  float sameHue = dot(hueBand, hueTrim) / max(length(hueBand) * length(hueTrim), 1e-4);
  // Bands in the trim's own hue would spread the accent over the walls; the
  // accent stays a trim, and colored bands sit a little below the stone.
  // On a cover with colored stone (cream, steel blue) the accent may band
  // the walls too; on a plain one (chrome, concrete) it stays a trim.
  vec3 trim = uPalette[fAccent];
  if (fColored >= 3) {
    // A colorful cover (TRICERATOPS, Levels, Cobra): its strongest color
    // leads the walls as it leads the cover, and the other colors take
    // the trim in turn, one per chamber.
    band = uPalette[fAccent];
    int t2 = other == fAccent ? (other + 1) & 3 : other;
    if (t2 == fBody) t2 = (t2 + 1) & 3;
    if (t2 == fAccent) t2 = (t2 + 1) & 3;
    trim = uPalette[t2];
  } else if (other == fAccent || sameHue > 0.8) {
    // A mostly plain cover (All Caps): its one color stays a trim.
    band = body * 1.15;
  } else {
    band *= 0.8;
  }
  vec3 mat = fBand < 0.66 ? body : (fBand < 0.96 ? band : trim);
  // A chord change turns a slab of the nave's bands to the accent, outright.
  return chordSweep > 0.4 && fBand >= 0.9 ? trim : mat;
}

// ---------------------------------------------------------------------------
// 3D Fractal Distance Estimators
// ---------------------------------------------------------------------------

#ifdef FILM
const int MAX_STEPS = 42;
const float MARCH_EPS = 1.0;
const int TRAP_ITERS = 4;
const int MENGER_ITERS = 4;
const int KIFS_ITERS = 4;
const float FAR_DIST = 8.5;
#else
// A quarter of the film's steps, stopping at a looser hit: about half the work of
// the earlier live tier, the same nave and lattice.
const int MAX_STEPS = 10;
const float MARCH_EPS = 3.0;
// The material bands and seams only need the lattice's two big folds.
const int TRAP_ITERS = 2;
const int MENGER_ITERS = 3;
const int KIFS_ITERS = 3;
const float FAR_DIST = 5.5;
#endif

// Global per-pixel fold constants (uniform across the raymarch loop).
// The nave's curve inside the distance estimators, as a line through the
// camera's stretch of path (`fPathAt` + `fPathSlope` * z): the path bends
// over about 40 units and fog hides everything past 8, so a line is within a
// few hundredths of it, and the estimators need no sine at every step.
highp vec2 fPathAt;
highp vec2 fPathSlope;
// Levels of the lattice to draw here: the finest level past mid-distance
// is smaller than a pixel's footprint and only speckles.
int fIters;
float fScale;
float fNave;
float fStraight;
float fSquare;
float fButtress;
mat2 fTurn;
int fFamily;

// Gothic/Octagonal ribbed nave clearance: recessed bays & pointed arch crown
// so fractal pillars and buttresses overhang cleanly rather than flat tubes.
float fractalNave(highp vec3 p) {
  highp vec2 o = p.xy - (fPathAt + fPathSlope * p.z);
  // Periodic cathedral bay ribs along z create recessed side alcoves.
  // A triangle wave for the ribs' cosine: the same bays, no transcendental.
  float bay = 0.13 * (abs(fract(p.z * 0.6) * 4.0 - 2.0) - 1.0) * fButtress;
  // Pointed Gothic arch profile (taller crown, wide shoulders) vs octagonal vault.
  float gothic = max(abs(o.x) * 1.10, max(o.y * 0.92 + abs(o.x) * 0.36, -o.y * 1.02));
  float roundOct = mix(length(o), gothic, 0.50 + 0.50 * fSquare);
  return (fNave + bay) - roundOct;
}

// World 1: 4-iteration (3 in live) Menger Monolith Lattice.
float mengerDe(highp vec3 p, out vec4 trap) {
  trap = vec4(1e3);
  highp vec3 q = p * 1.18;
  float d = -1e3;
  float s = 1.0;
  for (int i = 0; i < TRAP_ITERS; i++) {
    highp vec3 a = mod(q * s, 2.0) - 1.0;
    if (i == 1) a.xy = fTurn * a.xy;
    s *= 3.0;
    vec3 r = abs(1.0 - 3.0 * abs(a));
    float m = min(max(r.x, r.y), min(max(r.y, r.z), max(r.z, r.x)));
    trap = min(trap, vec4(abs(r - 1.0), float(i) * 0.25 + 0.5 * m));
    d = max(d, (m - fScale) / s);
  }
  return sMax(d / 1.18, fractalNave(p), 0.055);
}

float mengerDist(highp vec3 p) {
  highp vec3 q = p * 1.18;
  float d = -1e3;
  float s = 1.0;
  for (int i = 0; i < MENGER_ITERS; i++) {
#ifdef FILM
    if (i >= fIters) break;
#endif
    highp vec3 a = mod(q * s, 2.0) - 1.0;
    if (i == 1) a.xy = fTurn * a.xy;
    s *= 3.0;
    vec3 r = abs(1.0 - 3.0 * abs(a));
    float m = min(max(r.x, r.y), min(max(r.y, r.z), max(r.z, r.x)));
    d = max(d, (m - fScale) / s);
  }
  return sMax(d / 1.18, fractalNave(p), 0.055);
}

// World 2: Crystalline Octagonal KIFS Cathedral Vault (replaces broken
// bubble sponge; clear central nave, flying diagonal buttresses, clean Lipschitz).
float kifsDe(highp vec3 p, out vec4 trap) {
  trap = vec4(1e3);
  highp vec2 o = p.xy - (fPathAt + fPathSlope * p.z);
  // Wrap periodically around the nave in C0-continuous 3.6-unit cathedral bays.
  highp vec3 q = vec3(mod(o + 1.8, 3.6) - 1.8, mod(p.z + 1.8, 3.6) - 1.8) * 0.85;
  const float kScale = 1.85;
  float scale = 1.0;
  vec3 off = vec3(1.02, 0.90, 0.86) * fScale;
  for (int i = 0; i < TRAP_ITERS; i++) {
    q = abs(q);
    if (q.x < q.y) q.xy = q.yx;
    if (q.x < q.z) q.xz = q.zx;
    if (q.y < q.z) q.yz = q.zy;
    if (i == 1) q.xy = fTurn * q.xy;
    q = q * kScale - off * (kScale - 1.0);
    if (q.z < -0.5 * off.z * (kScale - 1.0)) q.z += off.z * (kScale - 1.0);
    scale *= kScale;
    trap = min(trap, vec4(abs(q), dot(q, q)));
  }
  float d = (length(max(abs(q) - vec3(0.42, 0.24, 0.56), 0.0)) - 0.035) / (scale * 0.85);
  return sMax(d, fractalNave(p), 0.065);
}

float kifsDist(highp vec3 p) {
  highp vec2 o = p.xy - (fPathAt + fPathSlope * p.z);
  highp vec3 q = vec3(mod(o + 1.8, 3.6) - 1.8, mod(p.z + 1.8, 3.6) - 1.8) * 0.85;
  const float kScale = 1.85;
  float scale = 1.0;
  vec3 off = vec3(1.02, 0.90, 0.86) * fScale;
  for (int i = 0; i < KIFS_ITERS; i++) {
    q = abs(q);
    if (q.x < q.y) q.xy = q.yx;
    if (q.x < q.z) q.xz = q.zx;
    if (q.y < q.z) q.yz = q.zy;
    if (i == 1) q.xy = fTurn * q.xy;
    q = q * kScale - off * (kScale - 1.0);
    if (q.z < -0.5 * off.z * (kScale - 1.0)) q.z += off.z * (kScale - 1.0);
    scale *= kScale;
  }
  float d = (length(max(abs(q) - vec3(0.42, 0.24, 0.56), 0.0)) - 0.035) / (scale * 0.85);
  return sMax(d, fractalNave(p), 0.065);
}

highp vec3 fractalNormal(highp vec3 p, float e, highp vec3 screenNormal) {
#ifdef FILM
  const vec2 k = vec2(1.0, -1.0);
  if (fFamily == 1) {
    return normalize(
      k.xyy * mengerDist(p + k.xyy * e) + k.yyx * mengerDist(p + k.yyx * e) +
      k.yxy * mengerDist(p + k.yxy * e) + k.xxx * mengerDist(p + k.xxx * e));
  }
  return normalize(
    k.xyy * kifsDist(p + k.xyy * e) + k.yyx * kifsDist(p + k.yyx * e) +
    k.yxy * kifsDist(p + k.yxy * e) + k.xxx * kifsDist(p + k.xxx * e));
#else
  // Live: the facet's normal from how the hit point moves across the screen
  // (no extra estimator calls; the lattice is boxes, so facets read true).
  return screenNormal;
#endif
}

// ---------------------------------------------------------------------------
// Main Render
// ---------------------------------------------------------------------------

#ifndef LAYER

void main() {
  FractalMemory m = fractalMemory();
  fractalPickSwatches();
  float fresh = step(uSceneTime, 0.05);
  float build = fractalBuild();
  float hold = fractalHold();
  float drop = fractalLanding();
  // Only a real landing switches world (a small cue stays in the same room).
  float landOn = step(0.5, drop) * (1.0 - step(0.5, m.lastLand)) * (1.0 - fresh);
  float world = m.world < 0.5 ? 2.0 : m.world;
  if (landOn > 0.5) world = world > 1.5 ? 1.0 : 2.0;

  float kick = m.kick * m.kick * (3.0 - 2.0 * m.kick) * (1.0 - 0.85 * hold);
  float open = sqrt(drop);
  float chamber = fractalChamber();
  vec3 prevRgb = texture(uPrev, vUv).rgb;

  fFamily = int(world + 0.5);
  float breathe = uBass * 0.5 + 0.5 * uBass * sin(uBeats * PI * 0.5);
  float flip = mod(m.snareStep, 2.0);
  fStraight = build;
  fButtress = fFamily == 1 ? 1.0 : 0.85;
  // The lattice itself holds still within a chamber; the kick moves the walls.
  fSquare = step(0.45, fract(chamber * 7.3)) * 0.7;

  if (fFamily == 1) {
    fScale = 0.94 + 0.08 * chamber - 0.05 * kick - 0.04 * breathe + 0.06 * build - 0.10 * drop;
    fNave = 0.62 + 0.1 * kick - 0.30 * build + 0.52 * open;
  } else {
    fScale = 0.96 + 0.07 * chamber + 0.02 * kick + 0.04 * breathe - 0.08 * build + 0.14 * open;
    fNave = 0.68 + 0.1 * kick - 0.32 * build + 0.54 * open;
  }
  float turnBy = fFamily == 1 ? PI * 0.25 : PI * 0.18;
  fTurn = rot(0.12 * sin(uSeed * 31.0) + chamber * 0.55 + 0.0 * turnBy);

  // Camera flight along the central nave.
  float pace = fFamily == 1 ? 2.6 : 2.3;
  highp float z = fractalTravel() * pace;
  highp vec3 ro = vec3(fractalPath(z, fStraight), z);
  {
    highp vec2 farPath = fractalPath(z + FAR_DIST, fStraight);
    fPathSlope = (farPath - ro.xy) / FAR_DIST;
    fPathAt = ro.xy - fPathSlope * z;
  }
  highp vec3 ahead = vec3(fractalPath(z + 2.4, fStraight), z + 2.4);
  highp vec3 fw = normalize(ahead - ro);
  float roll = fractalRoll(m, build);
  highp vec3 up = vec3(sin(roll), cos(roll), 0.0);
  highp vec3 rt = normalize(cross(up, fw));
  up = cross(fw, rt);

  // Instantaneous flight speed for score-gate placement ahead in z.
  float speed = pace * (0.22 / max(uBeatSeconds, 0.15) + 0.04 * (0.25 + 1.1 * uIntensity + 0.4 * uEnergy + 1.4 * build * build));

  // Focus shifts smoothly right-of-cover during normal flight and locks
  // dead-center during build/hold so final.glsl's iris frames the rose window.
  highp vec2 focus = mix(vec2(0.065, 0.012), vec2(0.0, 0.0), build);
  float px = 1.0 / uRes.y;
  highp vec2 uv = centered() - focus;
#ifdef FILM
  highp vec2 jitter = (vec2(hash12(vec2(uTime * 60.0, 1.0)), hash12(vec2(uTime * 60.0, 7.0))) - 0.5) * px;
  uv += jitter;
#endif

  // Snappy FOV transitions: zooms tightly in on builds, slams wide on kicks & drops.
  float lens = 0.92 + 0.40 * build - 0.34 * open - 0.12 * kick;
  highp vec3 rd = normalize(uv.x * rt + uv.y * up + lens * fw);

  // World-space angular coordinates relative to the nave apse (for rose window
  // and cover light spill, so they naturally parallax and scale with FOV).
  highp vec2 rwUv = vec2(dot(rd, rt), dot(rd, up)) / max(dot(rd, fw), 0.20);
  float rwDist = length(rwUv);
  highp vec2 rwDir = rwUv / max(rwDist, 1e-4);
  float rwAngle = atan(rwUv.y, rwUv.x);
  // Real cover color cast in each angular direction around the rose window.
  // The cover's own light, untinted: a grey photo casts grey, not peach.
#ifdef FILM
  vec3 castColor = stainedCover(vec2(0.5) + rwDir * 0.34, uColorHot, 0.0);
#else
  vec3 castColor = cover(vec2(0.5) + rwDir * 0.34);
#endif

  // Raymarch specialized per world (no branch inside the hot loop!).
  highp float t = 0.32;
  float steps = 0.0;
  float d = 1.0;
  if (fFamily == 1) {
    for (int i = 0; i < MAX_STEPS; i++) {
#ifdef FILM
      fIters = t < 2.6 ? MENGER_ITERS : MENGER_ITERS - 1;
#endif
      d = mengerDist(ro + rd * t);
      float eps = px * t * MARCH_EPS * (1.5 - 0.4 * uIntensity);
      if (d < eps || t > FAR_DIST) break;
      t += d * 0.92;
      steps += 1.0;
    }
  } else {
    for (int i = 0; i < MAX_STEPS; i++) {
      d = kifsDist(ro + rd * t);
      float eps = px * t * MARCH_EPS * (1.6 - 0.4 * uIntensity);
      if (d < eps || t > FAR_DIST) break;
      t += d * 0.90;
      steps += 1.0;
    }
  }

  bool hit = t < FAR_DIST;
  fIters = t < 2.6 ? MENGER_ITERS : MENGER_ITERS - 1;
  highp vec3 pos = ro + rd * t;
#ifdef FILM
  highp vec3 screenNormal = vec3(0.0);
#else
  // Taken out here, where every pixel runs it (derivatives need that).
  highp vec3 screenNormal = normalize(cross(dFdx(pos), dFdy(pos)) + vec3(0.0, 0.0, 1e-7));
#endif
  float spill = exp(-rwDist * 3.4) * (0.65 + 0.35 * open + 0.25 * build);

  // Background / far apse haze strictly in cover colors.
  vec3 farHaze = mix(uColorDeep, uPalette[fBody] * 0.35, 0.2 + 0.2 * uBass + 0.25 * open);
  farHaze += castColor * (0.18 * spill + 0.08 * open);
  vec3 surf = farHaze;

  if (hit) {
    vec4 trap = vec4(1.0);
    if (fFamily == 1) mengerDe(pos, trap);
    else kifsDe(pos, trap);

    highp vec3 n = fractalNormal(pos, max(px * t, 2e-4), screenNormal);
    n = faceforward(n, rd, n);
    float ao = clamp(1.08 - steps / (1.15 * float(MAX_STEPS)), 0.16, 1.0);
    ao *= 0.62 + 0.38 * smoothstep(0.0, 0.32, trap.w);

    // Dual lighting: far rose-window key light + subtle camera fill so obsidian
    // faces show rich bevel relief without dying to flat black.
    highp vec3 keyDir = normalize(ahead + vec3(0.0, 0.55, 2.5) - pos);
    float diff = max(dot(n, keyDir), 0.0);
    float head = max(dot(n, -rd), 0.0);
    float fresnel = (1.0 - head);
    fresnel = fresnel * fresnel * fresnel;

    // Chord change wave traveling far->near along the nave.
    float waveDist = abs(t - FAR_DIST * (1.0 - uChordChange));
    float chordSweep = smoothstep(0.05, 0.35, uChordChange) * smoothstep(1.1, 0.0, waveDist);

    vec3 baseMat = coverArchMaterial(trap, floor(chamber * 8.0), flip, chordSweep, float(fFamily - 1));
    // Shade cleanly from `uColorDeep` (never brown mud!) to lit cover material.
    float keyShade = clamp(ao * (0.08 + 0.06 * uIntensity + 0.1 * build + 0.85 * diff + 0.25 * head), 0.0, 1.0);
    // Every light below multiplies the face's own swatch (the tone curve
    // scales channels together, so a bright red stays red); nothing mixes a
    // face toward white or toward another hue.
    float shade = keyShade * keyShade * (3.0 - 2.0 * keyShade);
    vec3 lit = baseMat * (0.2 + 1.25 * shade);
    // The plain stone's shadows fall to the cover's deep shade, not to a
    // darker copy of itself (cream darkened reads khaki).
    float plain = all(lessThan(abs(baseMat - uPalette[fBody]), vec3(1e-3))) ? 1.0 : 1.0 - smoothstep(0.12, 0.45, fractalChroma(baseMat) / max(peakOf3(baseMat), 0.05));
    lit = mix(lit, mix(uColorDeep * 1.4, lit, smoothstep(0.15, 0.9, shade)), plain);
    // The cover's light brightens the faces near the window, by its brightness.
    float castLum = dot(castColor, vec3(0.30, 0.55, 0.15));
    lit *= 1.0 + castLum * spill * (0.4 + 0.9 * diff + 0.8 * kick) * ao;
    // Snare: the vault's rims flare, in their own color.
    lit *= 1.0 + uSnare * fresnel * 1.6 * ao;

    vec3 halfVec = normalize(keyDir - rd);
    float specBase = max(dot(n, halfVec), 0.0);
    float spec2 = specBase * specBase;
    float spec4 = spec2 * spec2;
    float spec16 = spec4 * spec4;
    lit += baseMat * (spec16 * 2.2 * smoothstep(4.0, 1.6, t) + fresnel * 0.6) * ao;
    // A pinpoint of white at the very top of a highlight (a few pixels).
    float spec64 = spec16 * spec16 * spec16 * spec16;
    // However much light falls on it, a colored face keeps its own color.
    lit = lightUp(baseMat, peakOf3(lit) / max(peakOf3(baseMat), 0.02));
    // Fine highlights fade with distance, where they would only speckle.
    float near = smoothstep(4.0, 1.6, t);
    lit += uColorHot * spec64 * 1.5 * ao * near;

    // Crease filigree seams (`uColorA` / `uColorF` + `uColorHot`), stronger near window.
    float trapDist = fFamily == 1 ? trap.w * 15.0 : trap.w * 6.5;
    float edgeTrap = exp(-min(trap.x, trap.y) * (fFamily == 1 ? 42.0 : 28.0));
    float seam = (exp(-trapDist * (1.0 - 0.35 * drop)) + 0.55 * edgeTrap) * exp(-t * 0.28);

    // Hi-hat glints racing along high-frequency creases.
    float glintWave = 0.5 + 0.5 * cos(pos.z * 16.0 - uBeats * 12.0 + trap.y * 28.0);
    float g2 = glintWave * glintWave;
    float glint = g2 * g2 * g2 * smoothstep(0.15, 0.6, uHat) * 1.6;


    // Landing shockwave ring sweeping backward down the cathedral walls.
    float shockZ = ro.z + (1.0 - drop) * 7.5;
    float shockRing = drop * exp(-abs(pos.z - shockZ) * 7.0) * smoothstep(0.05, 0.4, drop);

    // Future score kick gates (`SCORE_KICK`) laid ahead in world z.
    float aheadS = (pos.z - ro.z) / max(speed, 0.2);
    float aheadAt = clamp(aheadS, 0.0, 5.8);
#ifdef FILM
    float kAhead = score(SCORE_KICK, aheadAt);
    float kDiff = kAhead - score(SCORE_KICK, max(aheadAt - 0.07, 0.0));
    float gate = hasScore() * step(0.0, aheadS) * step(aheadS, 5.8) * smoothstep(0.16, 0.48, kDiff) * step(0.28, kAhead);
#else
    // Live leaves the score's gates out (two texture reads a pixel).
    float gate = 0.0;
#endif

    float burn = near * clamp(seam * (0.38 + 0.48 * uSnare + 0.35 * build + 0.32 * open), 0.0, 1.0);
    vec3 trimHue = uPalette[fAccent];
    // Seams take the trim swatch in place of the face, brighter as they burn.
    surf = mix(lit, lightUp(trimHue, 0.7 + 2.2 * burn), smoothstep(0.4, 0.85, burn));
    // Hats: single star points on the lattice, a few pixels, new ones each
    // sixteenth while the hats play.
    float sparkScale = fFamily == 1 ? 4.5 : 3.0;
    highp vec3 sparkCell = floor(pos * sparkScale);
    float sparkPick = hash12(sparkCell.xy + sparkCell.z * 17.31 + floor(uBeats * 4.0) * 3.7);
    float sparkR = length(fract(pos * sparkScale) - 0.5) / max(px * t * sparkScale, 1e-4);
    float spark = step(1.0 - 0.35 * smoothstep(0.15, 0.6, uHat), sparkPick) * smoothstep(4.0, 2.0, t);
    // A white star: a hard core and a soft halo a few pixels wide.
    float star = smoothstep(2.2, 0.8, sparkR) + 0.6 * smoothstep(6.0, 2.0, sparkR);
    surf += uColorHot * 2.2 * spark * star;
    // Kick gates light only the creases they pass through, so a slab of
    // wall never turns to one flat sheet of accent.
    float gateLine = gate * smoothstep(0.55, 0.95, edgeTrap) * (0.45 + 0.55 * ao);
    surf = mix(surf, uColorHot * 1.3, clamp(gateLine, 0.0, 1.0));
    surf = mix(surf, lightUp(trimHue, 2.8), clamp(shockRing * (0.25 + 0.75 * clamp(seam * 2.0 + edgeTrap, 0.0, 1.0)), 0.0, 1.0));
  }

  // Depth fog in cover colors (lifts during drops & bass swells).
  float fogDens = (0.032 + 0.03 * uBass) * (1.0 - 0.25 * open);
  // Far lattice is finer than a pixel and would speckle: it sinks into the
  // deep shade instead.
  float fog = 1.0 - exp(-t * fogDens - max(t - 2.0, 0.0) * 0.75);
  vec3 color = mix(surf, hit ? uPalette[fBody] * (0.22 + 0.08 * uBass) : farHaze, fog);

  // Recessed 3D Stained-Glass Rose Window at the far end of the nave:
  // foreground pillars cleanly occlude it; deep open vaults reveal it!
  // Only pixels near the window pay for it (it never reaches past 0.6).
  if (rwDist < 0.6) {
    vec4 rw = roseWindow(rwUv, open, build, kick, uHat, uBeats * 0.015, lens);
    float rwVisible = hit ? smoothstep(2.4, 4.0, t) : 1.0;
    color = mix(color, rw.rgb, rw.a * rwVisible);
  }

  // The lead: two smooth strands of trim light spiralling round the nave's
  // axis at a fixed radius, drawn in front of whatever wall lies behind them.
  // A strand at radius R and distance zd ahead sits at |rwUv| = R / zd.
  {
    const float HELIX_R = 0.42;
    float r = max(rwDist, 0.03);
    highp float zd = HELIX_R / r;
    highp float zz = ro.z + zd;
    highp float hA = zz * 1.1 - uBeats * 0.55 + (uMelody - 0.5) * 3.2;
    float phi = rwAngle + roll;
    float d = abs(mod(phi - hA + PI * 0.5, PI) - PI * 0.5) * r;
    float pxUv = px / lens;
    // Thicker near, thinner far; at least three pixels.
    float w = max(3.0 * pxUv, 0.018 * r);
    float leadOn = smoothstep(0.08, 0.45, uLead) * step(zd, t + 0.05) * smoothstep(0.25, 0.6, zd) * exp(-zd * 0.22);
    float core = smoothstep(w, w * 0.45, d) * leadOn;
    float edge = clamp(smoothstep(w * 2.2, w, d) * leadOn - core, 0.0, 1.0);
    color *= 1.0 - 0.8 * edge;
    color = mix(color, lightUp(uPalette[fAccent], 2.6) * (0.75 + 0.5 * uMelody), core);
  }

  // Volumetric stained-glass god rays radiating from the rose window (~25% radius);
  // occluded partially by foreground dark arches for deep silhouette parallax!
#ifdef FILM
  float raySpokes = 0.55 + 0.45 * cos(rwAngle * 12.0 + uBeats * 0.08);
#else
  // Live: an even glow (the spokes cost a cosine a pixel).
  const float raySpokes = 0.8;
#endif
  float halo = exp(-rwDist * mix(5.8, 3.4, max(open, build))) * raySpokes;
  float shaftOcclude = hit ? mix(0.25, 0.85, smoothstep(1.2, FAR_DIST, t)) : 1.0;
  float haloGain = halo * (0.12 + 0.35 * open + 0.3 * build + 0.15 * kick) * shaftOcclude;
  color = hit ? color * (1.0 + 0.6 * haloGain) : color + castColor * haloGain;

  // The landing's flare: the window's light bursts across the walls on the
  // landing frame itself and dies over a beat.
  float flareT = uCueLanded * step(uCueSince, 98.0) * exp(-uCueSince / max(0.35 * uBeatSeconds, 0.05));
  color += uColorHot * exp(-rwDist * 2.2) * flareT * 0.9;

  // Build climax center core light right before final.glsl's iris closes.
  color += uColorHot * exp(-rwDist * mix(42.0, 11.0, max(build, open))) * (0.25 * build + 0.35 * open);

  // Keep overall luminance dynamic & rich (never dead black voids in verses/drops).
  // The engine lifts a landing's lit parts itself; lifting them here too
  // would push the swatches past their own colors.
  color *= (0.84 + 0.08 * uIntensity + 0.06 * uEnergy + 0.08 * build) * (1.0 - 0.4 * open);

  // Motion streak toward vanishing focus during fast flight & builds (suppressed on drop).
  highp vec2 vpUv = (focus * uRes.y + 0.5 * uRes) / uRes;
#ifdef FILM
  vec3 trail = texture(uPrev, vpUv + (vUv - vpUv) * 0.986).rgb;
  color = mix(color, max(color, trail * 0.88), 0.1 * min(uDt * 60.0, 1.0) * (1.0 - drop) * (1.0 - fresh));
#endif

  // A stop freezes the flight.
  color = mix(color, prevRgb, uStop * 0.95);

  // Bottom-left pixel state memory.
  float a = 1.0;
  ivec2 here = ivec2(gl_FragCoord.xy);
  if (here.y == 0 && here.x == 0) a = m.snares;
  if (here.y == 0 && here.x == 1) a = uSnare;
  if (here.y == 0 && here.x == 2) a = m.chords;
  if (here.y == 0 && here.x == 3) a = uChordChange;
  if (here.y == 0 && here.x == 4) a = (world + 1.0) / 4.0;
  if (here.y == 0 && here.x == 5) a = drop;
  if (here.y == 0 && here.x == 6) a = m.kick;

#ifdef FILM
  color += (hash12(gl_FragCoord.xy + fract(uTime) * 91.0) - 0.5) / 255.0;
#endif
  fragColor = vec4(color, a);
}

#endif
