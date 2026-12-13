// NAVE: flying head-on down an endless hall of light whose architecture is
// the music about to play. You pass through one gate on every beat; what
// stands ahead is the next six seconds of the song's score: a coming kick
// is a heavy, studded, white-edged gate, a coming snare a pair of stained
// glass panels swinging out from the side walls, hats glow as rings of
// lamps on the ribs, and the walls are the spectrum still to come, band by
// band from the floor (bass) to the vault (treble), in panes that each
// hold the cover, lit like stained glass. The melody is a thin bright line
// low in the left of the picture, its height the tune's pitch, the note
// sung now at the left edge (`nave.vert`).
//
// What is heard now hits the nearest stretch: on the snare its side panes
// flash white-hot in their own colour (and in loud parts the hall's
// cross-section snaps to another shape); on a hat the nearest ring of
// lamps pops, dark without one. The kick punches the camera through its
// gate and sends a light racing down the leading; in loud parts the hall
// snaps half a face round on every beat; the view banks with the melody; a
// chord change rolls a light down the vault toward you. Calm parts glide
// slowly through a wide, breathing hall. A build narrows the hall and
// packs the gates two, then four, then eight a beat, lit and many-hued
// under the engine's iris to the end. The landing blows the panes out
// (`nave_panes.vert`) onto a cathedral of pointed lancets and rose windows
// cut from the cover, held for two bars before a new hall closes back in;
// a calm song folds open slowly instead, with no panes flying. A stop
// freezes the flight.
//
// A film traces every gate in turn (real frames in front of the walls,
// light hanging in each opening, the cathedral through the broken walls);
// the TV (its own `main` at the end) draws the same hall from one hit on
// the walls, with the gates painted on them as rings, at most four a beat.

const highp vec2 NAVE_VP = vec2(0.13, 0.02);
const float NAVE_FOCAL = 0.62;
// World units a beat, along the hall (the hall's half width is about 1).
const float NAVE_SPACING = 1.15;
// The cathedral's half width, and how far ahead its rose window stands.
const float NAVE_CATHEDRAL = 13.0;
const float NAVE_ROSE_Z = 24.0;

float naveHash(float x) {
  return fract(sin(x * 78.233 + 1.7) * 43758.5453);
}

// One pane's glass: a deep, luminous colour of its own from the cover's
// four hues (each also leaning a little either way round the wheel), one
// of them leading each section and the set turning every four bars;
// neighbours, a pane apart in index, never match. The cover only lights
// and shades it, never colours it.
vec3 naveVivid(vec3 c);

vec3 navePaneHue(highp float idx) {
  float i = float(mod(floor(idx) + floor(uBeats / 16.0) * 5.0, 12.0));
  float k = mod(i, 4.0);
  float lead = floor(naveHash(uSection * 1.37 + 0.5) * 4.0);
  k = naveHash(idx * 0.618 + 0.2) < 0.15 ? lead : k;
  return naveVivid(hueTurn(uPalette[int(k)], (floor(i / 4.0) - 1.0) * 0.07));
}

// Saturation pushed to 0.88 or more, at full value.
vec3 naveVivid(vec3 c) {
  c = max(c, 0.0);
  float hi = peakOf3(c);
  float lo = min(c.r, min(c.g, c.b));
  float sat = (hi - lo) / max(hi, 1e-3);
  c = max(hi - (hi - c) * clamp(0.88 / max(sat, 0.05), 1.0, 4.0), 0.0);
  return c * (0.95 / max(peakOf3(c), 0.02));
}

// Glass lit to `level` with the cover's light and shade `lum` in it:
// one flat colour, brighter or darker, a hot core when blazing.
vec3 navePane(vec3 glass, float level, float lum) {
  float b = (0.5 + 0.62 * level) * (0.55 + 0.45 * lum);
  // A dim yellow or orange is olive or brown: those stay near full.
  float warm = smoothstep(0.25, 0.7, min(glass.r, glass.g) - glass.b);
  vec3 c = glass * mix(b, max(b, 0.85), warm);
  return mix(c, mix(glass, uColorHot, 0.5), 0.6 * smoothstep(0.7, 1.0, level));
}

// This bar's programme for the walls: which panes the bar lights (all;
// alternate rings beat by beat; a chase round the faces; vault against
// floor), so bar 20 is not bar 40.
float naveProgramme(highp float row, float face, float up) {
  highp float bar = floor(uBeats / 4.0);
  float mode = floor(naveHash(float(mod(bar, 128.0)) + uSection * 3.3) * 4.0);
  float beat = float(mod(floor(uBeats), 4.0));
  float on = 1.0;
  if (mode > 2.5) on = step(0.5, abs(step(0.5, up) - mod(beat, 2.0)));
  else if (mode > 1.5) on = 1.0 - step(0.5, abs(float(mod(face - beat * 2.0, 4.0)) - 0.0));
  else if (mode > 0.5) on = step(0.5, abs(float(mod(row, 2.0)) - mod(beat, 2.0)));
  return on;
}

float naveSlow() {
  return smoothstep(0.6, 0.76, uBeatSeconds);
}

// Slow and quiet: a slow tempo alone (hip-hop at 85) is not a ballad.
float naveSlowQuiet() {
  return naveSlow() * (1.0 - smoothstep(0.55, 0.85, uIntensity));
}

float naveEnergy() {
  float e = uIntensity + 0.3 * (uEnergy - 0.5) + 0.3 * uCueClimax;
  e -= 0.3 * naveSlowQuiet();
  return clamp(e, 0.0, 1.0);
}

