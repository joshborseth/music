// NAVE: flying head-on down a 3D Gothic-modern cathedral hall of light
// whose architecture is the music about to play. You pass through one
// sculpted 3D gate on every beat; what stands ahead is the next six
// seconds of the song's score: approaching kicks ignite thick extruded
// 3D portals rushing toward the camera; snares snap the hall's
// cross-section and deploy 3D clerestory fins; hi-hats sparkle as diamond
// sconces along the ribs; bass swells the structural ribs; and the lead
// melody flies down the center nave as a 3D perspective beam (`nave.vert`).
//
// Strict album-cover color fidelity: zero off-cover hues, zero purple
// stone, zero hueTurn complements. Every material comes strictly from
// `uColorA..F`, `uColorHot`, `uColorDeep`, `uPalette`, and `uCover`.
//
// Builds tighten beat-by-beat in perspective and aperture toward the
// landing, merging far rings cleanly into a luminous volumetric core.
// Landing blasts the tunnel panes outward (`nave_panes.vert`) into a vast
// backlit 3D Gothic cathedral with pointed lancets, engaged stone piers,
// a polished reflective floor, and a monumental rose window radiating
// volumetric light shafts on every beat through the two-bar hold.

const highp vec2 NAVE_VP = vec2(0.13, 0.02);
const float NAVE_FOCAL = 0.62;
// World units a beat, along the hall.
const float NAVE_SPACING = 1.15;
// Gothic cathedral proportions (used when open > 0).
const float NAVE_CATH_W = 12.6;
const float NAVE_CATH_FLOOR = 7.2;
const float NAVE_CATH_VAULT = 13.5;
const float NAVE_ROSE_Z = 22.0;

float naveHash(highp float x) {
  return fract(sin(float(mod(x, 1024.0)) * 78.233 + 1.7) * 43758.5453);
}

float naveSat(vec3 c) {
  float hi = peakOf3(c);
  float lo = min(c.r, min(c.g, c.b));
  return (hi - lo) / max(hi, 1e-3);
}

// A highlight on a cover colour: brightened toward that same hue at full
// strength, and only at the very top toward white, so orange flares to a
// hotter orange instead of salmon (mixing a hue with a tinted white is
// what made pastels the cover never had).
vec3 naveFlare(vec3 c, float k) {
  vec3 full = c / max(peakOf3(c), 0.04);
  vec3 lit = mix(c, full, clamp(k * 1.5, 0.0, 1.0));
  return mix(lit, vec3(1.0), smoothstep(0.7, 1.0, k) * 0.6);
}

// 1 for a sky cover (blue the most of its hues): its cathedral ends on a
// white sun instead of a rose, and its tunnel flies at one.
float naveSky() {
  vec3 avg = 0.25 * (uPalette[0] + uPalette[1] + uPalette[2] + uPalette[3]);
  return smoothstep(0.03, 0.14, avg.b - max(avg.r, avg.g * 0.9));
}

// Which building the cover gets, by what the cover is: 0 a steep Gothic
// nave (a sky cover, ending on its sun), 1 a round-arched Romanesque hall
// (a cover of many hues), 2 a flat-roofed concrete hall with slot windows
// and a square screen (a gold cover: Levels' concrete lobby), 3 a faceted
// hall of diamond windows and a diamond rose (the rest: chrome).
float naveStyle() {
  if (naveSky() > 0.5) return 0.0;
  vec3 a = uColorA;
  if (a.g > 0.7 * a.r && a.r > a.b + 0.2) return 2.0;
  float hues = 0.0;
  for (int i = 0; i < 4; i++) {
    vec3 sw = uPalette[i];
    float lo = min(sw.r, min(sw.g, sw.b));
    hues += step(0.35, (peakOf3(sw) - lo) / max(peakOf3(sw), 1e-3));
  }
  return hues > 2.5 ? 1.0 : 3.0;
}

// A swatch of the anchor's own hue but darker is the anchor: on All Caps
// the cover's orange square and a darker red-orange beside it read as
// coral-red arches, not as the orange accent the cover has.
vec3 naveSwatch(int i) {
  vec3 sw = uPalette[i];
  const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);
  vec3 a = uPalette[0];
  float ya = dot(a, LUMA);
  float ys = dot(sw, LUMA);
  vec3 va = a - ya;
  vec3 vs = sw - ys;
  float same = dot(va, vs) / max(length(va) * length(vs), 1e-5);
  // A lighter, paler one of the same hue is the cover's concrete or
  // paper: a neutral (Levels' cream panes were butter, not concrete).
  if (same > 0.95 && ys > 1.15 * ya) return vec3(ys);
  return same > 0.95 && ys < 0.85 * ya ? a : sw;
}

// One pane's glass: selected cleanly from the cover's real swatches
// (`uPalette` + `uColorB`), shifting every four bars and anchored by
// each section's lead swatch. Zero off-cover hueTurn, zero forced
// saturation amplification (so silver/chrome/concrete stays crisp!).
vec3 navePaneHue(highp float idx) {
  float phrase = float(floor(mod(uBeats / 16.0, 64.0)));
  float i = float(mod(floor(idx) + phrase * 5.0, 12.0));
  int k = int(mod(i, 4.0));
  int lead = int(floor(naveHash(uSection * 1.37 + 0.5) * 4.0));
  int pick = naveHash(idx * 0.618 + 0.2) < 0.22 ? lead : k;
  vec3 c = naveSwatch(pick);
  // Occasionally step into the cover's deeper anchor tone (uColorB) on
  // rhythmic accents while keeping neighboring panes distinct.
  if (mod(floor(idx), 5.0) > 3.5 && pick == 0) {
    c = uColorA * 0.72;
  }
  // Many panes are the cover's neutrals: steel, chrome, paper white, the
  // swatch's own light with its colour taken out (a whisper of the hot
  // white kept). The fewer hues a cover has, the more of them.
  float spread = length(uPalette[0] - uPalette[1]) + length(uPalette[2] - uPalette[3]) + length(uPalette[0] - uPalette[2]);
  float neutralShare = mix(0.62, 0.3, smoothstep(0.35, 1.1, spread));
  if (naveHash(idx * 1.31 + 7.7) < neutralShare) {
    float tone = floor(naveHash(idx * 2.17 + 3.1) * 3.0);
    float g = tone < 0.5 ? 0.34 : (tone < 1.5 ? 0.62 : 0.93);
    c = vec3(g);
  }
  // Obsidian panes: the cover's black between the lit glass.
  if (naveHash(idx * 3.71 + 1.3) < 0.2) c = uColorDeep * 0.5 + 0.02;
  return max(c, 0.0);
}

// Deep shadow tone for a glass swatch: neutral swatches sink cleanly to
// obsidian (`uColorDeep`); chromatic ones too, with a breath of their own
// hue (a gold's own shadow read as brown mud).
vec3 naveShadowOf(vec3 glass) {
  float sat = naveSat(glass);
  vec3 warmDeep = uColorDeep + glass * 0.07;
  vec3 coolDeep = mix(uColorDeep, glass * 0.22, 0.35);
  return mix(coolDeep, warmDeep, smoothstep(0.18, 0.45, sat));
}

// Smooth, jewel-like backlit stained glass with diagonal crystal sheen,
// smooth dome luminance, and zero muddy blotches or contour banding.
vec3 naveJewelPane(vec3 glass, float level, float lum, vec2 inCell) {
  vec2 fromMid = inCell - 0.5;
  float radial = clamp(1.0 - 1.05 * dot(fromMid, fromMid), 0.0, 1.0);
  float diag = smoothstep(0.62, 0.0, abs(fromMid.x * 0.72 + fromMid.y * 0.68 - 0.12));
  float sat = naveSat(glass);
  // Subtle optical glass modulation from cover luma (kept smooth & bright).
  float covMod = mix(0.92, 0.76 + 0.46 * lum, 0.2 * uHasCover);
  float x = clamp(level * (0.60 + 0.50 * radial) * covMod + 0.14 * diag * clamp(level, 0.0, 1.0), 0.0, 1.35);
  vec3 deepTint = naveShadowOf(glass);
  // Jewel mid-tone stays clean; neutral chrome gets higher contrast relief.
  vec3 mid = glass * mix(0.88, 1.04, radial);
  // Lit or in shadow, with little between: a half-lit gold reads as mud.
  vec3 c = mix(deepTint, mid, smoothstep(0.22, 0.48, x));
  float hotMix = mix(0.55, 0.78, 1.0 - smoothstep(0.12, 0.35, sat));
  c = mix(c, naveFlare(glass, hotMix), smoothstep(0.66, 1.22, x));
  c += naveFlare(glass, 0.65) * diag * smoothstep(0.32, 0.9, level) * 0.16;
  return c;
}

// Programme per bar: alternates bay emphasis cleanly so verses evolve.
float naveProgramme(highp float row, float face, float up) {
  highp float bar = floor(mod(uBeats / 4.0, 128.0));
  float mode = floor(naveHash(bar + uSection * 3.3) * 4.0);
  float beat = float(mod(floor(uBeats), 4.0));
  float on = 1.0;
  if (mode > 2.5) on = step(0.5, abs(step(0.5, up) - mod(beat, 2.0)));
  else if (mode > 1.5) on = 1.0 - step(0.5, abs(float(mod(face - beat * 2.0, 4.0))));
  else if (mode > 0.5) on = step(0.5, abs(float(mod(row, 2.0)) - mod(beat, 2.0)));
  return on;
}

float naveSlow() {
  return smoothstep(0.62, 0.78, uBeatSeconds);
}

float naveSlowQuiet() {
  return naveSlow() * (1.0 - smoothstep(0.50, 0.80, uIntensity));
}

float naveEnergy() {
  float e = uIntensity + 0.28 * (uEnergy - 0.5) + 0.28 * uCueClimax;
  e -= 0.28 * naveSlowQuiet();
  return clamp(e, 0.0, 1.0);
}

// Only true slow acoustic ballads trigger calm mode; rhythmic hip-hop/rock
// verses stay crisp and reactive.
float naveCalm() {
  float quiet = (1.0 - smoothstep(0.18, 0.38, uIntensity)) * (1.0 - 0.5 * uDrums);
  return clamp(max(naveSlowQuiet(), quiet), 0.0, 1.0);
}

float naveBuilding() {
  return uCueIn < 90.0 ? 1.0 : 0.0;
}

highp float naveBeatSeconds() {
  return max(uBeatSeconds, 0.2);
}

// Beats until the build lands (99 when none).
highp float naveCueBeats() {
  return uCueIn < 90.0 ? uCueIn / naveBeatSeconds() : 99.0;
}

// Beats since the latest landing (99 before any).
highp float naveLandBeats() {
  return uCueSince < 90.0 ? uCueSince / naveBeatSeconds() : 99.0;
}

// 1 from the landing, the hall blown open into the cathedral for two bars,
// closing back smoothly over the third bar.
float naveOpen() {
  float lb = float(naveLandBeats());
  float unfold = smoothstep(0.0, mix(0.16, 2.4, naveCalm()), lb + 0.10);
  return clamp(uCueLanded * 1.35, 0.0, 1.0) * unfold * (1.0 - smoothstep(8.0, 11.5, lb));
}

float naveHold() {
  return 0.0;
}

// Section-specific palette rotation index (strictly within uPalette[0..3]).
float naveSectionHue() {
  return floor(naveHash(uSection + 3.7) * 4.0) * 0.25;
}

// Camera Z in beats: rides on each beat and surges forward on kicks.
highp float naveCamera(float e) {
  highp float n = floor(uBeats);
  float f = fract(uBeats);
  float punch = 0.85 * max(smoothstep(0.45, 0.90, e), smoothstep(0.4, 0.75, uKick)) * (1.0 - naveCalm());
  float g = 1.0 - f;
  float eased = 1.0 - g * g * g;
  return n + f + 0.32 * punch * (eased - f) - 0.68;
}

// Hall half-width: breathes with bass, tightens beat-by-beat during builds,
// and blasts open into the cathedral on landing.
float naveRadius(float e, float open) {
  // In a build the hall never opens again for a quiet last beat.
  float eR = naveBuilding() > 0.5 ? max(e, 0.85) : e;
  float r = 1.0 + 0.36 * (1.0 - eR);
  r *= 1.0 + 0.045 * sin(float(mod(uTime, 100.0)) * 0.9) * (1.0 - eR) + 0.09 * uBass;
  if (naveBuilding() > 0.5) {
    float cb = float(naveCueBeats());
    float beatFloor = floor(cb + 0.15);
    float beatFrac = fract(cb + 0.15);
    // Crisp beat-by-beat squeeze over the final 8 beats, snapping on each beat.
    float stepSq = clamp((8.0 - beatFloor - smoothstep(0.85, 1.0, beatFrac)) / 8.0, 0.0, 1.0);
    float buildTight = max(smoothstep(0.0, 1.0, uCueBuild), stepSq);
    r *= 1.0 - 0.52 * buildTight;
    // The last beat clamps down hardest, so the landing bursts from a pinhole.
    r *= 1.0 - 0.22 * smoothstep(1.0, 0.0, cb);
  }
  float lb = float(naveLandBeats());
  r *= 1.0 + 0.22 * smoothstep(0.0, 24.0, lb) * step(lb, 64.0) * uCueLanded;
  r *= mix(1.0, 2.8, open);
  return r;
}

// Gates per beat: packs closer in builds, capped cleanly to avoid moire.
float naveDensity(highp float b) {
  if (naveBuilding() < 0.5) return 2.0;
  highp float left = naveCueBeats() - (b - uBeats);
  if (left < -0.01) return 2.0;
  if (left < 4.0) return 6.0;
  if (left < 8.0) return 4.0;
  return 2.0;
}

highp float naveNextGate(highp float b) {
  float d = naveDensity(b + 0.001);
  return (floor(b * d + 0.001) + 1.0) / d;
}

highp float naveAhead(highp float b) {
  return (b - uBeats) * naveBeatSeconds();
}

float naveScore(float column, highp float ahead) {
  if (ahead > 5.85) return 0.0;
  return score(column, ahead + 0.03);
}

// Snare held briefly for sharp architectural snaps.
float naveSnareNow() {
  float calm = naveCalm();
  return smoothstep(mix(0.26, 0.15, calm), mix(0.52, 0.35, calm), uSnare);
}

float naveSnap(float snareNow, float e) {
  return step(0.45, snareNow) * step(0.45, max(e, uDrums * 0.7));
}

// Perspective zoom: kicks punch in, builds pull tight in telephoto tension,
// and landings punch FOV dramatically wide.
float naveZoom(float e) {
  float kickPunch = 0.095 * max(uHit, uKick * 0.9) * smoothstep(0.25, 0.75, max(e, uKick)) * (1.0 - 0.7 * naveCalm());
  float buildPull = 0.18 * smoothstep(0.25, 1.0, uCueBuild) * naveBuilding();
  float lb = float(naveLandBeats());
  float landWide = 0.18 * exp(-lb * 0.75) * uCueLanded * step(lb, 8.0);
  return 1.0 - kickPunch - buildPull + landWide;
}

float naveQ(float a, float n, float turn) {
  float seg = TAU / n;
  float l = mod(a - turn, seg) - 0.5 * seg;
  return cos(l);
}

float naveSpacing(float e) {
  float speed = mix(0.42, 1.55, smoothstep(0.45, 0.92, e));
  return NAVE_SPACING * speed * (1.0 - 0.25 * uCueBuild * naveBuilding());
}

float naveBank() {
  highp float ph = floor(mod(uBeats / 16.0, 64.0));
  float was = naveHash(ph - 1.0 + uSection * 7.1) * 2.0 - 1.0;
  float now = naveHash(ph + uSection * 7.1) * 2.0 - 1.0;
  float fracPh = float(uBeats - floor(uBeats / 16.0) * 16.0);
  float lean = 0.16 * mix(was, now, smoothstep(0.0, 1.0, fracPh));
  return lean + 0.20 * (uMelody - 0.5) * uLead + 0.05 * sin(float(mod(uBeats, 64.0)) * PI / 8.0 + uSeed * 6.0);
}

highp float naveTwist(float e, float open) {
  float drive = smoothstep(0.48, 0.88, e) * (1.0 - open);
  float buildSpin = 0.35 * uCueBuild * naveBuilding();
  return float(mod(beatSteps(), 16.0)) * PI * 0.125 * (drive + buildSpin);
}

struct NaveFrame {
  float e;
  float open;
  float hold;
  highp float cam;
  float R;
  float spacing;
  float bank;
  highp float twist;
};

NaveFrame naveFrame() {
  NaveFrame f;
  f.e = naveEnergy();
  f.open = naveOpen();
  f.hold = naveHold();
  f.cam = naveCamera(f.e);
  f.R = naveRadius(f.e, f.open);
  f.spacing = naveSpacing(f.e);
  f.bank = naveBank();
  f.twist = mod(naveTwist(f.e, f.open), TAU);
  return f;
}

vec2 naveProject(highp vec3 w, float bank) {
  return NAVE_VP + rot(-bank) * (w.xy * NAVE_FOCAL / w.z) / naveZoom(naveEnergy());
}

struct NaveGate {
  float kick;
  float snare;
  float thick;
  float light;
  float landing;
};

NaveGate naveGate(highp float b, float e, float drums, float sc, float hold, highp float cam) {
  NaveGate g;
  highp float ahead = naveAhead(b);
  float onBeat = 1.0 - step(0.01, abs(fract(float(b) + 0.5) - 0.5));
  float kickScore = 0.0;
  if (sc > 0.5) {
    kickScore = max(
      max(naveScore(SCORE_KICK, ahead - 0.08), naveScore(SCORE_KICK, ahead - 0.02)),
      max(naveScore(SCORE_KICK, ahead + 0.04), naveScore(SCORE_KICK, ahead + 0.10))
    );
    g.snare = smoothstep(0.24, 0.52, naveScore(SCORE_SNARE, ahead - 0.03)) * max(drums, 0.45);
  } else {
    kickScore = onBeat * 0.65;
    g.snare = 0.0;
  }
  g.kick = smoothstep(0.16, 0.60, kickScore) * mix(0.85, 1.0, onBeat);
  // Universal foreground kick gate trigger: whenever live kick/hit > 0.45,
  // ignite the nearest approaching beat gate unmistakably across every song.
  float nearCam = float(b - cam);
  float isNearGate = smoothstep(0.08, 0.25, nearCam) * (1.0 - smoothstep(1.05, 1.45, nearCam));
  float liveKick = smoothstep(0.32, 0.62, max(uKick, uHit)) * isNearGate * mix(0.4, 1.0, onBeat);
  g.kick = max(g.kick, liveKick);

  float bar = onBeat * step(mod(floor(float(b) + 0.5), 4.0), 0.5);
  // Well-proportioned thick 3D portal gates (never flat opaque slabs).
  g.thick = onBeat * (0.040 + 0.040 * bar) + (0.11 + 0.14 * max(e, 0.45)) * g.kick;
  highp float landB = uBeats + naveCueBeats();
  g.landing = naveBuilding() * (1.0 - step(0.5 / naveDensity(b), abs(float(b - landB)))) * step(-0.05, float(naveCueBeats()));
  float tight = step(2.5, naveDensity(b));
  g.thick += tight * (0.025 + 0.035 * uCueBuild);
  g.thick = mix(min(g.thick, 0.28), 0.34, g.landing);
  g.light = 0.35 + 0.35 * bar + 2.1 * g.kick;
  g.light *= mix(1.0, 0.03, hold * (1.0 - g.landing));
  g.light += 2.2 * g.landing;
  return g;
}