// How much the song is a ballad: slow, or calm in this section (the
// analysis' drums can't tell: a strummed guitar reads as drums).
float naveCalm() {
  return clamp(max(naveSlowQuiet(), 1.0 - smoothstep(0.3, 0.6, uIntensity)), 0.0, 1.0);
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

// 1 from the landing, the hall blown open, for two bars; it closes back
// over the next. A calm song folds open over a few beats instead.
float naveOpen() {
  float lb = float(naveLandBeats());
  float unfold = smoothstep(0.0, mix(0.25, 3.0, naveCalm()), lb + 0.05);
  return clamp(uCueLanded * 1.3, 0.0, 1.0) * unfold * (1.0 - smoothstep(8.0, 12.0, lb));
}

// Was the build's dark last beat; the engine's iris does that now.
float naveHold() {
  // The engine closes an iris over a build's last beat, so the hall no
  // longer holds its breath: it stays lit and wound up under it.
  return 0.0;
}

// Each part of the song turns the palette its own way, the same each
// time it comes back.
float naveSectionHue() {
  return floor(fract(sin((uSection + 3.7) * 78.233) * 43758.5453) * 4.0) * 0.25;
}

// The camera's place along the hall in beats: through gate n on beat n,
// punched forward just after it.
highp float naveCamera(float e) {
  highp float n = floor(uBeats);
  float f = fract(uBeats);
  float punch = 0.8 * smoothstep(0.5, 0.95, e) * (1.0 - naveCalm());
  float g = 1.0 - f;
  float eased = 1.0 - g * g * g;
  // Most of a beat short of the gate heard now, on the beat or off it
  // (hip-hop kicks push and drag), so a kick's frame stands right around
  // the picture as it is heard; the surge after each beat stays small so
  // that holds all through the beat.
  return n + f + 0.3 * punch * (eased - f) - 0.7;
}

// The hall's half width: wide and breathing when calm, narrowing through
// a build, blown open by a landing.
float naveRadius(float e, float open) {
  float r = 1.0 + 0.4 * (1.0 - e);
  r *= 1.0 + 0.05 * sin(float(mod(uTime, 100.0)) * 0.9) * (1.0 - e) + 0.06 * uBass;
  r *= 1.0 - 0.5 * smoothstep(0.0, 1.0, uCueBuild) * naveBuilding();
  float lb = float(naveLandBeats());
  r *= 1.0 + 0.25 * smoothstep(0.0, 24.0, lb) * step(lb, 64.0) * uCueLanded;
  r *= mix(1.0, 2.6, open);
  return r;
}

// Gates a beat at beat position b: more as a build nears its landing.
float naveDensity(highp float b) {
  if (naveBuilding() < 0.5) return 2.0;
  highp float left = naveCueBeats() - (b - uBeats);
  if (left < -0.01) return 2.0;
  if (left < 4.0) return 8.0;
  if (left < 8.0) return 4.0;
  return 2.0;
}

// The next gate after beat position b.
highp float naveNextGate(highp float b) {
  float d = naveDensity(b + 0.001);
  return (floor(b * d + 0.001) + 1.0) / d;
}

// Seconds from now until beat position b.
highp float naveAhead(highp float b) {
  return (b - uBeats) * naveBeatSeconds();
}

// The score's column around `ahead`, 0 beyond what it holds; without a
// score, a steady kick on every beat.
float naveScore(float column, highp float ahead) {
  if (ahead > 5.85) return 0.0;
  return score(column, ahead + 0.03);
}

// Stained glass: the palette's hue where the cover is drab, the cover's
// own colour, pushed vivid, where it has one.
vec3 naveGlass(vec3 hue, vec3 cov, float amount) {
  float chroma = peakOf3(cov) - min(cov.r, min(cov.g, cov.b));
  vec3 c = mixVivid(hue, saturate3(cov, 2.5) + 0.02, amount * uHasCover * smoothstep(0.06, 0.3, chroma));
  // Never drab: saturation pushed to at least 0.85 (but never by more
  // than three times, which would band a smooth grey into contours), and
  // at full value, so a dim yellow is gold, not olive; how lit it is is
  // naveLight's.
  float hi = peakOf3(c);
  float lo = min(c.r, min(c.g, c.b));
  float sat = (hi - lo) / max(hi, 1e-3);
  c = max(hi - (hi - c) * clamp(0.85 / max(sat, 0.05), 1.0, 3.0), 0.0);
  return c * (0.95 / max(peakOf3(c), 0.02));
}

// Glass lit to `x` (0 to 1) in `hue`: dim glass sinks into the deep
// violet and wine shadow, never a dark shade of its own hue (a dim yellow
// would be olive); lit glass is the full hue, the brightest a hot core.
vec3 naveLight(float x, vec3 hue) {
  vec3 shade = uColorDeep * mix(0.5, 1.0, smoothstep(0.0, 0.3, x));
  vec3 c = mix(shade, hue * (0.7 + 0.4 * x), smoothstep(0.12, 0.34, x));
  return mix(c, mix(hue, uColorHot, 0.55), smoothstep(0.8, 1.0, x));
}

// The snare heard now, held for a sixth of a beat: what flashes the
// nearest side panes and snaps the cross-section.
float naveSnareNow() {
  float calm = naveCalm();
  return smoothstep(mix(0.3, 0.15, calm), mix(0.55, 0.35, calm), uSnare);
}

// The snare's snap of the cross-section: only where the song is loud,
// so a verse keeps its shape and the drop moves the most.
float naveSnap(float snareNow, float e) {
  return step(0.5, snareNow) * step(0.66, e);
}

// The kick pushes the view in by a twelfth.
float naveZoom(float e) {
  return 1.0 - 0.08 * uHit * smoothstep(0.4, 0.8, e) * (1.0 - naveCalm());
}

// How a polygon of n sides (apothem 1) reaches toward angle a: a point at
// distance d that way is d * naveQ inside its own metric.
float naveQ(float a, float n, float turn) {
  float seg = TAU / n;
  float l = mod(a - turn, seg) - 0.5 * seg;
  return cos(l);
}

// World units a beat along the hall now (closer in a build).
float naveSpacing(float e) {
  // Calm: a slow glide past close gates; loud: racing past far ones.
  float speed = mix(0.34, 1.5, smoothstep(0.58, 0.95, e));
  return NAVE_SPACING * speed * (1.0 - 0.25 * uCueBuild * naveBuilding());
}

// How far the view is turned: banking with the melody, swaying slowly.
float naveBank() {
  // Every four bars the route leans another way, easing over a beat.
  highp float ph = floor(uBeats / 16.0);
  float was = naveHash(float(mod(ph - 1.0, 64.0)) + uSection * 7.1) * 2.0 - 1.0;
  float now = naveHash(float(mod(ph, 64.0)) + uSection * 7.1) * 2.0 - 1.0;
  float lean = 0.16 * mix(was, now, smoothstep(0.0, 1.0, float(uBeats - ph * 16.0)));
  return lean + 0.22 * (uMelody - 0.5) * uLead + 0.05 * sin(float(mod(uBeats, 64.0)) * PI / 8.0 + uSeed * 6.0);
}

// How far the hall's cross-section is turned: in loud parts it snaps half
// a face round on every beat, so the walls lurch with the kick.
highp float naveTwist(float e, float open) {
  float drive = smoothstep(0.62, 0.9, e) * (1.0 - open);
  return float(mod(beatSteps(), 16.0)) * PI * 0.125 * drive;
}

// What every pixel and vertex needs of this frame, worked out once.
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

// Where a point in the hall (x, y across, z ahead of the camera, in world
// units) lands on the screen, in centered coordinates.
vec2 naveProject(highp vec3 w, float bank) {
  return NAVE_VP + rot(-bank) * (w.xy * NAVE_FOCAL / w.z) / naveZoom(naveEnergy());
}

// One gate of the hall, at beat position b.
struct NaveGate {
  // The kick and snare heard there, 0 to 1.
  float kick;
  float snare;
  // How far its frame reaches in from the walls, and how bright.
  float thick;
  float light;
  // 1 on the gate a build lands on.
  float landing;
};

NaveGate naveGate(highp float b, float e, float drums, float sc, float hold) {
  NaveGate g;
  highp float ahead = naveAhead(b);
  float onBeat = 1.0 - step(0.01, abs(fract(float(b) + 0.5) - 0.5));
  float kick;
  if (sc > 0.5) {
    // Wide enough to catch a kick a little off the gate's beat (hip-hop
    // kicks push and drag).
    kick = max(max(naveScore(SCORE_KICK, ahead - 0.06), naveScore(SCORE_KICK, ahead + 0.03)), naveScore(SCORE_KICK, ahead + 0.1));
    g.snare = smoothstep(0.25, 0.55, naveScore(SCORE_SNARE, ahead - 0.03)) * drums;
  } else {
    kick = onBeat * 0.6;
    g.snare = 0.0;
  }
  g.kick = smoothstep(0.15, 0.7, kick) * mix(0.85, 1.0, onBeat);
  // The kick heard now, at the gate of this moment, whatever the score.
  g.kick = max(g.kick, smoothstep(0.3, 0.8, uHit) * (1.0 - step(0.3, abs(float(b - uBeats)))));
  float bar = onBeat * step(mod(floor(float(b) + 0.5), 4.0), 0.5);
  g.thick = onBeat * (0.035 + 0.05 * bar) + (0.12 + 0.28 * e) * g.kick * mix(0.6, 1.0, drums);
  highp float landB = uBeats + naveCueBeats();
  g.landing = naveBuilding() * (1.0 - step(0.5 / naveDensity(b), abs(float(b - landB)))) * step(-0.05, float(naveCueBeats()));
  // A build packs the gates in: every grid line near its landing stands.
  float tight = step(2.5, naveDensity(b));
  g.thick += tight * (0.03 + 0.03 * uCueBuild);
  g.thick = mix(g.thick, 0.6, g.landing);
  g.light = 0.3 + 0.35 * bar + 1.8 * g.kick * smoothstep(0.3, 0.9, e);
  g.light *= mix(1.0, 0.03, hold * (1.0 - g.landing));
  g.light += 2.0 * g.landing;
  return g;
}

// The hall's two cross-sections (sides): its own, and the one a snare
// snaps it to. Calm parts are rounder.
void naveShapes(float open, out float nBase, out float nAlt) {
  float pick = floor(mod(uSeed * 7.0 + uSection, 3.0));
  nBase = uIntensity > 0.5 ? (pick < 1.0 ? 4.0 : (pick < 2.0 ? 6.0 : 8.0)) : (pick < 1.5 ? 8.0 : 12.0);
  nAlt = nBase == 4.0 ? 6.0 : (nBase == 6.0 ? 4.0 : (nBase == 8.0 ? 4.0 : 6.0));
  if (open > 0.05) {
    nBase = 8.0;
    nAlt = 16.0;
  }
}

#ifndef LAYER
#ifdef FILM
void main() {
  highp vec2 uv = vUv;
  NaveFrame f = naveFrame();
  float e = f.e;
  float sc = hasScore();
  float drums = sc * (1.0 - 0.7 * naveCalm());
  float open = f.open;
  float hold = f.hold;
  highp float cam = f.cam;
  float R = f.R;
  float spacing = f.spacing;
  // Nothing flashes in a build's held breath.
  float snareNow = naveSnareNow() * (1.0 - f.hold);

  // The view: vanishing point right of middle, banking with the melody.
  highp vec2 p = centered() - NAVE_VP;
  p = rot(f.bank) * p * naveZoom(e);
  highp float s = max(length(p), 1e-4) / NAVE_FOCAL;
  float a = atan(p.y, p.x) + float(f.twist);

  float nBase;
  float nAlt;
  naveShapes(open, nBase, nAlt);
  // Each turned to stand on a flat floor.
  float turnBase = -PI * 0.5 - PI / nBase;
  float turnAlt = -PI * 0.5 - PI / nAlt;
  float qBase = naveQ(a, nBase, turnBase);
  float qAlt = naveQ(a, nAlt, turnAlt);

  // Walk the gates from the camera out: every half beat (closer in a
  // build), though most half beats stand empty.
  highp float b = naveNextGate(cam + 0.02);
  // The cross-section: the hall's own, snapped to the other on a snare.
  float shape = naveSnap(snareNow, e);
  float panelFlash = 0.0;
  // Horizontal and vertical reach of the ray, per unit of depth.
  highp vec2 slope = abs(p) / NAVE_FOCAL;
  vec3 air = vec3(0.0);
  float hitKind = 0.0; // 0 none, 1 wall, 2 gate, 3 a snare's panel
  highp float hitZ = 0.0;
  highp float hitB = 0.0;
  float hitShape = shape;
  float frameDepth = 0.0;
  NaveGate hit;
  hit.kick = 0.0;
  hit.snare = 0.0;
  hit.thick = 0.0;
  hit.light = 0.0;
  hit.landing = 0.0;
  const int GATES = 64;
  for (int i = 0; i < GATES; i++) {
    highp float z = (b - cam) * spacing;
    float qSeg = mix(qBase, qAlt, shape);
    highp float zWall = R / (s * qSeg);
    // Past the fog, the hall goes on without its gates.
    if (zWall < z || z > 34.0) {
      hitKind = 1.0;
      hitZ = zWall;
      hitB = cam + zWall / spacing;
      hitShape = shape;
      break;
    }
    NaveGate g = naveGate(b, e, drums, sc, hold);
    highp float m = s * z * qSeg / R;
    float thick = g.thick * (1.0 - smoothstep(0.2, 0.7, open));
    thick *= smoothstep(1.0, 2.5, thick * R * NAVE_FOCAL / max(float(z), 0.05) * uRes.y);
    // Far off, gates merge into the glow at the end rather than ring.
    thick *= 1.0 - smoothstep(6.0 * R, 10.0 * R, float(z));
    float inner = 1.0 - thick;
    if (thick > 0.005 && m > inner) {
      hitKind = 2.0;
      hitZ = z;
      hitB = b;
      hit = g;
      hit.thick = thick;
      frameDepth = float(m - inner) / max(thick, 1e-3);
      hitShape = shape;
      break;
    }
    // A snare's pair of side panels, swinging out from the walls as it
    // comes; on the snare heard now, the nearest pair flashes out.
    float nearest = step(0.7 * R, float(z)) * step(float(z), max(2.0 * R, 0.7 * R + spacing));
    float flash = nearest * snareNow * mix(0.3, 1.0, smoothstep(0.35, 0.9, e));
    if (g.snare > 0.05 || flash > 0.05) {
      float reach = max(g.snare * (0.18 + 0.3 * (1.0 - smoothstep(0.3, 3.0, float(naveAhead(b))))), 0.42 * flash);
      highp vec2 at = slope * z / R;
      if (at.x > 1.0 - reach && at.y < 0.8) {
        hitKind = 3.0;
        hitZ = z;
        hitB = b;
        hit = g;
        frameDepth = float(at.x - (1.0 - reach)) / reach;
        hitShape = shape;
        panelFlash = flash;
        break;
      }
    }
    // Light hanging in the opening around its rim.
    if (thick > 0.005) {
      float halo = exp(-float(inner - m) * 7.0 / max(thick * 4.0, 0.25));
      air += mix(uPalette[1], uPalette[2], fract(float(b) * 0.37)) * halo * g.light * 0.06 * exp(-float(z) * 0.06);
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
  air = min(air, vec3(0.7));
  float hitSnare = hitShape;
  float gateKick = hit.kick;
  float gateLight = hit.light;

  highp float ahead = naveAhead(hitB);
  // Up the cross-section: 0 the floor, 1 the top of the vault.
  float up = abs(mod(a + PI * 0.5 + PI, TAU) - PI) / PI;
  float n = mix(nBase, nAlt, step(0.5, hitSnare));
  float turn = mix(turnBase, turnAlt, step(0.5, hitSnare));
  float segA = TAU / n;
  float local = mod(a - turn, segA) / segA; // 0..1 across a face
  float face = floor(mod(a - turn, TAU) / segA);
  float corner = 1.0 - abs(local - 0.5) * 2.0; // 0 at the ribs
  vec3 color;
  float level;
  // Each beat's stretch of hall its own hue, and floor, walls and vault
  // apart, so the hall recedes through the whole palette.
  highp float seg = floor(hitB - 0.001);
  float hueAt = float(mod(seg, 16.0)) * 0.23 + up * 0.3 + mod(face, 2.0) * 0.27 + uSeed * 0.37 + naveSectionHue();

  // A landing breaks the walls into panes that fly apart, onto a
  // cathedral many times the hall's size; the new hall closes back in
  // pane by pane.
  if (hitKind < 1.5 && open > 0.01) {
    float cells0 = n > 7.0 ? 2.0 : 3.0;
    highp vec2 cell = vec2(floor(local * cells0) + face * 4.0, floor(hitB * 2.0));
    float gone = open * 1.5 - 0.5 * clamp(float(hitB - cam) / 16.0, 0.0, 1.0) - 0.6 * hash12(cell + floor(uSeed * 50.0));
    if (gone > 0.0) {
      hitKind = 4.0;
      float n2 = 12.0;
      float t2 = -PI * 0.5 - PI / n2;
      hitZ = min(NAVE_CATHEDRAL / (s * naveQ(a, n2, t2)), NAVE_ROSE_Z);
      hitB = cam + hitZ / spacing;
      local = mod(a - t2, TAU / n2) / (TAU / n2);
      face = floor(mod(a - t2, TAU) / (TAU / n2));
      corner = 1.0 - abs(local - 0.5) * 2.0;
    }
  }

  if (hitKind > 3.5) {
    // THE CATHEDRAL: tall pointed windows and rose windows, cut from the
    // cover, between stone ribs; a dark floor below; and ahead, over the
    // vanishing point, one great rose window.
    float k = NAVE_CATHEDRAL / 7.0;
    float faceW = 2.0 * 7.0 * tan(PI / 12.0);
    float bayLen = 4.2;
    highp float alongW = hitB * spacing / (bayLen * k);
    float bayIdx = floor(float(alongW));
    vec2 w = vec2((fract(float(alongW)) - 0.5) * bayLen, (local - 0.5) * faceW);
    // Side walls hold lancets; the vault and the floor's edges roses.
    float rose = step(0.62, up) * mod(bayIdx, 2.0);
    float far = step(NAVE_ROSE_Z - 0.01, float(hitZ));
    if (far > 0.5) {
      // The end wall: the great rose, in screen terms about half the
      // picture's height.
      vec2 c = p * 4.2;
      w = c * 1.45;
      rose = 1.0;
      face = floor(atan(c.y, c.x) / TAU * 12.0);
      bayIdx = 7.0;
    }
    float glassIn;
    float tracery;
    float outside; // how far outside the window, for its glow on the stone
    float hub = 0.0;
    vec2 cuv;
    if (rose > 0.5) {
      vec2 c = w - vec2(0.0, 0.15);
      float r = length(c);
      float ang = atan(c.y, c.x);
      glassIn = smoothstep(1.45, 1.4, r);
      hub = smoothstep(0.3, 0.12, r);
      outside = max(r - 1.45, 0.0);
      // Stone tracery: rings, twelve spokes, and a round foil in each
      // petal.
      tracery = max(smoothstep(0.08, 0.02, abs(r - 0.45)), smoothstep(0.08, 0.02, abs(r - 1.0)));
      tracery = max(tracery, smoothstep(0.1, 0.03, abs(r - 1.42)));
      tracery = max(tracery, smoothstep(0.09, 0.02, abs(sin(ang * 6.0)) * r) * step(0.45, r));
      float petal = (floor(ang / TAU * 12.0) + 0.5) * TAU / 12.0;
      float foil = length(c - 0.72 * vec2(cos(petal), sin(petal)));
      tracery = max(tracery, smoothstep(0.07, 0.02, abs(foil - 0.17)));
      cuv = vec2(0.5) + c * 0.34;
    } else {
      // A tall lancet: an equilateral pointed arch (each side an arc
      // about the other's springing point) over straight jambs.
      float hw = 1.25;
      float spring = -0.35;
      float ax = abs(w.x);
      float arc = length(vec2(ax + hw, w.y - spring)) - 2.0 * hw;
      float body = max(ax - hw, -1.8 - w.y);
      float shape = w.y < spring ? body : max(arc, -1.8 - w.y);
      glassIn = smoothstep(0.03, -0.02, shape);
      outside = max(shape, 0.0);
      // Leaded diamond quarries, and a mullion down the middle.
      vec2 dq = abs(fract(vec2(w.x + w.y, w.x - w.y) * 1.8) - 0.5);
      tracery = smoothstep(0.07, 0.0, ax) + smoothstep(0.08, 0.03, min(dq.x, dq.y));
      cuv = vec2(w.x / (2.0 * hw) + 0.5, (w.y + 1.8) / 3.7);
    }
    vec3 cov = cover(cuv);
    float lum = dot(cov, vec3(0.3, 0.55, 0.15));
    vec3 glass = navePaneHue(face * 5.0 + bayIdx * 7.0 + uSection * 5.0 + (rose > 0.5 ? floor(length(w) * 2.2) * 3.0 : 0.0));
    float lead = min(tracery, 1.0);
    // Lit from behind: brightest in each window's middle, and the bays
    // taking turns on the beat.
    float mid = rose > 0.5 ? 1.25 - 0.35 * length(w) : 1.25 - 0.45 * dot(w / vec2(1.25, 1.8), w / vec2(1.25, 1.8));
    float turnLit = mix(0.75, 1.15, step(0.5, abs(float(mod(bayIdx + floor(uBeats), 2.0)))));
    level = (0.5 + 0.25 * spectrum(up) + 0.12 * e + 0.3 * uHit) * mid * turnLit * (1.0 - 0.95 * lead);
    color = navePane(glass, min(level, 0.95), mix(0.75, lum, uHasCover)) * glassIn * (1.0 - 0.9 * lead);
    // The leading glows gold at its edges.
    color += mix(uColorHot, glass, 0.4) * glassIn * lead * (1.0 - lead) * 1.6;
    // Stone between, violet in the shadow; round each window a deep
    // reveal lit in the glass's own colour, and under a lancet its sill.
    // The rose's hub burns white-hot.
    color = mix(color, mix(glass, uColorHot, 0.75) * 1.2, hub * (0.8 + 0.2 * uHit));
    // and glows outward through the rose, swelling on the kick.
    color += mix(glass, uColorHot, 0.5) * exp(-length(w) * 2.2) * (0.3 + 0.3 * uHit) * glassIn * rose;
    // Lit violet stone; round each window a deep stone surround, its
    // inner bevel catching the glass's colour, lit above and shadowed
    // below; under a lancet its sill.
    vec3 stone = mix(vec3(0.3, 0.12, 0.58), uColorDeep * 2.0, 0.3) * (0.42 + 0.2 * (1.0 - up));
    float surround = smoothstep(0.42, 0.36, outside);
    float bevel = smoothstep(0.16, 0.0, outside);
    float above = clamp(0.5 + 0.6 * w.y / 2.0, 0.0, 1.0);
    vec3 frame = mix(stone * 0.45, stone * 1.3, above) + glass * 0.75 * bevel * (0.5 + 0.5 * above);
    float sill = rose > 0.5 ? 0.0 : smoothstep(0.1, 0.0, abs(w.y + 1.95)) * step(abs(w.x), 1.55);
    color += (mix(stone, frame, surround) + mix(glass, uColorHot, 0.6) * sill * 0.9) * (1.0 - glassIn);
    // Lit ribs between the bays and down the faces.
    float bayEdge = abs(fract(float(alongW)) - 0.5) * 2.0;
    float ribs = max(exp(-corner * 30.0), exp(-(1.0 - bayEdge) * 40.0));
    color += mix(uColorE, uColorHot, 0.35) * ribs * (0.6 + 0.4 * uHit) * (1.0 - far) * (1.0 - glassIn);
    // The floor: glossy, pooled with the rose window's colours ahead.
    float floorish = (1.0 - smoothstep(0.1, 0.18, up)) * (1.0 - far);
    vec3 pool = navePaneHue(floor(local * 3.0) * 5.0 + bayIdx * 7.0 + uSection * 5.0);
    color = mix(color, uColorDeep * 0.25 + pool * (0.25 + 0.2 * uHit) * smoothstep(0.5, 0.0, abs(fract(local * 3.0) - 0.5)), floorish);
  } else if (hitKind < 1.5) {
    // THE WALLS: panels of stained glass, each the cover, lit by the
    // spectrum to come.
    highp float rowF = hitB * 2.0;
    highp float row = floor(rowF);
    float cells = n > 7.0 ? 2.0 : 3.0;
    float colF = local * cells;
    float col = floor(colF);
    vec2 inCell = vec2(fract(colF), fract(float(rowF)));
    vec2 edge = min(inCell, 1.0 - inCell);
    // Far off, where panes shrink below a few pixels, the leading fades.
    float fine = smoothstep(0.12, 0.35, fwidth(float(rowF)));
    float leadLine = mix(smoothstep(0.03, 0.08, min(edge.x, edge.y * 1.6)), 0.8, fine);
    // The band this panel plays: bass on the floor, treble in the vault.
    float band = clamp(up + (col - 0.5 * (cells - 1.0)) * 0.05, 0.0, 1.0);
    highp float cellAhead = naveAhead((row + 0.5) * 0.5);
    float spec = sc > 0.5 && cellAhead < 5.85 ? futureSpectrum(band, max(cellAhead, 0.0)) : spectrum(band);
    spec = spec * spec;
    // The cover in every pane, mirrored pane to pane.
    vec2 pane = mix(inCell, 1.0 - inCell, vec2(mod(col + face, 2.0), mod(float(row), 2.0)));
    // The cover's light, blurred over four taps, so it shades the glass
    // smoothly and never draws contours or blotches.
    vec2 cp = pane * 0.92 + 0.04;
    vec3 cov = 0.25 * (cover(cp + vec2(0.07, 0.03)) + cover(cp - vec2(0.07, 0.03)) + cover(cp + vec2(-0.03, 0.07)) + cover(cp + vec2(0.03, -0.07)));
    cov = mix(cov, vec3(0.3), fine);
    float lum = dot(cov, vec3(0.3, 0.55, 0.15));
    float paneIdx = col * 5.0 + float(mod(row, 12.0)) * 7.0 + face * 3.0 + uSection * 5.0;
    vec3 glass = navePaneHue(paneIdx);
    // Gate spill: light from the nearest gates on the walls.
    float dg = abs(fract(float(hitB) + 0.5) - 0.5);
    float spill = exp(-dg * 6.0);
    // Calm: only the panes the music lights; loud: the whole hall aglow.
    float lit = smoothstep(0.35, 0.9, e);
    // A build lights up as it packs in.
    level = 0.1 + 0.14 * max(lit, 0.6 * naveCalm()) + 0.22 * uCueBuild * naveBuilding() + (0.3 + 0.5 * e) * spec + (0.08 + 0.14 * lit) * spill;
    // Backlit glass: brightest in the middle of each pane.
    vec2 fromMid = inCell - 0.5;
    level *= (1.15 - 1.3 * dot(fromMid, fromMid)) * mix(0.62, 1.1, naveProgramme(row, face, up));
    // A fine ripple in the glass.
    level *= 0.94 + 0.12 * noise(inCell * 9.0 + vec2(col, float(mod(row, 64.0))) * 3.1);
    // The snare heard now: the side walls' nearest panes flash white-hot
    // in their own colour.
    float side = (1.0 - smoothstep(0.2, 0.3, abs(up - 0.5))) * snareNow * mix(0.3, 1.0, max(lit, naveCalm())) * (1.0 - smoothstep(1.2 * R, 2.2 * R, float(hitB - cam) * spacing));
    level = min(level, 0.74) * mix(1.0, 0.03, hold);
    color = navePane(glass, level, mix(0.8, lum, 0.6 * uHasCover)) * leadLine;
    color = mix(color, mix(glass * 1.25, uColorHot, 0.12) * leadLine, side * 0.8);
    color += uColorDeep * 0.3 * (1.0 - leadLine);
    // Ribs along the corners.
    float rib = exp(-corner * 22.0);
    color += pal(hueAt + 0.5) * rib * (0.2 + 0.4 * e) * (1.0 - hold);
    // A ring of lamps just before each beat's gate: the nearest pops on
    // the hat heard now, the ones after glow with the hats to come.
    highp float ring = floor(hitB + 0.6);
    float faceW = 2.0 * float(R) * tan(PI / n);
    vec2 lampAt = vec2(float(hitB - (ring - 0.12)) * spacing, (fract(local * 4.0) - 0.5) * faceW * 0.25);
    float lampR = 0.07 * float(R);
    float lamp = smoothstep(lampR, lampR * 0.35, length(lampAt));
    // The nearest ring far enough ahead to be seen whole.
    float nearRing = 1.0 - step(0.5, abs(float(ring - floor(cam + 0.6 + max(1.0, 1.1 * R / spacing)))));
    float hatSoon = sc > 0.5 ? naveScore(SCORE_HAT, max(naveAhead(ring - 0.5), 0.0)) : 0.0;
    float hatAmt = nearRing > 0.5 ? smoothstep(0.2, 0.6, uHat) * mix(0.3, 1.0, max(lit, naveCalm())) : 0.45 * smoothstep(0.25, 0.7, hatSoon);
    color *= 1.0 - 0.7 * lamp;
    color += mix(uColorF, uColorHot, 0.5 * hatAmt) * lamp * 2.4 * hatAmt * (1.0 - hold);
    color += uColorF * exp(-length(lampAt) / lampR * 1.2) * 0.5 * hatAmt * (1.0 - hold);
    // The kick's light racing away down the leading from the gate passed.
    highp float front = floor(uBeats) + fract(uBeats) * 10.0;
    float wave = uHit * exp(-abs(float(hitB - front)) * 1.6) * (1.0 - hold) * mix(0.25, 1.0, lit);
    color += uColorE * wave * ((1.0 - leadLine) * 0.6 + rib * 0.8);
    // A chord change rolls a light down the vault toward you.
    highp float roll = uBeats + 12.0 * uChordChange;
    color += uColorF * 0.9 * uChordChange * exp(-abs(float(hitB - roll)) * 1.2) * smoothstep(0.4, 0.9, up);
  } else if (hitKind > 2.5) {
    // A SNARE'S PANELS: a pair of slabs of stained glass in the accent
    // colours, edged white-hot on the inside.
    float d = frameDepth;
    highp float ys = slope.y * hitZ / R;
    vec2 pane = vec2(d * 2.0, ys * 2.5 + 0.5);
    vec2 inPane = fract(pane);
    vec2 pe = min(inPane, 1.0 - inPane);
    float lead = smoothstep(0.04, 0.1, min(pe.x, pe.y));
    vec3 cov = cover(inPane * 0.9 + 0.05);
    vec3 glass;
    glass = navePaneHue(floor(pane.y) * 5.0 + 2.0 + uSection * 5.0);
    level = (0.35 + 0.3 * hit.snare) * (0.6 + 0.8 * dot(cov, vec3(0.33)));
    color = naveLight(min(level, 0.75), glass) * lead + uColorDeep * 0.3 * (1.0 - lead);
    color += uColorHot * smoothstep(0.06, 0.0, d) * (0.5 + 0.7 * hit.snare);
    // Flashed by the snare heard now: white-hot in the glass's colour.
    color = mix(color, mix(glass * 1.25, uColorHot, 0.12) * (0.75 + 0.25 * lead), panelFlash);
  } else {
    // THE GATES: a bevelled frame, white-hot at its inner edge; heavy
    // and lit through on a kick.
    float d = frameDepth;
    // The hot edge about as wide on screen near as far.
    float onScreen = d * hit.thick * R * NAVE_FOCAL / max(float(hitZ), 0.05);
    float rim = exp(-onScreen * 90.0);
    float groove = smoothstep(0.06, 0.0, abs(d - 0.45)) + smoothstep(0.04, 0.0, abs(d - 0.92));
    // Studs of light along the frame, and the corners lit.
    float stud = smoothstep(0.25, 0.0, length(vec2(fract(local * 4.0) - 0.5, (d - 0.68) * 2.5)));
    float cornerLine = exp(-corner * 30.0);
    // Each gate its own hue, even packed eight a beat in a build.
    vec3 hue = navePaneHue(floor(float(fract(hitB)) * 8.0) * 5.0 + float(mod(seg, 12.0)) * 7.0 + face * 3.0 * hit.landing + uSection * 5.0 + 1.0);
    // A kick's gate glows through in a full colour; the rest are dark
    // stone with a lit edge.
    float glowBody = 0.45 + 0.4 * gateKick + 0.2 * hit.landing + 0.2 * uCueBuild * naveBuilding();
    level = glowBody * (0.75 + 0.35 * groove) + 0.25 * stud * gateKick + 0.15 * cornerLine;
    level *= mix(1.0, 0.03, hold * (1.0 - hit.landing));
    // A gate a build lands on is leaded glass too, lit from its middle.
    vec2 gc = vec2(fract(local * 3.0), fract(d * 2.0));
    vec2 ge = min(gc, 1.0 - gc);
    float gLead = mix(1.0, smoothstep(0.03, 0.08, min(ge.x, ge.y)), hit.landing);
    float gMid = mix(1.0, 1.15 - 1.2 * dot(gc - 0.5, gc - 0.5), hit.landing);
    color = navePane(hue, clamp(level * gMid, 0.0, 0.8), 0.85) * gLead;
    // The rest are darker stone, never greyed toward the shadow.
    color *= 1.0 - 0.25 * smoothstep(0.2, 0.4, d) * (1.0 - gateKick) * (1.0 - hit.landing);
    // A kick's gate burns in the colour opposite the hall's, white-hot
    // at its inner edge.
    vec3 kickHue = naveVivid(hueTurn(uPalette[0], 0.5));
    // (chosen, never mixed: opposite hues mixed are grey)
    if (gateKick > 0.4 && hit.landing < 0.5) color = navePane(kickHue, 0.62, 1.0);
    color += mix(pal(hueAt + 0.75), uColorHot, 0.4 + 0.4 * gateKick) * rim * min(gateLight, 2.5) * 0.8;
    color = mix(color, vec3(1.0), exp(-onScreen * 450.0) * smoothstep(0.3, 0.8, gateKick));
  }

  // Haze in the hall's own colour, and a light at the far end.
  float fog = exp(-float(hitZ) * (hitKind > 3.5 ? 0.012 : 0.045));
  vec3 haze = mix(uColorDeep, uColorC, 0.4) * (0.5 + 0.5 * e);
  color = mix(haze, color, fog);
  color += air;
  float endR = length(p);
  // The light at the end takes the palette's step for this phrase.
  vec3 endHue = pal(float(mod(floor(uBeats / 8.0), 4.0)) * 0.25 + 0.12 + uSeed * 0.37);
  color += mix(endHue, uColorHot, 0.3) * exp(-endR * 22.0) * (0.25 + 0.35 * e) * (1.0 - hold);

  // Speed: what was lit streaks outward from the vanishing point.
  highp vec2 vpUv = (NAVE_VP * uRes.y + 0.5 * uRes) / uRes;
  float zoom = 0.985 - 0.02 * e;
  vec3 prev = texture(uPrev, vpUv + (uv - vpUv) * zoom).rgb;
  float keep = (0.3 - 0.1 * e) * mix(1.0, 0.2, hold);
  color = max(color, prev * keep * pow(0.92, uDt * 60.0));
  // A stop freezes the flight.
  color = mix(color, texture(uPrev, uv).rgb, uStop);
  fragColor = vec4(color, 1.0);
}
#else
// THE TV: the same hall from one ray-to-wall hit, the gates painted on
// the walls as rings, the cross-section snapping for the whole hall on
// the snare, and four texture reads a pixel.
void main() {
  NaveFrame f = naveFrame();
  float e = f.e;
  float sc = hasScore();
  // Nothing flashes in a build's held breath.
  float snareNow = naveSnareNow() * (1.0 - f.hold);
  float open = f.open;
  float hold = f.hold;
  highp float cam = f.cam;
  float R = f.R;
  float spacing = f.spacing;
  highp vec2 p = rot(f.bank) * (centered() - NAVE_VP) * naveZoom(e);
  float s = max(length(p), 1e-3) / NAVE_FOCAL;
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
  highp float seg = floor(hb - 0.001);
  float face = floor(mod(a + PI * 0.5 + 0.5 * segA, TAU) / segA);
  float hueAt = float(mod(seg, 16.0)) * 0.23 + up * 0.3 + mod(face, 2.0) * 0.27 + uSeed * 0.37 + naveSectionHue();

  // The gates, as rings on the walls: heavy and hot on a kick.
  // At most four gates a beat: more shimmer as stripes on the TV.
  float d = min(naveDensity(hb), 4.0);
  highp float gb = floor(hb * d + 0.5) / d;
  float gd = abs(float(hb - gb)) * spacing;
  highp float gAhead = naveAhead(gb);
  float onBeat = 1.0 - step(0.01, abs(fract(float(gb) + 0.5) - 0.5));
  float kick = sc > 0.5 ? smoothstep(0.15, 0.7, naveScore(SCORE_KICK, gAhead - 0.04)) : onBeat * 0.6;
  kick *= mix(0.45, 1.0, onBeat);
  float gw = onBeat * 0.035 + (0.06 + 0.12 * e) * kick + step(2.5, d) * 0.012;
  float crowd = 1.0 - smoothstep(0.25, 0.5, fwidth(float(hb) * d));
  gw *= crowd;
  float gate = smoothstep(gw + 0.02, gw, gd) * step(0.001, gw);
  float rim = exp(-abs(gd - gw) * 40.0) * step(0.001, gw);
  float gLight = 0.3 + 1.6 * kick * smoothstep(0.3, 0.9, e);
  // The gate a build lands on stays lit through its dark last beat.
  float landing = naveBuilding() * (1.0 - step(0.5 / d, abs(float(gb - uBeats - naveCueBeats()))));
  gw = mix(gw, 0.5, landing);
  gate = mix(gate, smoothstep(gw + 0.02, gw, gd), landing);
  rim = mix(rim, exp(-abs(gd - gw) * 20.0), landing);
  gLight += 2.0 * landing;
  hold *= 1.0 - landing * gate;

  // The walls: panes of the cover, lit by the spectrum to come.
  highp float rowF = hb * 2.0;
  vec2 inCell = vec2(fract(local * 3.0), fract(float(rowF)));
  vec2 edge = min(inCell, 1.0 - inCell);
  float fine = smoothstep(0.12, 0.35, fwidth(float(rowF)));
  float leadLine = mix(smoothstep(0.03, 0.08, min(edge.x, edge.y * 1.6)), 0.8, fine);
  highp float wAhead = naveAhead(hb);
  float spec = sc > 0.5 && wAhead < 5.85 ? futureSpectrum(up, max(wAhead, 0.0)) : spectrum(up);
  spec *= spec;
  vec3 cov = mix(cover(inCell * 0.92 + 0.04), vec3(0.3), fine);
  float lum = dot(cov, vec3(0.3, 0.55, 0.15));
  highp float row = floor(rowF);
  vec3 glass = navePaneHue(floor(local * 3.0) * 5.0 + float(mod(row, 12.0)) * 7.0 + face * 3.0 + uSection * 5.0);
  float lit = smoothstep(0.35, 0.9, e);
  float level = 0.1 + 0.14 * max(lit, 0.6 * naveCalm()) + 0.22 * uCueBuild * naveBuilding() + (0.3 + 0.5 * e) * spec;
  vec2 fromMid = inCell - 0.5;
  level *= (1.05 - 0.6 * dot(fromMid, fromMid)) * mix(0.62, 1.1, naveProgramme(row, face, up));
  level = min(level, 0.74) * mix(1.0, 0.03, hold);
  vec3 color = navePane(glass, level, mix(0.8, lum, 0.6 * uHasCover)) * leadLine + uColorDeep * 0.3 * (1.0 - leadLine);
  float rib = exp(-corner * 22.0);
  vec3 hue2 = pal(hueAt + 0.5);
  color += hue2 * rib * (0.2 + 0.4 * e) * (1.0 - hold);
  // The snare: the nearest side panes flash white-hot in their colour.
  float side = (1.0 - smoothstep(0.2, 0.3, abs(up - 0.5))) * snareNow * mix(0.3, 1.0, max(lit, naveCalm())) * (1.0 - smoothstep(1.2 * R, 2.2 * R, float(hb - cam) * spacing));
  color = mix(color, mix(glass * 1.25, uColorHot, 0.12) * leadLine, side * 0.8);
  // The hat: a ring of lamps pops just before the nearest gate.
  highp float ringB = floor(cam + 0.6 + max(1.0, 1.1 * R / spacing)) - 0.12;
  vec2 lampAt = vec2(float(hb - ringB) * spacing, (fract(local * 4.0) - 0.5) * 0.5 * R * tan(PI / n));
  float lamp = smoothstep(0.07 * R, 0.025 * R, length(lampAt)) * smoothstep(0.2, 0.6, uHat) * mix(0.3, 1.0, max(lit, naveCalm()));
  color += mix(uColorF, uColorHot, 0.5) * lamp * 2.4 * (1.0 - hold);
  highp float front = floor(uBeats) + fract(uBeats) * 10.0;
  float wave = uHit * exp(-abs(float(hb - front)) * 1.6) * (1.0 - hold) * mix(0.25, 1.3, lit);
  color += uColorE * wave * ((1.0 - leadLine) * 0.6 + rib * 0.8);
  vec3 gateColor = naveLight(clamp(gLight * 0.45, 0.0, 0.85), hue2) + mix(uColorE, uColorHot, 0.5 + 0.5 * kick) * rim * gLight * 0.8;
  color = mix(color, gateColor * mix(1.0, 0.03, hold), gate);

  float fog = exp(-float(z) * 0.045);
  color = mix(mix(uColorDeep, uColorC, 0.4) * (0.5 + 0.5 * e), color, fog);
  vec3 endHue = pal(float(mod(floor(uBeats / 8.0), 4.0)) * 0.25 + 0.12 + uSeed * 0.37);
  color += mix(endHue, uColorHot, 0.3) * exp(-length(p) * 22.0) * (0.25 + 0.35 * e) * (1.0 - hold);

  highp vec2 vpUv = (NAVE_VP * uRes.y + 0.5 * uRes) / uRes;
  highp vec2 back = vpUv + (vUv - vpUv) * (0.985 - 0.02 * e);
  vec3 prev = texture(uPrev, mix(back, vUv, uStop)).rgb;
  color = max(color, prev * (0.3 - 0.1 * e) * mix(1.0, 0.2, hold));
  color = mix(color, prev, uStop);
  fragColor = vec4(color, 1.0);
}
#endif
#endif