void naveShapes(float open, out float nBase, out float nAlt) {
  float pick = floor(mod(uSeed * 7.0 + uSection, 4.0));
  if (uIntensity > 0.45) {
    nBase = pick < 1.0 ? 4.0 : (pick < 2.0 ? 6.0 : (pick < 3.0 ? 8.0 : 5.0));
  } else {
    nBase = pick < 2.0 ? 8.0 : 10.0;
  }
  nAlt = nBase < 4.5 ? 8.0 : (nBase < 6.5 ? 4.0 : (nBase < 8.5 ? 4.0 : 6.0));
  if (open > 0.05) {
    nBase = 8.0;
    nAlt = 12.0;
  }
}

#ifndef LAYER
// Every pixel leaves as one of the cover's own hues or as a neutral, never
// a shade between two of them or outside them (mixed or lifted swatches
// were what showed marigold, raspberry, mint and peach). The pixel keeps
// its light; its colour turns to the nearest cover swatch at that swatch's
// own saturation, or to grey when it is far from every swatch or barely
// coloured. More light is the swatch multiplied (HDR), never the swatch
// lifted toward white (emerald to mint, crimson to raspberry): the shared
// tone curve scales all three channels by the brightest, so it stays its
// hue. The grade after (final.glsl's saturation and lift) adds a little,
// so the chroma starts a little under the swatch's, a pale cream's well
// under.
vec3 naveCoverOnly(vec3 c) {
  c = max(c, 0.0);
  const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);
  float y = dot(c, LUMA);
  vec3 v = c - y;
  float vl = length(v);
  if (y < 1e-4) return c;
  vec3 dir = v / max(vl, 1e-5);
  float best = -2.0;
  vec3 bestDir = dir;
  float bestS = 0.0;
  float bestTop = 1.0;
  for (int i = 0; i < 4; i++) {
    vec3 sw = naveSwatch(i);
    float sy = max(dot(sw, LUMA), 1e-3);
    vec3 sv = sw - sy;
    float sl = length(sv);
    if (sl < 0.06 * sy) continue;
    float cosA = dot(dir, sv / sl);
    if (cosA > best) {
      best = cosA;
      bestDir = sv / sl;
      bestS = sl / sy;
      bestTop = sy;  // how light the swatch itself is
    }
  }
  if (bestS <= 0.0) return vec3(y);
  float paleSwatch = smoothstep(0.55, 0.75, bestTop) * (1.0 - smoothstep(0.35, 0.6, bestS));
  // The grade's saturation clips a vivid swatch's weakest channel and
  // turns its hue (crimson to raspberry, cobalt to cyan): those start
  // further under.
  float chroma = bestS * mix(mix(0.95, 0.62, smoothstep(1.2, 2.0, bestS)), 0.5, paleSwatch);
  float rel = (vl / y) / bestS;
  // A hue well below its swatch's light goes to obsidian grey: a dark gold
  // is brown mud, a dark orange red-brown.
  float keep = smoothstep(0.5, 0.7, best) * smoothstep(0.32, 0.37, rel) * smoothstep(0.26, 0.32, y / bestTop);
  // Bright emerald already reads mint and bright crimson raspberry: a hue
  // stops at about its swatch's own light.
  // The shared lift brightens a drop by up to half again: leave room.
  // Rolled off rather than clipped, so a brushed or lit surface keeps its
  // grain instead of going flat at the cap.
  // The shared pass lifts a lit frame by about 1.4 (gold went butter):
  // the hue tops out well under its swatch here.
  // (A very vivid, dark swatch such as crimson keeps more: held down it
  // turned wine.)
  float top = bestTop * mix(0.7, 0.95, smoothstep(1.0, 2.0, bestS)) / (1.0 + 0.5 * uDrop);
  float yc = top * 1.2 * y / (y + 0.2 * top);
  vec3 w = bestDir * chroma * yc;
  vec3 lim = mix(vec3(1e3), yc / max(-w, vec3(1e-5)), step(w, vec3(-1e-5)));
  float t = min(1.0, min(lim.x, min(lim.y, lim.z)));
  // Light far past what the hue can hold is a white-hot core (the orange
  // square on white paper), not a flat sheet of the swatch.
  float core = smoothstep(2.0 * top, 4.0 * top, y);
  return mix(mix(vec3(y), yc + w * t, keep), vec3(min(y, 1.3)), core);
}


// Metallic/stone leading line with 3D specular lip, anti-aliased via `fine`.
vec3 naveLeading(vec2 edge, float fine, vec3 rimTint) {
  float dEdge = min(edge.x, edge.y * 1.5);
  float seam = 1.0 - smoothstep(0.018, 0.048, dEdge);
  float bevel = smoothstep(0.022, 0.045, dEdge) * (1.0 - smoothstep(0.045, 0.085, dEdge));
  float aa = 1.0 - fine;
  return uColorDeep * 0.25 * seam * aa + vec3(0.72) * bevel * 0.55 * aa * (0.6 + 0.4 * peakOf3(rimTint));
}

// Crisp 4-point diamond hat sparkle sconce.
float naveHatSpark(vec2 d, float r) {
  float core = smoothstep(r * 0.7, r * 0.12, length(d));
  float starH = exp(-abs(d.y) / (r * 0.16)) * exp(-abs(d.x) / (r * 1.45));
  float starV = exp(-abs(d.x) / (r * 0.16)) * exp(-abs(d.y) / (r * 1.45));
  return clamp(core + 0.9 * max(starH, starV), 0.0, 1.4);
}

// The bass rib at a corner of the hall: a hard-edged black band whose
// width is the bass, with a white-hot line down its middle (x: the band,
// y: the line). Crisp, so a steady bass draws architecture, not a smudge.
vec2 naveBassRib(float corner) {
  float b = smoothstep(0.3, 0.95, uBass);
  float w = 0.22 * b;
  float px = 0.008;
  float band = smoothstep(w + px, w - px, corner) * step(0.01, b);
  float line = smoothstep(0.22 * w + px, 0.22 * w - px, corner) * step(0.01, b);
  return vec2(band, line);
}

// Analytical 3D Gothic Cathedral interior + backlit Rose Window + volumetric
// light shafts + polished reflective floor (shared cleanly by Film and Live).
vec3 naveCathedral(highp vec2 p, float e, float snareNow, float open, highp float cam, float spacing, float sc, float bank) {
  highp vec2 slopeVec = p / NAVE_FOCAL;
  highp float zFloor = slopeVec.y < -1e-4 ? NAVE_CATH_FLOOR / (-slopeVec.y) : 1e5;
  // Each cover builds its own cathedral: its plan (narrow and tall, wide
  // and low), vault pitch, bay rhythm, window width, the rose's spokes,
  // the floor's flags.
  float hc = fract(dot(uColorA + 2.0 * uColorD + 3.0 * uColorE, vec3(17.1, 31.7, 9.3)) * 13.7);
  float hc2 = fract(hc * 7.31 + 0.27);
  float style = naveStyle();
  float catW = NAVE_CATH_W * (style < 0.5 ? 0.86 : (style < 1.5 ? 1.12 : (style < 2.5 ? 1.4 : 1.0)));
  float catV = NAVE_CATH_VAULT * (style < 0.5 ? 1.3 : (style < 1.5 ? 0.95 : (style < 2.5 ? 0.85 : 1.1)));
  highp float zSide = abs(slopeVec.x) > 1e-4 ? catW / abs(slopeVec.x) : 1e5;
  float pitch = style < 0.5 ? 1.25 : (style < 1.5 ? 0.42 : (style < 2.5 ? 0.0 : 0.85));
  float roofK = style > 1.5 && style < 2.5 ? 1.35 : 0.80;
  highp float vaultDenom = pitch * abs(slopeVec.x) + roofK * max(slopeVec.y, 0.0);
  highp float zVault = vaultDenom > 1e-4 ? catV / vaultDenom : 1e5;
  // The Romanesque hall is a round barrel vault springing from the walls'
  // tops (a circle across the hall), not a gable.
  float springY = catV * 0.32;
  if (style > 0.5 && style < 1.5) {
    highp float aa = dot(slopeVec, slopeVec);
    highp float bb = slopeVec.y * springY;
    highp float disc = bb * bb - aa * (springY * springY - catW * catW);
    highp float zb = (bb + sqrt(max(disc, 0.0))) / max(aa, 1e-6);
    zVault = slopeVec.y * zb > springY ? zb : 1e5;
  }

  highp float wallZ = min(zFloor, min(zSide, zVault));
  highp float hitZ = min(wallZ, NAVE_ROSE_Z);
  bool isEnd = wallZ >= NAVE_ROSE_Z - 0.01;
  bool isFloor = !isEnd && zFloor <= min(zSide, zVault);
  bool isVault = !isEnd && !isFloor && zVault < zSide;

  highp vec3 pos = vec3(slopeVec * float(hitZ), float(hitZ));
  highp float hitB = cam + hitZ / spacing;

  // Beat pulse & kick surge driving the cathedral illumination.
  float beatPulse = exp(-fract(float(uBeats)) * 3.2);
  float pulse = 0.55 + 0.45 * beatPulse + 0.55 * max(uHit, uKick);
  float bayLen = mix(3.4, 6.2, hc);
  highp float alongBay = pos.z / bayLen + cam * spacing / bayLen;
  float bayIdx = floor(float(alongBay));
  float bayFrac = fract(float(alongBay));

  // Stone palette derived 100% from cover (`uColorDeep`, `uColorC`, `uColorE`).
  vec3 stoneRaw = mix(uColorDeep * 1.4, mix(uColorC, uColorE, 0.35), 0.26);
  // Stone is the cover's charcoal and concrete, barely tinted: never brown.
  // A fill of grey light so the hall is never a black void around its glass.
  vec3 stoneBase = mix(vec3(dot(stoneRaw, vec3(0.3, 0.55, 0.15))) * 1.15, stoneRaw, 0.25) + vec3(0.075);
  // The stonework's edges are steel: only the glass carries the cover's hues.
  vec3 ribColor = vec3(0.8);
  vec3 roseHeartColor = naveFlare(uColorA, 0.52);
  // Precompute derivative outside divergent floor branch (ES 3.00 clean).
  float fineT = smoothstep(0.10, 0.32, fwidth(float(hitZ) * 0.45));

  vec3 color = vec3(0.0);

  if (isEnd) {
    // CHOIR END WALL: Monumental 3D Rose Window + twin flanking lancets.
    vec2 w = pos.xy - vec2(0.0, 1.35);
    // The rose's outline is the building's: round, a square screen, a diamond.
    float r = style > 2.5 ? (abs(w.x) + abs(w.y)) * 0.78 : (style > 1.5 ? max(abs(w.x), abs(w.y)) * 0.95 : length(w));
    float ang = atan(w.y, w.x);
    float roseR = 6.2;
    float inRose = smoothstep(roseR + 0.14, roseR - 0.06, r);
    float outside = max(r - roseR, 0.0);

    // Sculpted 3D concentric rings, 12 spokes, inner trefoils, outer cusps.
    float ring1 = smoothstep(0.26, 0.06, abs(r - 1.75));
    float ring2 = smoothstep(0.28, 0.07, abs(r - 3.90));
    float ring3 = smoothstep(0.34, 0.09, abs(r - (roseR - 0.14)));
    float nSpokes = hc2 < 0.33 ? 4.0 : (hc2 < 0.66 ? 6.0 : 8.0);
    float spokes = smoothstep(0.26, 0.05, abs(sin(ang * nSpokes)) * r) * step(1.65, r);
    float petalAng = (floor(ang / TAU * 12.0) + 0.5) * TAU / 12.0;
    float foilD = length(w - 2.82 * vec2(cos(petalAng), sin(petalAng)));
    float foil = smoothstep(0.20, 0.05, abs(foilD - 0.62));
    float outerFoilD = length(w - 5.02 * vec2(cos(petalAng), sin(petalAng)));
    float outerFoil = smoothstep(0.22, 0.06, abs(outerFoilD - 0.72));
    float tracery = clamp(max(max(ring1, ring2), max(ring3, max(spokes, max(foil, outerFoil)))), 0.0, 1.0);

    float petalIdx = floor(ang / TAU * 12.0);
    float ringIdx = floor(r / 1.95);
    vec3 glass = navePaneHue(petalIdx * 3.0 + ringIdx * 5.0 + uSection * 7.0);
    vec2 cuv = clamp(vec2(0.5) + w / (2.0 * roseR), 0.02, 0.98);
    float lum = dot(cover(cuv), vec3(0.3, 0.55, 0.15));

    float hub = smoothstep(1.50, 0.25, r);
    float midGlow = (1.18 - 0.44 * (r / roseR)) * (0.74 + 0.36 * pulse);
    vec3 glassCol = naveJewelPane(glass, midGlow * (1.0 - 0.65 * tracery), lum, fract(cuv * 2.0));
    // 3D beveled stone tracery lit warmly from the center hub.
    vec3 traceryStone = mix(uColorDeep * 0.45, stoneBase * 1.45, smoothstep(roseR, 1.3, r)) + naveFlare(glass, 0.45) * 0.28 * (1.0 - tracery * 0.5);
    color = mix(glassCol, traceryStone, tracery) * inRose;
    // Blazing rose heart pulsing on every beat.
    color += naveFlare(roseHeartColor, 0.65) * hub * (0.68 + 0.58 * pulse) * inRose;

    // A sky cover's choir is an open oculus on a white sun ringed in steel.
    float sky = naveSky();
    if (sky > 0.0) {
      float sunR = 3.4 + 0.5 * pulse;
      float sun = smoothstep(sunR + 0.12, sunR - 0.3, r);
      float steel = smoothstep(0.16, 0.04, abs(r - (sunR + 1.1))) + smoothstep(0.12, 0.03, abs(r - (sunR + 2.4)));
      float sunRays = pow(0.5 + 0.5 * cos(ang * 16.0 + float(mod(uBeats, 64.0)) * 0.4), 6.0) * smoothstep(roseR, sunR, r);
      vec3 sky3 = mix(uColorA, uColorD, 0.3);
      vec3 oculus = sky3 * (0.55 + 0.3 * pulse) * (1.0 - smoothstep(sunR, roseR, r) * 0.5);
      oculus += vec3(1.0) * (sun * (1.25 + 0.4 * pulse) + sunRays * 0.45);
      oculus = mix(oculus, vec3(0.55, 0.58, 0.62) * (0.6 + 0.5 * pulse), clamp(steel, 0.0, 1.0));
      color = mix(color, oculus * inRose, sky);
    }

    // Flanking tall pointed choir lancets left and right of the rose.
    vec2 lw = vec2(abs(pos.x) - 9.4, pos.y + 0.9);
    float lHw = 1.75;
    float lArc = length(vec2(abs(lw.x) + lHw, lw.y - 1.4)) - 2.0 * lHw;
    float lShape = lw.y < 1.4 ? max(abs(lw.x) - lHw, -4.6 - lw.y) : max(lArc, -4.6 - lw.y);
    float inLancet = smoothstep(0.1, -0.05, lShape) * step(6.6, abs(pos.x));
    float lBevel = smoothstep(0.7, 0.0, max(lShape, 0.0)) * step(6.6, abs(pos.x));
    vec3 lGlass = navePaneHue(step(0.0, pos.x) * 3.0 + uSection * 5.0 + 1.0);
    vec2 lCell = fract(vec2(lw.x / 1.75, (lw.y + 4.6) * 0.35));
    vec3 lCol = naveJewelPane(lGlass, 0.68 + 0.45 * pulse, lum, lCell);

    // Choir stone arch surround & vertical ribs.
    float surround = smoothstep(1.4, 0.0, outside);
    float archD = style > 0.5 && style < 1.5 ? length(vec2(pos.x, max(pos.y - springY, 0.0))) - (catW - 0.3) : pitch * abs(pos.x) + roofK * max(pos.y, 0.0) - (catV - 0.3);
    float choirArch = smoothstep(0.38, 0.0, abs(archD));
    vec3 endStone = stoneBase * (0.65 + 0.35 * smoothstep(-6.0, 6.0, pos.y)) + vec3(0.8) * surround * 0.4 * pulse;
    endStone += lGlass * lBevel * 0.55 * pulse;
    endStone += ribColor * choirArch * 0.55;
    color = mix(endStone, color, inRose);
    color = mix(color, lCol, inLancet * step(style, 0.5));
  } else if (isFloor) {
    // POLISHED CATHEDRAL FLOOR: Flagstone tiles + specular rose mirror streak
    // + colored stained-glass pools from the tall side lancets.
    float tileK = mix(0.28, 0.62, hc2);
    vec2 tileCoord = vec2(pos.x * tileK, (pos.z + float(cam) * spacing) * tileK);
    vec2 tileF = fract(tileCoord);
    vec2 tileEdge = min(tileF, 1.0 - tileF);
    float seam = mix(1.0 - smoothstep(0.015, 0.055, min(tileEdge.x, tileEdge.y)), 0.0, fineT);

    // Rose reflection streak down the center aisle, widening gently near viewer.
    float aisleW = 1.6 + 0.16 * (NAVE_ROSE_Z - pos.z);
    float roseStreak = exp(-(pos.x * pos.x) / (aisleW * aisleW * 0.45));
    float roseDist = exp(-max(NAVE_ROSE_Z - pos.z, 0.0) * 0.045);
    vec3 roseRefl = vec3(0.85) * roseStreak * (0.32 + 0.48 * roseDist) * pulse;

    // Side lancet colored glass pools sweeping across the floor per bay.
    float bayLight = mix(0.65, 1.25, step(0.5, mod(bayIdx + floor(uBeats), 2.0)));
    float sidePool = smoothstep(2.0, 9.5, abs(pos.x)) * exp(-abs(bayFrac - 0.5) * 3.8);
    vec3 lancetPoolHue = navePaneHue(step(0.0, pos.x) * 3.0 + bayIdx * 7.0 + uSection * 5.0);
    vec3 poolRefl = lancetPoolHue * sidePool * bayLight * (0.28 + 0.30 * pulse);

    // Dark polished obsidian/slate stone base with subtle reflection & tile catchlights.
    vec3 floorMat = uColorDeep * (0.55 + 0.35 * (1.0 - seam)) + stoneBase * 0.32 * (1.0 - seam);
    // Each building its own floor: a harlequin of black and white marble
    // (faceted), the cover's stripes running down the hall (Romanesque),
    // a mirror of the sky (atrium), broad concrete flags (concrete hall).
    if (style > 2.5) {
      vec2 dia = vec2(tileCoord.x + tileCoord.y, tileCoord.x - tileCoord.y) * 0.7;
      float check = mod(floor(dia.x) + floor(dia.y), 2.0);
      floorMat = mix(uColorDeep * 0.6, vec3(0.62), check) * (1.0 - 0.6 * seam);
    } else if (style > 0.5 && style < 1.5) {
      float lane = mod(floor(pos.x * 0.45 + 0.5), 2.0);
      floorMat = (lane < 0.5 ? naveSwatch(0) : naveSwatch(3)) * 0.42 * (1.0 - 0.7 * seam);
    } else if (style < 0.5) {
      floorMat = mix(naveSwatch(0) * 0.35, vec3(0.75), roseStreak * 0.5) * (1.0 - 0.5 * seam);
    }
    color = floorMat + roseRefl * 0.7 + poolRefl + ribColor * seam * 0.08 * roseStreak;
  } else {
    // CATHEDRAL SIDE WALLS (pointed lancets) & POINTED RIBBED VAULT (oculi/rose bays).
    float wSide = isVault ? (pos.x >= 0.0 ? 1.0 : -1.0) * (10.0 - length(vec2(pos.x, pos.y))) : pos.y;
    vec2 bayUv = vec2((bayFrac - 0.5) * bayLen, isVault ? (abs(pos.x) - 5.2) * 0.85 : (pos.y + 0.3));
    float faceId = isVault ? (pos.x > 0.0 ? 2.0 : 3.0) : (pos.x > 0.0 ? 1.0 : 0.0);

    float glassIn = 0.0;
    float tracery = 0.0;
    float outside = 1.0;
    vec2 cuv = vec2(0.5);

    if (isVault) {
      // Vault oculus rose medallions nestled between diagonal stone vault ribs.
      vec2 vc = vec2(bayUv.x, (abs(pos.x) - 5.2) * 0.65);
      float vr = style > 2.5 ? (abs(vc.x) + abs(vc.y)) * 0.8 : (style > 1.5 ? max(abs(vc.x), abs(vc.y)) : length(vc));
      float vang = atan(vc.y, vc.x);
      float oR = 1.48;
      glassIn = smoothstep(oR + 0.06, oR - 0.04, vr);
      outside = max(vr - oR, 0.0);
      tracery = max(smoothstep(0.14, 0.03, abs(vr - 0.62)), smoothstep(0.14, 0.03, abs(sin(vang * 4.0)) * vr) * step(0.55, vr));
      cuv = clamp(vec2(0.5) + vc / (2.0 * oR), 0.02, 0.98);
    } else {
      // Soaring pointed Gothic lancet window with clean central mullion & arch tracery.
      float hw = mix(1.05, 1.9, fract(hc * 3.7));
      float spring = 1.65;
      // Some covers get paired lancets in each bay.
      float twin = step(0.55, hc2) * step(2.6, hw * 2.0);
      float ax = twin > 0.5 ? abs(abs(bayUv.x) - hw * 0.55) * 1.9 : abs(bayUv.x);
      // Pointed (Gothic), round (Romanesque), a tall slot (concrete), or
      // a diamond (faceted): the window's outline is the building's.
      float arc = style < 0.5 ? length(vec2(ax + hw, bayUv.y - spring)) - 2.0 * hw : length(vec2(ax, bayUv.y - spring)) - hw;
      float body = max(ax - hw, -3.9 - bayUv.y);
      float shape = bayUv.y < spring ? body : max(arc, -3.9 - bayUv.y);
      if (style > 1.5 && style < 2.5) shape = max(ax - hw * 0.45, max(-3.9 - bayUv.y, bayUv.y - (spring + 3.2)));
      if (style > 2.5) shape = (ax / hw + abs(bayUv.y - 0.6) / 3.6 - 1.0) * hw;
      glassIn = smoothstep(0.06, -0.04, shape);
      outside = max(shape, 0.0);
      // Clean vertical mullion + trefoil ring in the arch head (no noisy black diamond mesh!).
      float mullion = smoothstep(0.11, 0.02, ax) * step(bayUv.y, spring + 1.45);
      float headRing = smoothstep(0.11, 0.02, abs(length(vec2(bayUv.x, bayUv.y - (spring + 1.02))) - 0.48));
      tracery = max(mullion, headRing);
      cuv = clamp(vec2(bayUv.x / (2.0 * hw) + 0.5, (bayUv.y + 3.9) / 7.2), 0.02, 0.98);
    }

    vec3 glass = navePaneHue(faceId * 5.0 + bayIdx * 7.0 + uSection * 5.0);
    // The Romanesque hall's walls are a colonnade: between the piers it is
    // open onto the cover's own field of stripes (TRICERATOPS' red and blue).
    if (style > 0.5 && style < 1.5 && !isVault) {
      float bayOpen = (1.0 - smoothstep(0.7, 0.8, abs(bayFrac - 0.5) * 2.0)) * step(pos.y, springY - 0.4);
      float stripe = mod(floor(float(alongBay) * 5.0), 2.0);
      glass = stripe < 0.5 ? naveSwatch(0) : naveSwatch(3);
      glassIn = max(glassIn * (1.0 - bayOpen), bayOpen);
      tracery *= 1.0 - bayOpen;
      outside = mix(outside, 0.0, bayOpen);
    }
    float lum = dot(cover(cuv), vec3(0.3, 0.55, 0.15));
    float bayBeat = mix(0.68, 1.22, step(0.5, mod(bayIdx + floor(uBeats), 2.0)));
    float snareFlash = snareNow * (isVault ? 0.35 : 0.75);
    float gLevel = (0.58 + 0.25 * e + 0.38 * pulse + snareFlash) * bayBeat * (1.0 - 0.85 * tracery);
    vec3 glassCol = naveJewelPane(glass, gLevel, lum, fract(cuv * vec2(2.0, 3.0)));
    glassCol = mix(glassCol, naveFlare(glass, 0.55), snareFlash * 0.55);

    // 3D Stone Piers, Transverse Vault Ribs & Recessed Window Reveals.
    float bayEdge = abs(bayFrac - 0.5) * 2.0; // 1 at bay divider pier
    float pier = smoothstep(0.84, 0.96, bayEdge);
    float pierHighlight = smoothstep(0.88, 0.99, bayEdge) * (1.0 - smoothstep(0.99, 1.0, bayEdge));
    float ridge = isVault ? exp(-abs(pos.x) * 1.4) : exp(-abs(pos.y - 4.5) * 0.8);
    float bevel = smoothstep(0.45, 0.0, outside);
    float topLit = clamp(0.45 + 0.55 * (bayUv.y / 5.0), 0.0, 1.0);
    vec3 wallStone = stoneBase * (0.55 + 0.50 * topLit) * (1.0 - 0.32 * pier);
    // Engaged 3D pier rim catching light from the rose window ahead (`bayFrac` slope!).
    float facingRose = smoothstep(0.84, 0.96, bayEdge) * step(0.5, bayFrac);
    wallStone += vec3(0.8) * facingRose * 0.32 * pulse;
    wallStone += ribColor * max(pierHighlight, ridge * 0.65) * (0.45 + 0.45 * pulse + 0.45 * snareNow);
    wallStone += glass * bevel * 0.65 * (0.6 + 0.4 * pulse);

    vec3 traceryMat = mix(uColorDeep * 0.45, stoneBase, 0.45) + naveFlare(glass, 0.4) * 0.22;
    color = mix(wallStone, mix(glassCol, traceryMat, tracery), glassIn);
    // A sky cover's hall has no roof: an open atrium onto its own sky, a
    // white sun overhead and steel beams crossing it at each bay.
    if (style < 0.5 && isVault) {
      highp vec2 up2 = slopeVec - vec2(0.0, 0.55);
      float sunGlow = exp(-length(up2) * 3.0);
      vec3 sky = mix(naveSwatch(0), vec3(1.0), smoothstep(0.35, 0.95, sunGlow)) * (0.75 + 0.25 * pulse);
      float beam = smoothstep(0.86, 0.9, abs(bayFrac - 0.5) * 2.0);
      color = mix(sky, vec3(0.5, 0.53, 0.56) * (0.5 + 0.4 * pulse), beam);
    }
  }

  // Atmospheric distance depth + VOLUMETRIC 3D GOD-RAYS from the Rose Window.
  float fog = exp(-float(hitZ) * 0.014);
  vec3 haze = mix(vec3(dot(uColorDeep, vec3(0.33))), uColorDeep, 0.5) * (0.45 + 0.45 * pulse);
  color = mix(haze, color, fog);

  // Project rose window center (0, 1.35, NAVE_ROSE_Z) into slope space for true 3D god-rays.
  vec2 roseCenterSlope = vec2(0.0, 1.35) / NAVE_ROSE_Z;
  vec2 rDelta = slopeVec - roseCenterSlope;
  float rDist = length(rDelta);
  float rAng = atan(rDelta.y, rDelta.x);
  // Twelve sculpted light shafts + wide radial halo radiating down the nave.
  float shafts = 0.5 + 0.5 * cos(rAng * 12.0 + float(mod(uBeats * 0.25, TAU)));
  shafts = pow(shafts, 2.2) * exp(-rDist * 2.4) * smoothstep(0.02, 0.42, float(hitZ) / NAVE_ROSE_Z);
  float roseBloom = exp(-rDist * 5.2) * (0.28 + 0.32 * pulse);
  // The rose's shafts are white light on the stone; the cover's hues stay
  // in the glass.
  vec3 rayHue = vec3(0.85);
  color += rayHue * (shafts * 0.25 * pulse + roseBloom * 0.6);

  return color;
}

#ifdef FILM
void main() {
  highp vec2 uv = vUv;
  NaveFrame f = naveFrame();
  float e = f.e;
  float sc = hasScore();
  float drums = sc * (1.0 - 0.6 * naveCalm());
  float open = f.open;
  float hold = f.hold;
  highp float cam = f.cam;
  float R = f.R;
  float spacing = f.spacing;
  float snareNow = naveSnareNow() * (1.0 - hold);

  highp vec2 p = centered() - NAVE_VP;
  p = rot(f.bank) * p * naveZoom(e);

  // When fully in the cathedral hold, render the 3D cathedral directly.
  vec3 color = vec3(0.0);
  if (open > 0.96) {
    color = naveCathedral(p, e, snareNow, open, cam, spacing, sc, f.bank);
  } else {
    highp float s = max(length(p), 1e-4) / NAVE_FOCAL;
    float a = atan(p.y, p.x) + float(f.twist);

    float nBase;
    float nAlt;
    naveShapes(open, nBase, nAlt);
    float turnBase = -PI * 0.5 - PI / nBase;
    float turnAlt = -PI * 0.5 - PI / nAlt;
    float qBase = naveQ(a, nBase, turnBase);
    float qAlt = naveQ(a, nAlt, turnAlt);

    highp float b = naveNextGate(cam + 0.02);
    float shape = naveSnap(snareNow, e);
    float panelFlash = 0.0;
    highp vec2 slope = abs(p) / NAVE_FOCAL;
    vec3 air = vec3(0.0);
    float hitKind = 0.0; // 0 none, 1 wall, 2 gate front, 2.5 gate inner bore, 3 snare fin
    highp float hitZ = 0.0;
    highp float hitB = 0.0;
    float hitShape = shape;
    float frameDepth = 0.0;
    float boreDepth = 0.0;
    float gateIndex = 0.0;
    NaveGate hit;
    hit.kick = 0.0;
    hit.snare = 0.0;
    hit.thick = 0.0;
    hit.light = 0.0;
    hit.landing = 0.0;

    const int GATES = 40;
    for (int i = 0; i < GATES; i++) {
      highp float z = (b - cam) * spacing;
      float qSeg = mix(qBase, qAlt, shape);
      highp float zWall = R / (s * qSeg);
      // Merge cleanly beyond ~6.5 gates into the luminous core (zero moire).
      if (zWall < z || z > min(28.0, 7.2 * R)) {
        hitKind = 1.0;
        hitZ = zWall;
        hitB = cam + zWall / spacing;
        hitShape = shape;
        break;
      }
      NaveGate g = naveGate(b, e, drums, sc, hold, cam);
      highp float m = s * z * qSeg / R;
      float distFade = 1.0 - smoothstep(3.8 * R, 6.8 * R, float(z));
      float countFade = 1.0 - smoothstep(3.8, 6.5, float(i));
      float thick = g.thick * (1.0 - smoothstep(0.2, 0.7, open)) * distFade * countFade;
      thick *= smoothstep(1.0, 2.5, thick * R * NAVE_FOCAL / max(float(z), 0.05) * uRes.y);
      float inner = 1.0 - thick;

      // Real 3D extruded portal depth (deeper on kick gates).
      float gateDepth = (0.12 + 0.24 * g.kick + 0.14 * g.landing) * spacing * distFade;
      if (thick > 0.005) {
        if (m > inner) {
          hitKind = 2.0;
          hitZ = z;
          hitB = b;
          hit = g;
          hit.thick = thick;
          frameDepth = float(m - inner) / max(thick, 1e-3);
          hitShape = shape;
          gateIndex = float(i);
          break;
        }
        // Test ray intersection against the extruded INNER BORE wall of the gate!
        highp float zBack = z + gateDepth;
        highp float mBack = s * zBack * qSeg / R;
        if (mBack > inner && zBack < zWall) {
          float tBore = clamp(float(inner - m) / max(float(mBack - m), 1e-4), 0.0, 1.0);
          hitKind = 2.5;
          hitZ = mix(z, zBack, tBore);
          hitB = b + tBore * gateDepth / spacing;
          hit = g;
          hit.thick = thick;
          frameDepth = 0.0;
          boreDepth = tBore;
          hitShape = shape;
          gateIndex = float(i);
          break;
        }
      }

      // 3D tapered Gothic snare clerestory fins (never drawn when cathedral opens).
      if (open < 0.25) {
        float nearest = step(0.65 * R, float(z)) * step(float(z), max(2.1 * R, 0.7 * R + spacing));
        float flash = nearest * snareNow * mix(0.35, 1.0, smoothstep(0.25, 0.85, max(e, drums)));
        if (g.snare > 0.08 || flash > 0.05) {
          float reach = max(g.snare * (0.16 + 0.26 * (1.0 - smoothstep(0.3, 2.6, float(naveAhead(b))))), 0.36 * flash);
          highp vec2 at = slope * z / R;
          float taper = max(1.0 - 0.42 * abs(at.y) / 0.78, 0.2);
          float edgeX = 1.0 - reach * taper;
          if (at.x > edgeX && at.y < 0.78) {
            hitKind = 3.0;
            hitZ = z;
            hitB = b;
            hit = g;
            frameDepth = float(at.x - edgeX) / max(reach * taper, 1e-3);
            hitShape = shape;
            panelFlash = flash;
            break;
          }
        }
      }

      // Volumetric halo hanging inside each gate opening (strictly cover-faithful!).
      if (thick > 0.005) {
        float halo = exp(-float(inner - m) * 6.5 / max(thick * 3.5, 0.22));
        vec3 haloCol = naveFlare(uColorA, 0.45 * g.kick);
        if (g.kick < 0.3) haloCol = mix(uColorD, uColorA, 0.4);
        air += haloCol * halo * g.light * (0.065 + 0.05 * g.kick) * exp(-float(z) * 0.065) * distFade;
      }
      b = naveNextGate(b);
    }

    if (hitKind < 0.5) {
      float qSeg = mix(qBase, qAlt, shape);
      hitZ = R / (s * qSeg);
      hitB = cam + hitZ / spacing;
      hitKind = 1.0;
      hitShape = shape;
    }
    air = min(air, vec3(0.75));
    float hitSnare = hitShape;
    float gateKick = hit.kick;
    float gateLight = hit.light;

    float up = abs(mod(a + PI * 0.5 + PI, TAU) - PI) / PI;
    float n = mix(nBase, nAlt, step(0.5, hitSnare));
    float turn = mix(turnBase, turnAlt, step(0.5, hitSnare));
    float segA = TAU / n;
    float local = mod(a - turn, segA) / segA;
    float face = floor(mod(a - turn, TAU) / segA);
    float corner = 1.0 - abs(local - 0.5) * 2.0; // 0 at corner rib, 1 at face middle
    float level;
    highp float seg = floor(hitB - 0.001);
    float hueAt = float(mod(seg, 16.0)) * 0.23 + up * 0.3 + mod(face, 2.0) * 0.27 + uSeed * 0.37 + naveSectionHue();

    // Check if the landing breaks this wall cell into the Cathedral behind it.
    bool showCathedral = false;
    if (hitKind < 1.5 && open > 0.01) {
      float cells0 = n > 7.0 ? 2.0 : 3.0;
      highp vec2 cell = vec2(floor(local * cells0) + face * 4.0, floor(hitB * 2.0));
      float gone = open * 1.65 - 0.45 * clamp(float(hitB - cam) / 16.0, 0.0, 1.0) - 0.55 * hash12(cell + floor(uSeed * 50.0));
      if (gone > 0.0) {
        showCathedral = true;
      }
    }

    if (showCathedral) {
      color = naveCathedral(p, e, snareNow, open, cam, spacing, sc, f.bank);
    } else if (hitKind < 1.5) {
      // TUNNEL WALLS: Jewel stained glass + 3D beveled metallic cames + bass-swelling ribs.
      highp float rowF = hitB * 2.0;
      highp float row = floor(rowF);
      float cells = n > 7.0 ? 2.0 : 3.0;
      float colF = local * cells;
      float col = floor(colF);
      vec2 inCell = vec2(fract(colF), fract(float(rowF)));
      vec2 edge = min(inCell, 1.0 - inCell);
      float fine = smoothstep(0.12, 0.36, fwidth(float(rowF)));

      float band = clamp(up + (col - 0.5 * (cells - 1.0)) * 0.05, 0.0, 1.0);
      highp float cellAhead = naveAhead((row + 0.5) * 0.5);
      float spec = sc > 0.5 && cellAhead < 5.85 ? futureSpectrum(band, max(cellAhead, 0.0)) : spectrum(band);
      spec = spec * spec;

      // Soft, smooth cover luma modulation (zero dark blotches or banding).
      vec2 pane = mix(inCell, 1.0 - inCell, vec2(mod(col + face, 2.0), mod(float(row), 2.0)));
      vec2 cp = pane * 0.90 + 0.05;
      vec3 cov = 0.2 * (cover(cp) + cover(cp + vec2(0.06, 0.02)) + cover(cp - vec2(0.06, 0.02)) + cover(cp + vec2(-0.02, 0.06)) + cover(cp + vec2(0.02, -0.06)));
      cov = mix(cov, vec3(0.45), fine);
      float lum = dot(cov, vec3(0.3, 0.55, 0.15));
      float paneIdx = col * 5.0 + float(mod(row, 12.0)) * 7.0 + face * 3.0 + uSection * 5.0;
      vec3 glass = navePaneHue(paneIdx);

      float dg = abs(fract(float(hitB) + 0.5) - 0.5);
      float spill = exp(-dg * 5.5);
      float lit = smoothstep(0.28, 0.85, e);
      level = 0.16 + 0.16 * max(lit, 0.55 * naveCalm()) + (0.34 + 0.50 * e) * spec + (0.10 + 0.16 * lit) * spill;
      // A build closes in: the walls darken toward the landing, only the
      // gates and the core blazing, so the burst has somewhere to go.
      level *= 1.0 - 0.45 * smoothstep(0.2, 1.0, uCueBuild) * naveBuilding();
      level *= mix(0.68, 1.12, naveProgramme(row, face, up));

      // Snare side wall flush.
      float side = (1.0 - smoothstep(0.18, 0.30, abs(up - 0.5))) * snareNow * mix(0.35, 1.0, max(lit, naveCalm())) * (1.0 - smoothstep(1.2 * R, 2.2 * R, float(hitB - cam) * spacing));
      level = min(level, 0.88) * mix(1.0, 0.03, hold);

      vec3 paneCol = naveJewelPane(glass, level, lum, inCell);
      float leadMask = mix(smoothstep(0.024, 0.068, min(edge.x, edge.y * 1.5)), 0.88, fine);
      color = paneCol * leadMask + naveLeading(edge, fine, glass);
      color = mix(color, naveFlare(glass * 1.15, 0.28) * max(leadMask, 0.4), side * 0.72);

      // 3D corner architectural ribs: bass swells rib thickness & depth shadow!
      float ribTight = mix(30.0, 4.5, clamp(uBass * uBass * 1.2 + 0.2 * uCueBuild, 0.0, 1.0));
      float rib = exp(-corner * ribTight);
      float ribCore = exp(-corner * ribTight * 2.6);
      vec3 ribHue = vec3(0.7);
      color = mix(color, uColorDeep * 0.45, rib * 0.45);
      // Bass lights the ribs white-hot, thick at a full bass: its own tier,
      // apart from the kick gate's cover hue.
      float bassGlow = smoothstep(0.35, 0.95, uBass);
      color += naveFlare(ribHue, 0.45 * ribCore) * ribCore * (0.32 + 0.55 * e) * (1.0 - hold);
      // Black-edged so it reads on white glass too.
      vec2 bRib = naveBassRib(corner) * (1.0 - hold);
      color = mix(color, uColorDeep, bRib.x * 0.9);
      color = mix(color, vec3(1.7), bRib.y);

      // Crisp 4-point diamond hat sconces mounted along the ribs before each gate.
      highp float ring = floor(hitB + 0.6);
      float faceW = 2.0 * float(R) * tan(PI / n);
      vec2 lampAt = vec2(float(hitB - (ring - 0.12)) * spacing, (fract(local * 4.0) - 0.5) * faceW * 0.25);
      float lampR = 0.07 * float(R);
      float spark = naveHatSpark(lampAt, lampR);
      // A hat strikes every ring's sconces at once, fading down the hall.
      float ringsOut = max(float(ring - floor(cam + 0.6 + max(1.0, 1.1 * R / spacing))), 0.0);
      float hatSoon = sc > 0.5 ? naveScore(SCORE_HAT, max(naveAhead(ring - 0.5), 0.0)) : 0.0;
      float hatNow = smoothstep(0.18, 0.55, uHat) * mix(0.4, 1.0, max(lit, naveCalm())) * exp(-0.3 * ringsOut);
      float hatAmt = max(hatNow, 0.45 * smoothstep(0.22, 0.65, hatSoon));
      // A hat lights the sconces and runs white through the glass's leading
      // in the nearest rings: a crisp grid flash that reads on any glass.
      // Thin lines, and not on the ring at the screen's edge, where the
      // leading is so near that a flash there was a white wash.
      float hatLead = 1.0 - smoothstep(0.02, 0.04, min(edge.x, edge.y * 1.5));
      color = mix(color, vec3(1.7), hatLead * hatAmt * step(0.5, ringsOut) * (1.0 - hold));
      color += vec3(3.0) * spark * hatAmt * step(0.5, ringsOut) * (1.0 - hold);

      // Kick shockwave racing forward down the leading lines & ribs.
      highp float front = floor(uBeats) + fract(uBeats) * 10.0;
      float wave = max(uHit, uKick) * exp(-abs(float(hitB - front)) * 1.5) * (1.0 - hold) * mix(0.35, 1.0, lit);
      color += naveFlare(uColorA, 0.4) * wave * ((1.0 - leadMask) * 0.75 + rib * 0.95);

      // Chord change light sweep along the upper vault.
      highp float roll = uBeats + 12.0 * uChordChange;
      color += naveFlare(uColorD, 0.35) * 0.85 * uChordChange * exp(-abs(float(hitB - roll)) * 1.2) * smoothstep(0.4, 0.9, up);
    } else if (hitKind > 2.8) {
      // 3D SNARE CLERESTORY FIN: beveled crystal wing with blazing inner edge.
      float d = frameDepth;
      highp float ys = slope.y * hitZ / R;
      vec2 pane = vec2(d * 2.0, ys * 2.4 + 0.5);
      vec2 inPane = fract(pane);
      vec2 pe = min(inPane, 1.0 - inPane);
      float lead = smoothstep(0.04, 0.1, min(pe.x, pe.y));
      vec3 cov = cover(inPane * 0.9 + 0.05);
      float lum = dot(cov, vec3(0.3, 0.55, 0.15));
      vec3 glass = navePaneHue(floor(pane.y) * 5.0 + 2.0 + uSection * 5.0);
      level = (0.48 + 0.42 * max(hit.snare, panelFlash));
      color = naveJewelPane(glass, level, lum, inPane) * lead + uColorDeep * 0.35 * (1.0 - lead);
      color += naveFlare(uColorD, 0.65) * smoothstep(0.10, 0.0, d) * (0.65 + 0.75 * max(hit.snare, panelFlash));
      color = mix(color, naveFlare(glass, 0.42) * (0.8 + 0.2 * lead), panelFlash * 0.65);
    } else if (hitKind > 2.2) {
      // 3D GATE INNER BORE SOFFIT: extruded architectural depth inside each arch!
      float t = boreDepth; // 0 = front glowing lip, 1 = rear recess
      vec3 gateHue = gateKick > 0.35 ? uColorA : vec3(0.6);
      vec3 boreGlow = naveFlare(gateHue, 1.0 - smoothstep(0.0, 0.55, t));
      vec3 boreShadow = naveShadowOf(gateHue);
      float lipHot = exp(-t * 6.5) * (0.65 + 0.85 * gateKick + 0.8 * hit.landing);
      float ribGroove = 0.82 + 0.18 * cos(t * PI * 4.0) + 0.25 * exp(-corner * 24.0);
      color = mix(boreGlow, boreShadow, smoothstep(0.25, 1.0, t)) * ribGroove * (0.65 + 0.55 * gateKick);
      color += naveFlare(gateHue, 0.72) * lipHot;
    } else {
      // 3D GATE FRONT FACE: Sculpted bevelled portal frame (never flat plastic!).
      float d = frameDepth;
      float onScreen = d * hit.thick * R * NAVE_FOCAL / max(float(hitZ), 0.05);
      float rim = exp(-onScreen * 75.0);
      // A crisp black edge, not a soft dark ramp (that read as a brown halo).
      float bevelOuter = smoothstep(0.9, 0.93, d);
      float channel = smoothstep(0.08, 0.0, abs(d - 0.48));
      float stud = smoothstep(0.24, 0.0, length(vec2(fract(local * 4.0) - 0.5, (d - 0.66) * 2.5)));
      float cornerLine = exp(-corner * 26.0);

      // Gates between kicks are steel: the cover's hue is the kick's accent.
      vec3 paneHue = mod(seg, 3.0) < 1.0 ? navePaneHue(float(mod(seg, 12.0)) * 7.0 + face * 3.0 + uSection * 5.0 + 1.0) : vec3(0.6);
      // Kick gates contrast crisply using uColorA + uColorD + uColorHot (zero opposite fake hue!).
      vec3 kickContrast = mix(uColorA, uColorD, 0.28 * channel + 0.45 * bevelOuter);
      vec3 frameHue = gateKick > 0.35 ? kickContrast : paneHue;
      vec3 frameShade = naveShadowOf(frameHue);

      float bodyLit = (0.42 + 0.52 * gateKick + 0.28 * hit.landing + 0.24 * uCueBuild * naveBuilding()) * (1.0 - 0.42 * bevelOuter);
      vec2 gc = vec2(fract(local * 3.0), fract(d * 2.0));
      color = mix(frameShade, frameHue * (0.92 + 0.12 * (1.0 - d)), clamp(bodyLit, 0.0, 1.0));
      // Glowing recessed bevel channel + corner ribs + studs.
      color += naveFlare(frameHue, 0.55) * (channel * (0.35 + 0.65 * gateKick) + stud * 0.45 * max(gateKick, 0.25) + cornerLine * 0.25);
      // Blazing inner core rim & landing stained-glass inlay.
      if (hit.landing > 0.5) {
        color = naveJewelPane(paneHue, 0.85 + 0.35 * (1.0 - d), 0.85, gc);
      }
      color += naveFlare(uColorA, 0.55 + 0.35 * gateKick) * rim * min(gateLight, 2.5) * 0.85;
      // Gold or not, every gate is brushed metal: fine rings round it.
      color *= 0.62 + 0.55 * (0.5 + 0.5 * sin(d * 90.0 + sin(local * 9.0) * 1.5));
      // The bass ribs run on across the gate's corners, so a gate in front
      // of the walls doesn't hide them.
      vec2 gRib = naveBassRib(corner);
      color = mix(color, uColorDeep, gRib.x * 0.9);
      color = mix(color, vec3(1.7), gRib.y);
      color = naveFlare(color, exp(-onScreen * 360.0) * smoothstep(0.25, 0.72, gateKick));
    }

    // Distance atmospheric fog & clean luminous volumetric core (zero concentric moire).
    float fog = exp(-float(hitZ) * 0.048);
    vec3 haze = mix(uColorDeep, uColorC, 0.38) * (0.42 + 0.48 * e) * (1.0 - 0.55 * uCueBuild * naveBuilding());
    color = mix(haze, color, fog);
    color += air;

    // Luminous central volumetric core: merges far perspective cleanly.
    float endR = length(p);
    vec3 endHue = mix(mix(uColorA, uColorD, 0.35), vec3(1.0), 0.75 * naveSky());
    float coreGlow = exp(-endR * mix(16.0, 10.5, uCueBuild * naveBuilding())) * (0.34 + 0.42 * e + 0.45 * uCueBuild * naveBuilding() + 0.32 * max(uHit, uKick));
    // Subtle axial rib rays converging into the core (no concentric rings!).
    float coreRays = 0.5 + 0.5 * cos(a * mix(nBase, nAlt, shape));
    color += naveFlare(endHue, 0.45) * coreGlow * (0.75 + 0.35 * coreRays);
  }

  // Smooth radial speed streaks from vanishing point (scaled cleanly with uDt).
  highp vec2 vpUv = (NAVE_VP * uRes.y + 0.5 * uRes) / uRes;
  float zoom = 0.986 - 0.018 * e - 0.01 * uHit;
  vec3 prev = texture(uPrev, vpUv + (uv - vpUv) * zoom).rgb;
  float keep = (0.28 - 0.08 * e) * (1.0 - 0.55 * smoothstep(0.0, 0.4, open));
  // The trail is the last frame's light without its colour, and shorter:
  // a coloured trail of a gold gate was a brown halo.
  color = max(color, vec3(dot(prev, vec3(0.2126, 0.7152, 0.0722))) * keep * 0.6 * pow(0.92, uDt * 60.0));
  color = mix(color, texture(uPrev, uv).rgb, uStop);
  fragColor = vec4(naveCoverOnly(color), 1.0);
}
#else
// LIVE FALLBACK (Mali-G52 / WebGL2): single analytic hit + Gothic Cathedral
// landing + crisp cover-faithful palette + zero concentric ring moire.
void main() {
  NaveFrame f = naveFrame();
  float e = f.e;
  float sc = hasScore();
  float snareNow = naveSnareNow() * (1.0 - f.hold);
  float open = f.open;
  float hold = f.hold;
  highp float cam = f.cam;
  float R = f.R;
  float spacing = f.spacing;
  highp vec2 p = rot(f.bank) * (centered() - NAVE_VP) * naveZoom(e);

  vec3 color;
  if (open > 0.35) {
    color = naveCathedral(p, e, snareNow, open, cam, spacing, sc, f.bank);
  } else {
    highp float s = max(length(p), 1e-3) / NAVE_FOCAL;
    float a = atan(p.y, p.x) + float(f.twist);
    float nBase;
    float nAlt;
    naveShapes(open, nBase, nAlt);
    float n = naveSnap(snareNow, e) > 0.5 ? nAlt : nBase;
    float segA = TAU / n;
    float l = mod(a + PI * 0.5 + 0.5 * segA, segA);
    float local = l / segA;
    float q = cos(l - 0.5 * segA);
    highp float z = R / (s * q);
    highp float hb = cam + z / spacing;
    float up = abs(mod(a + PI * 1.5, TAU) - PI) / PI;
    float corner = 1.0 - abs(local - 0.5) * 2.0;
    float face = floor(mod(a + PI * 0.5 + 0.5 * segA, TAU) / segA);

    // Gates painted cleanly with distance fade past ~6 gates (zero moire).
    float d = min(naveDensity(hb), 4.0);
    highp float gb = floor(hb * d + 0.5) / d;
    float gd = abs(float(hb - gb)) * spacing;
    highp float gAhead = naveAhead(gb);
    float onBeat = 1.0 - step(0.01, abs(fract(float(gb) + 0.5) - 0.5));
    float kick = sc > 0.5 ? smoothstep(0.16, 0.60, max(naveScore(SCORE_KICK, gAhead - 0.05), naveScore(SCORE_KICK, gAhead + 0.04))) : onBeat * 0.65;
    float nearCam = float(gb - cam);
    float isNearGate = smoothstep(0.08, 0.25, nearCam) * (1.0 - smoothstep(1.05, 1.45, nearCam));
    kick = max(kick * mix(0.6, 1.0, onBeat), smoothstep(0.32, 0.62, max(uKick, uHit)) * isNearGate * mix(0.4, 1.0, onBeat));

    float distFade = 1.0 - smoothstep(3.8 * R, 6.8 * R, float(z));
    float gw = (onBeat * 0.04 + (0.07 + 0.11 * max(e, 0.45)) * kick + step(2.5, d) * 0.015) * distFade;
    float crowd = 1.0 - smoothstep(0.22, 0.45, fwidth(float(hb) * d));
    gw *= crowd;
    float gate = smoothstep(gw + 0.02, gw, gd) * step(0.002, gw);
    float rim = exp(-abs(gd - gw) * 38.0) * step(0.002, gw);
    float gLight = 0.35 + 1.8 * kick;
    float landing = naveBuilding() * (1.0 - step(0.5 / d, abs(float(gb - uBeats - naveCueBeats()))));
    gw = mix(gw, 0.35 * distFade, landing);
    gate = mix(gate, smoothstep(gw + 0.02, gw, gd) * distFade, landing);
    rim = mix(rim, exp(-abs(gd - gw) * 20.0) * distFade, landing);

    // Wall stained glass panes.
    highp float rowF = hb * 2.0;
    highp float row = floor(rowF);
    vec2 inCell = vec2(fract(local * 3.0), fract(float(rowF)));
    vec2 edge = min(inCell, 1.0 - inCell);
    float fine = smoothstep(0.12, 0.35, fwidth(float(rowF)));
    float leadMask = mix(smoothstep(0.025, 0.07, min(edge.x, edge.y * 1.5)), 0.85, fine);
    highp float wAhead = naveAhead(hb);
    float spec = sc > 0.5 && wAhead < 5.85 ? futureSpectrum(up, max(wAhead, 0.0)) : spectrum(up);
    spec *= spec;
    vec3 cov = mix(cover(inCell * 0.90 + 0.05), vec3(0.45), fine);
    float lum = dot(cov, vec3(0.3, 0.55, 0.15));
    vec3 glass = navePaneHue(floor(local * 3.0) * 5.0 + float(mod(row, 12.0)) * 7.0 + face * 3.0 + uSection * 5.0);
    float lit = smoothstep(0.28, 0.85, e);
    float level = (0.16 + 0.16 * max(lit, 0.55 * naveCalm()) + (0.34 + 0.50 * e) * spec) * mix(0.68, 1.12, naveProgramme(row, face, up));
    level *= 1.0 - 0.45 * smoothstep(0.2, 1.0, uCueBuild) * naveBuilding();
    level = min(level, 0.88) * mix(1.0, 0.03, hold);

    color = naveJewelPane(glass, level, lum, inCell) * leadMask + naveLeading(edge, fine, glass);
    float ribTight = mix(26.0, 6.0, clamp(uBass * uBass * 1.2 + 0.2 * uCueBuild, 0.0, 1.0));
    float rib = exp(-corner * ribTight);
    color = mix(color, uColorDeep * 0.45, rib * 0.42);
    color += vec3(0.75) * rib * (0.28 + 0.5 * e);
    float bassGlowL = smoothstep(0.35, 0.95, uBass);
    vec2 bRib = naveBassRib(corner);
    color = mix(color, uColorDeep, bRib.x * 0.9);
    color = mix(color, vec3(1.7), bRib.y);

    float side = (1.0 - smoothstep(0.18, 0.30, abs(up - 0.5))) * snareNow * mix(0.35, 1.0, max(lit, naveCalm())) * (1.0 - smoothstep(1.2 * R, 2.2 * R, float(hb - cam) * spacing));
    color = mix(color, naveFlare(glass * 1.15, 0.3) * max(leadMask, 0.4), side * 0.72);

    highp float ringB = floor(cam + 0.6 + max(1.0, 1.1 * R / spacing)) - 0.12;
    vec2 lampAt = vec2(float(hb - ringB) * spacing, (fract(local * 4.0) - 0.5) * 0.5 * R * tan(PI / n));
    float spark = naveHatSpark(lampAt, 0.06 * R) * smoothstep(0.18, 0.55, uHat) * mix(0.4, 1.0, max(lit, naveCalm()));
    color += vec3(2.4) * spark;
    color = mix(color, vec3(1.5), (1.0 - leadMask) * smoothstep(0.18, 0.55, uHat) * exp(-0.3 * max(float(hb - ringB), 0.0)));

    highp float front = floor(uBeats) + fract(uBeats) * 10.0;
    float wave = max(uHit, uKick) * exp(-abs(float(hb - front)) * 1.5) * mix(0.35, 1.0, lit);
    color += naveFlare(uColorA, 0.4) * wave * ((1.0 - leadMask) * 0.7 + rib * 0.9);

    vec3 gateHue = kick > 0.35 ? uColorA : uColorD;
    vec3 gateBody = mix(naveShadowOf(gateHue), gateHue, clamp(0.45 + 0.5 * kick, 0.0, 1.0)) + naveFlare(gateHue, 0.7) * rim * gLight * 0.7;
    color = mix(color, gateBody, gate);

    float fog = exp(-float(z) * 0.048);
    color = mix(mix(uColorDeep, uColorC, 0.38) * (0.42 + 0.48 * e) * (1.0 - 0.55 * uCueBuild * naveBuilding()), color, fog);
    vec3 endHue = mix(mix(uColorA, uColorD, 0.35), vec3(1.0), 0.75 * naveSky());
    float coreGlow = exp(-length(p) * mix(16.0, 10.5, uCueBuild * naveBuilding())) * (0.34 + 0.42 * e + 0.45 * uCueBuild * naveBuilding() + 0.32 * max(uHit, uKick));
    color += naveFlare(endHue, 0.45) * coreGlow;
  }

  highp vec2 vpUv = (NAVE_VP * uRes.y + 0.5 * uRes) / uRes;
  highp vec2 back = vpUv + (vUv - vpUv) * (0.986 - 0.018 * e - 0.01 * uHit);
  vec3 prev = texture(uPrev, mix(back, vUv, uStop)).rgb;
  color = max(color, vec3(dot(prev, vec3(0.2126, 0.7152, 0.0722))) * (0.28 - 0.08 * e) * 0.6);
  color = mix(color, prev, uStop);
  fragColor = vec4(naveCoverOnly(color), 1.0);
}
#endif
#endif
