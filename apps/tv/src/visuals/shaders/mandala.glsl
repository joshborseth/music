// MANDALA: standing under a carved dome, looking up into it. The dome is
// the mandala built as architecture: tiers of pointed niches (muqarnas)
// stepping up to an open oculus, each tier a ring of N-fold cells turning
// against its neighbours like the rings of a combination lock, lit from
// the oculus above, where the cover hangs in the sky like a medallion.
// The niches hold the cover too, a piece of it mirrored in every cell, as
// stained mosaic; the lips and cornices are metal in the cover's colours.
//
// Every colour comes from the cover: its palette (`uPalette`, `uColor*`)
// and the cover itself. A surface is lit by multiplying its one swatch
// (more light, never a mix toward white or toward another hue), so a red
// stays red at any brightness; only star glints and specular cores reach
// toward `uColorHot`.
//
// The kick pumps each tier in, a ripple running up the dome (the score's
// kick a little in the past for each tier up), and lifts the camera; the
// kicks still to come (from the score) come down from the oculus as lit
// cornices and reach the dome's foot as they play. The snare twists the
// tiers half a cell against each other and trades their colours; the hats
// strike glints on the niche tips and motes in the light (sparks,
// `mandala_sparks.vert`); the bass swells the cornices and deepens the
// niches; the lead melody swings a beam of light from the oculus across
// the dome. A new section carves different niches and folds; every four
// bars the camera whips to another place under the dome.
//
// A build lifts the camera toward the oculus, zooms in, spins the tiers
// faster, doubles the cells for its last two bars, sinks the dome dark
// around the lit oculus, and in its last bar steps the camera in and burns
// only the innermost tier, brighter each beat. The landing blows the
// dome apart: the tiers fly outward from each other and light floods in
// between them, the lens punches wide, and the niches burn hot over deep
// shadow, closing back up over the next two bars.
//
// A film marches each ray through the carved shell (real occlusion and
// soft shadow in the niches); the TV hits a smooth dome and shades it with
// the same carving's slopes.

// Where the oculus sits on the screen (centred coordinates).
const highp vec2 MANDALA_CENTRE = vec2(0.08, 0.015);
// The dome's elevation at the oculus' rim (radians) and its tiers.
const float MANDALA_OCULUS = 1.16;
const float MANDALA_TIERS = 5.0;
// How high the cover hangs above the oculus.
const float MANDALA_SKY = 1.22;

highp float mandalaBeatSeconds() {
  return max(uBeatSeconds, 0.2);
}

// Beats until the build under way lands (99 when none is).
highp float mandalaCueBeats() {
  return uCueIn < 90.0 ? uCueIn / mandalaBeatSeconds() : 99.0;
}

// Beats since the latest landing (99 before any).
highp float mandalaLandBeats() {
  return uCueSince < 90.0 ? uCueSince / mandalaBeatSeconds() : 99.0;
}

// How wound up a build is, 0 to 1.
float mandalaBuild() {
  float cue = uCueIn < 90.0 ? max(uCueBuild, 1.0 - float(mandalaCueBeats()) / 16.0) : 0.0;
  return clamp(max(cue, 0.6 * uTension), 0.0, 1.0);
}

// The landing: x, how open the dome is (snaps open on the landing's frame,
// closes over two bars); y, the blast, a quick throw that eases off.
vec2 mandalaLanding() {
  float b = float(mandalaLandBeats());
  float big = max(smoothstep(0.05, 0.35, uCueLanded), 0.8 * smoothstep(0.3, 0.9, uDrop));
  float open = big * step(0.0, b) * (1.0 - smoothstep(2.0, 8.0, b));
  float dropOnly = smoothstep(0.5, 1.0, uDrop) * (1.0 - step(b, 8.0));
  open = max(open, dropOnly * 0.8);
  float blast = big * exp(-max(b, 0.0) * 0.9) * step(0.0, b);
  return vec2(open, max(blast, dropOnly * 0.5 * uDrop));
}

// A number of the cover's own (from its colours), so each cover gets its
// own architecture.
float mandalaCoverKey() {
  return floor(dot(uColorA + 0.5 * uColorD, vec3(31.0, 57.0, 13.0)));
}

// The folds: how many cells the top tier has, by section and showing.
float mandalaFolds() {
  float h = hash12(vec2(uSection * 1.37 + 0.5, floor(uSeed * 8.0) + mandalaCoverKey()));
  float n = 6.0 + 2.0 * floor(h * 4.0);
  // The build's last two bars double them.
  return n * (mandalaCueBeats() < 8.0 ? 2.0 : 1.0);
}

// The niche's shape for this section: 0 pointed arch, 1 round, 2 diamond,
// 3 lobed petal.
float mandalaStyle() {
  return floor(hash12(vec2(uSection * 2.11 + 3.0, floor(uSeed * 8.0) + 1.0 + mandalaCoverKey())) * 4.0);
}

// What every point of the frame shares, worked out once a frame
// (`mandalaSetup`) rather than at every step of every ray.
float mdBuild;
vec2 mdLand;
float mdFold;
float mdStyle;
vec4 mdPumps;
float mdPumpTop;
// The snares so far (0 to 15, from the corner pixel of the last frame),
// and the twist: the count, eased in over the snare's first moment.
float mdSnares;
float mdTwist;
float mdSnareWas;

// The kick heard at tier `k`: the score's kick a little in the past for
// each tier up, so a ripple climbs the dome.
float mandalaPumpAt(float k) {
  float past = score(SCORE_KICK, -0.035 * k);
  float hit = max(uHit, 0.8 * uKick);
  return mix(hit, max(past, 0.6 * hit), hasScore());
}

void mandalaSetup() {
  mdBuild = mandalaBuild();
  mdLand = mandalaLanding();
  mdFold = mandalaFolds();
  mdStyle = mandalaStyle();
  mdPumps = vec4(mandalaPumpAt(0.0), mandalaPumpAt(1.0), mandalaPumpAt(2.0), mandalaPumpAt(3.0));
  mdPumpTop = mandalaPumpAt(4.0);
  vec4 state = texelFetch(uPrev, ivec2(0, 0), 0);
  mdSnares = floor(state.r * 255.0 / 16.0);
  mdSnareWas = state.g;
  if (uSnare > 0.6 && mdSnareWas < 0.45) mdSnares = mod(mdSnares + 1.0, 16.0);
  mdTwist = mdSnares - smoothstep(0.45, 0.95, uSnare);
}

// The camera, under the dome: where it is, where it looks, its focal
// length. Every four bars it whips to another place (a third of a beat).
void mandalaCamera(out highp vec3 ro, out highp vec3 fw, out highp vec3 rt, out highp vec3 up, out float focal) {
  highp float phrase = floor(uBeats / 16.0);
  float into = float(uBeats - phrase * 16.0);
  float whip = smoothstep(0.0, 0.35, into);
  float sec = uSection * 3.1 + uSeed * 13.0;
  float aNow = hash12(vec2(phrase * 1.7 + sec, 2.0));
  float aWas = hash12(vec2((phrase - 1.0) * 1.7 + sec, 2.0));
  float vNow = hash12(vec2(phrase * 1.3 + sec, 5.0));
  float vWas = hash12(vec2((phrase - 1.0) * 1.3 + sec, 5.0));
  float build = mdBuild;
  vec2 land = mdLand;

  highp float az = mix(aWas, aNow, whip) * TAU + float(uSceneTime) * 0.1 + 0.2 * sin(float(uBeats) * 0.0625 * TAU);
  float vant = mix(vWas, vNow, whip);
  float rc = mix(0.35, 0.65, vant) * (1.0 - 0.5 * build) + 0.1 * land.y;
  // The last bar of a build steps in a beat at a time.
  float cueB = float(mandalaCueBeats());
  float step4 = cueB < 4.0 ? floor(4.0 - cueB) : 0.0;
  float yc = mix(-0.75, -0.42, fract(vant * 3.7)) + 0.15 * build * build + 0.03 * step4 + 0.1 * land.y + 0.2 * max(uHit, 0.8 * uKick);
  ro = vec3(rc * cos(az), yc, rc * sin(az));
  // The last bar closes in hard, a step a beat.
  focal = 0.6 * (1.0 + 0.12 * build + 0.12 * step4) * (1.0 - 0.3 * land.y) * (1.0 + 0.14 * uHit);
  // Aimed so the oculus sits right of centre, clear of the edge: the
  // camera's place off the axis tilts the dome, not where it looks.
  highp vec3 d0 = normalize(vec3(0.0, 0.93, 0.0) - ro);
  highp float roll = float(uSceneTime) * 0.04 + aNow * TAU + 0.35 * uMelody * uLead + 0.14 * uHit + 0.12 * step4;
  highp vec3 rollTo = vec3(cos(roll), 0.0, sin(roll));
  highp vec3 rt0 = normalize(cross(d0, rollTo));
  highp vec3 up0 = cross(rt0, d0);
  vec2 offset = vec2(mix(0.05, 0.14, fract(vant * 7.3)), mix(-0.03, 0.06, fract(vant * 5.1)));
  fw = normalize(d0 * focal - rt0 * offset.x - up0 * offset.y);
  rt = normalize(cross(fw, rollTo));
  up = cross(rt, fw);
}

// A tier's turn, in turns of the dome: each tier the other way from its
// neighbours, faster through a build; the snare twists them half a cell.
highp float mandalaTierTurn(float k, float cells) {
  float dir = mod(k, 2.0) < 0.5 ? 1.0 : -1.0;
  float build = mdBuild;
  highp float spin = uDrive * 0.012 * (1.0 + 0.3 * k) * (1.0 + 1.5 * build);
  float snap = mdTwist * 0.5 / cells;
  float throw_ = mdLand.y * 0.06 * (1.0 + k);
  // On each beat the tiers ratchet a third of a cell, snapping on the
  // kick, so the dome visibly clicks round with the groove.
  highp float ratchet = (floor(uBeats) + smoothstep(0.0, 0.18, fract(uBeats))) * 0.34 / cells;
  return dir * (spin + snap + throw_ + ratchet) + 0.5 * mod(k, 2.0) / cells;
}

// How many cells tier `k` has.
float mandalaCells(float k) {
  float mid = (k + 0.5) / MANDALA_TIERS * MANDALA_OCULUS;
  return mdFold * max(1.0, floor(2.2 * cos(mid) + 0.5));
}

// The kick heard at tier `k` this frame.
float mandalaPump(float k) {
  return k < 1.5 ? (k < 0.5 ? mdPumps.x : mdPumps.y) : (k < 2.5 ? mdPumps.z : (k < 3.5 ? mdPumps.w : mdPumpTop));
}

// The carved shell around a point: x, the distance to it (positive in the
// open), and the cell the point is in.
struct MandalaCell {
  float tier;  // 0 at the foot; -1 the drum below; 99 the sky
  float x;     // across the cell, -1 to 1
  float v;     // up the tier, 0 to 1
  float id;    // which cell round the tier
  float niche; // how far into a niche, 0 to 1
  float rib;   // on a cornice, 0 to 1
};

highp float mandalaShell(highp vec3 p, out MandalaCell c) {
  highp float rxz = length(p.xz);
  highp float theta = atan(p.z, p.x);
  highp float rr = length(p);
  vec2 land = mdLand;
  float bass = uBass;
  c.niche = 0.0;
  c.rib = 0.0;

  if (p.y < 0.0) {
    // The drum: a ring of tall arched windows under the dome.
    float cells = mdFold * 2.0;
    highp float u = fract(theta / TAU * cells + 0.25);
    float x = float(u) * 2.0 - 1.0;
    float a = abs(x);
    float y = float(-p.y);
    float top = 0.18 + 0.3 * a * a;
    float win = max(a - 0.62, max(top - y, y - 1.0));
    float inWin = smoothstep(0.03, -0.03, win);
    c.tier = -1.0;
    c.x = x;
    c.v = clamp(1.0 - y, 0.0, 1.0);
    c.id = floor(float(theta / TAU * cells + 0.25));
    c.niche = inWin;
    float r = 1.0 + 0.1 * inWin;
    return min((r - float(rxz)) * 0.8, float(p.y) + 1.25);
  }

  highp float phi = atan(p.y, rxz);
  highp float s = phi / MANDALA_OCULUS * MANDALA_TIERS;
  c.x = 0.0;
  c.v = 0.0;
  c.id = 0.0;
  if (s >= MANDALA_TIERS) {
    // The oculus: open as far as its rim.
    c.tier = 99.0;
    return max(float(rr) * (float(phi) - MANDALA_OCULUS) * 0.9, 0.0) + 0.004;
  }
  float k = floor(float(s));
  float v = float(s) - k;
  float cells = mandalaCells(k);
  highp float cu = (theta / TAU + mandalaTierTurn(k, cells)) * cells;
  float u = float(fract(cu));
  float x = u * 2.0 - 1.0;
  float a = abs(x);
  c.tier = k;
  c.x = x;
  c.v = v;
  c.id = float(mod(floor(cu), 64.0));

  // The landing opens the dome between its tiers.
  float gap = land.x * 0.28 + land.y * 0.14;
  if (v < gap || v > 1.0 - gap * 0.5) {
    c.tier = 99.0;
    float toEdge = min(v < gap ? gap - v : v - (1.0 - gap * 0.5), v < gap ? v + gap * 0.5 : 1.0 - v + gap);
    return float(rr) * toEdge * (MANDALA_OCULUS / MANDALA_TIERS) * 0.9 + 0.004;
  }

  // The niche: its outline in this section's shape (negative inside).
  float style = mdStyle;
  float d;
  if (style < 0.5) {
    float top = 0.9 - 0.22 * a - 0.42 * a * a;
    d = max(a - 0.8, max(0.12 - v, v - top)) * 0.8;
  } else if (style < 1.5) {
    d = length(vec2(a * 1.05, v - 0.5)) - 0.4;
  } else if (style < 2.5) {
    d = (a * 0.85 + abs(v - 0.52) * 1.3) * 0.7 - 0.5;
  } else {
    float lobe = 0.05 * cos(atan(v - 0.48, a) * 3.0);
    d = length(vec2(a * 0.95, (v - 0.48) * 0.8)) - 0.38 - lobe;
  }
  float inside = smoothstep(0.0, -0.09, d);
  float bowl = sqrt(clamp(-d / 0.38, 0.0, 1.0));
  c.niche = inside * (0.7 + 0.3 * bowl);

  // The cornice under each tier, and the mullions between cells.
  float rib = max(smoothstep(0.12, 0.02, v), smoothstep(0.93, 0.99, v));
  float mull = smoothstep(0.9, 1.0, a) * 0.5 * (1.0 - rib);
  c.rib = rib;

  float pump = mandalaPump(k);
  float f = (k + 1.0) / MANDALA_TIERS;
  float tierOut = 1.0 + land.x * (0.04 + 0.14 * f) + land.y * (0.1 + 0.5 * f);
  float r = tierOut * (1.0 - 0.16 * pump)
    + c.niche * (0.07 + 0.08 * bass)
    - rib * (0.04 + 0.04 * bass)
    - mull * 0.02;
  // Inside the stone, no deeper than the tier's edge: the tiers are
  // solid rings, so a ray in a gap stops on a ring's face, not past it.
  float edge = min(v - gap, 1.0 - gap * 0.5 - v) * (MANDALA_OCULUS / MANDALA_TIERS) * float(rr);
  return max((r - float(rr)) * 0.7, -edge);
}

#ifndef LAYER

// The sky beyond the oculus and the gaps: the cover hanging above the
// dome, upright and turning slowly, its rim burning, and light beyond.
vec3 mandalaSky(highp vec3 ro, highp vec3 rd) {
  vec2 land = mdLand;
  vec3 hot = uColorA * 2.2;
  vec3 sky = uColorDeep * (1.0 - 0.4 * land.x) + uColorA * 0.22 * land.x;
  if (rd.y > 0.02) {
    highp float t = (MANDALA_SKY - ro.y) / rd.y;
    highp vec2 q = (ro.xz + rd.xz * t) * rot(float(uSceneTime) * 0.03);
    float rim = cos(MANDALA_OCULUS) * 1.3;
    highp vec2 uv = q / (2.0 * rim) + 0.5;
    float r = float(length(q)) / rim;
    vec3 art = cover(uv);
    // Kept off white through a build, so the landing has light to spend.
    art = smoothstep(vec3(0.04), vec3(1.0), art) * (0.78 - 0.25 * mdBuild + 0.3 * land.x);
    float disc = 1.0 - smoothstep(0.92, 0.96, r);
    float ring = smoothstep(0.88, 0.95, r) * (1.0 - smoothstep(0.98, 1.06, r));
    vec3 medal = mix(art, uColorA * peakOf3(art) + art * 0.3, 0.25 * (1.0 - uHasCover));
    sky = mix(sky, medal, disc);
    sky += uColorA * 0.6 * ring * (0.5 + 0.6 * uHit + 0.8 * land.y);
    // Rays from beyond the medallion.
    float ray = 0.5 + 0.5 * sin(atan(q.y, q.x) * 12.0 + float(uBeats) * 0.5);
    ray *= ray;
    sky += hot * land.x * smoothstep(0.9, 1.4, r) * (0.05 + 0.9 * ray * ray * ray) / (1.0 + 0.3 * r);
  }
  return sky;
}

highp float mandalaShellOnly(highp vec3 p) {
  MandalaCell c;
  return mandalaShell(p, c);
}

highp vec3 mandalaNormal(highp vec3 p) {
#ifdef FILM
  const highp vec2 e = vec2(0.0025, -0.0025);
  return normalize(
    e.xyy * mandalaShellOnly(p + e.xyy) + e.yyx * mandalaShellOnly(p + e.yyx)
    + e.yxy * mandalaShellOnly(p + e.yxy) + e.xxx * mandalaShellOnly(p + e.xxx)
  );
#else
  const highp float e = 0.004;
  highp float d0 = mandalaShellOnly(p);
  return normalize(vec3(
    mandalaShellOnly(p + vec3(e, 0.0, 0.0)) - d0,
    mandalaShellOnly(p + vec3(0.0, e, 0.0)) - d0,
    mandalaShellOnly(p + vec3(0.0, 0.0, e)) - d0
  ));
#endif
}

// Where the ray from inside leaves a sphere of radius `r` about the
// middle (or the drum's cylinder below it).
highp float mandalaExit(highp vec3 ro, highp vec3 rd, highp float r) {
  highp float b = dot(ro, rd);
  highp float c = dot(ro, ro) - r * r;
  highp float t = -b + sqrt(max(b * b - c, 0.0));
  if (ro.y + rd.y * t < 0.0) {
    highp float a2 = dot(rd.xz, rd.xz);
    highp float b2 = dot(ro.xz, rd.xz);
    highp float c2 = dot(ro.xz, ro.xz) - r * r;
    t = (-b2 + sqrt(max(b2 * b2 - a2 * c2, 0.0))) / max(a2, 1e-4);
  }
  return t;
}

// A tier's swatch: the cover's colours by tier, moving on every four
// bars and with the section; the snare trades neighbours.
vec3 mandalaSwatch(float k) {
  highp float phrase = floor(uBeats / 16.0);
  float i = mod(k + float(mod(phrase, 4.0)) + uSection + floor(uSeed * 4.0) + mod(mdSnares, 2.0) * mod(k, 2.0), 4.0);
  vec3 c = uPalette[int(i)];
  // A swatch only a little off the anchor's hue is the anchor's hue: a
  // near miss reads as drift (an orange beside a brick red).
  vec3 cg = c - vec3(dot(c, vec3(0.3, 0.55, 0.15)));
  vec3 ag = uColorA - vec3(dot(uColorA, vec3(0.3, 0.55, 0.15)));
  float near = dot(cg, ag) / max(length(cg) * length(ag), 1e-4);
  if (near > 0.8 && near < 0.995 && length(cg) > 0.08) c = uColorA * (peakOf3(c) / max(peakOf3(uColorA), 1e-3));
  // A pale swatch keeps to its steel: a hint of hue, not a pastel.
  float hi = peakOf3(c), lo = min(c.r, min(c.g, c.b));
  float sat = (hi - lo) / max(hi, 1e-3);
  float grey = dot(c, vec3(0.3, 0.55, 0.15));
  // A pale warm swatch (a gold) is lit at its own chroma rather than
  // greyed, which would read khaki.
  float warm = step(c.b * 1.15, c.r);
  float keep = mix(mix(0.45, 1.0, smoothstep(0.25, 0.5, sat)), 1.0, warm * step(0.15, sat));
  c = mix(vec3(grey), c, keep);
  // A pale gold is lit as amber: its chroma held up, its lightness down,
  // so it reads neither lemon nor khaki.
  if (warm > 0.5 && sat > 0.15 && sat < 0.4) c = vec3(grey) + (c - vec3(grey)) * (0.4 / sat);
  // A coloured swatch keeps below full brightness, so a cobalt stays
  // cobalt and a crimson crimson rather than going cyan or pink.
  if (sat > 0.3) c *= min(1.0, 0.8 / max(peakOf3(c), 1e-3));
  return max(c, 0.0);
}

void main() {
  mandalaSetup();
  highp vec2 p = centered() - MANDALA_CENTRE;
  highp vec3 ro, fw, rt, up;
  float focal;
  mandalaCamera(ro, fw, rt, up, focal);
  highp vec3 rd = normalize(fw * focal + rt * p.x + up * p.y);
  vec2 land = mdLand;
  float build = mdBuild;
  float cueBeats = float(mandalaCueBeats());

  MandalaCell c;
  highp float t = mandalaExit(ro, rd, 0.86);
  highp vec3 pos = ro + rd * t;
  highp float d = mandalaShell(pos, c);
#ifdef FILM
  for (int i = 0; i < 44; i++) {
    if (abs(d) < 0.0012 * t || t > 4.0) break;
    if (c.tier > 90.0 && dot(pos, pos) > 1.3) break;
    t += d;
    pos = ro + rd * t;
    d = mandalaShell(pos, c);
  }
#else
  // The TV: the smooth dome, shaded with the carving's slopes.
  t = mandalaExit(ro, rd, 1.0);
  pos = ro + rd * t;
  d = mandalaShell(pos, c);
#endif

  vec3 color;
  if (c.tier > 90.0) {
    color = mandalaSky(ro, rd);
    t = 4.0;
  } else {
    highp vec3 n = mandalaNormal(pos);
    vec3 sw = mandalaSwatch(c.tier < 0.0 ? c.id : c.tier);
    // The hottest light: the swatch run to white, never a tint off the
    // cover.
    vec3 hotN = mix(vec3(peakOf3(uColorHot)), uColorHot, 0.35);

    // The key light falls from the oculus; a little from the camera fills.
    highp vec3 lp = vec3(0.0, 1.05, 0.0);
    highp vec3 lv = lp - pos;
    float ld = float(length(lv));
    vec3 l = vec3(lv / ld);
    vec3 nn = vec3(n);
    vec3 vv = vec3(-rd);
    float diff = max(dot(nn, l), 0.0);
    float fill = max(dot(nn, vv), 0.0);
    float att = 1.6 / (1.0 + 1.1 * ld * ld);
    vec3 h = normalize(l + vv);
    float spec = pow(max(dot(nn, h), 0.0), 36.0);
    float rim = pow(1.0 - fill, 3.0);

    // The occlusion: deep in a niche, under a cornice.
    float ao = 1.0 - 0.45 * c.niche * (1.0 - c.niche);

    // The music on the stone.
    float ahead = (c.tier + c.v) / MANDALA_TIERS * 3.0;
    float coming = c.tier >= 0.0 ? score(SCORE_KICK, ahead) * hasScore() : uKick;
    float pump = c.tier >= 0.0 ? mandalaPump(c.tier) : uKick;
    // From two bars out the dome sinks to a quarter of its light; through
    // the last bar only the innermost tier burns, brighter each beat.
    float beatIn = cueBeats < 4.0 ? floor(4.0 - cueBeats) : -1.0;
    float rung = beatIn >= 0.0 && c.tier > MANDALA_TIERS - 1.5 ? 0.5 + 0.25 * beatIn : 0.0;
    float sink = mix(1.0, 0.25, smoothstep(9.0, 4.0, cueBeats)) * (cueBeats < 90.0 ? 1.0 : 0.0) + (cueBeats < 90.0 ? 0.0 : 1.0);
    float tierLight = max(sink, rung);
    float lit = (0.48 + 0.3 * uEnergy + 0.25 * uHit) * (1.0 - 0.45 * land.y) * (1.0 - 0.2 * build);

    // The lead's beam: a pool of light swinging round the dome.
    // Its place round the dome follows the melody's height.
    highp float tm = uBeats * 0.0625 * TAU / 4.0 + uSeed * 9.0 + uMelody * 2.2;
    vec3 beamDir = normalize(vec3(cos(float(tm)), 0.2 + 0.5 * uMelody, sin(float(tm))));
    float pool = smoothstep(0.78, 0.95, dot(normalize(vec3(pos)), beamDir)) * uLead;

    // Metal: the lips, cornices and mullions.
    float light = 0.06 + 1.5 * diff * att * lit + 0.12 * fill + 0.9 * pool;
    float m = min(light, 1.0);
    m = mix(m, m * m * (3.0 - 2.0 * m), 0.6);
    float near = smoothstep(2.6, 1.3, float(t));
    vec3 metal = sw * (0.04 + 0.96 * m) * min(max(light, 1.0), 1.3)
      + (sw * 1.6 + hotN * 0.25) * spec * (0.9 + 1.5 * uHat) * near
      + sw * rim * 0.25;
    // The cornices carry the kicks to come and the countdown.
    float ribHeat = c.rib * (0.6 * coming + 0.8 * pump + 2.0 * rung);
    metal += sw * 1.1 * ribHeat;
    // A lit body stays near its swatch's own lightness, so a cobalt never
    // reads sky-cyan nor an emerald mint; light past that is spent as size.
    metal *= min(1.0, 1.05 * peakOf3(sw) / max(peakOf3(metal), 1e-3));

    // The niche: a mirrored piece of the cover, stained mosaic, lit from
    // behind; a hot core on the landing.
    highp float phrase = floor(uBeats / 16.0);
    float span = 0.42;
    vec2 win = vec2(hash12(vec2(c.tier + 1.3, float(phrase) * 0.37 + uSection)), hash12(vec2(c.tier * 2.7, float(phrase) * 0.71 + uSeed * 5.0))) * (1.0 - span);
    highp vec2 auv = win + vec2(abs(c.x) * 0.5, c.v) * span;
#ifdef FILM
    // Four taps: the cover's grain, blown up in a near niche, speckles.
    vec3 art = 0.25 * (cover(auv + vec2(0.006, 0.002)) + cover(auv - vec2(0.006, 0.002)) + cover(auv + vec2(-0.002, 0.006)) + cover(auv - vec2(-0.002, 0.006)));
#else
    vec3 art = cover(auv);
#endif
    float artHi = peakOf3(art), artLo = min(art.r, min(art.g, art.b));
    float artGrey = dot(art, vec3(0.3, 0.55, 0.15));
    art = mix(vec3(artGrey), art, smoothstep(0.25, 0.5, (artHi - artLo) / max(artHi, 1e-3)));
    art = mix(sw * 0.8, art, uHasCover);
    art = smoothstep(vec3(0.03), vec3(0.92), art);
    float core = smoothstep(0.55, 1.0, c.niche);
    vec3 glass = art * (0.4 + 0.6 * diff * att + 0.35 * pump + 0.15 * land.x) * (c.tier < 0.0 ? 0.6 : 1.0);
    glass = mix(glass, art * 1.9, core * (0.6 * land.y + 0.35 * land.x + 0.3 * rung));
    glass += sw * spec * 0.4;
    // The niche's walls go deep before the glass shows.
    vec3 wall = sw * 0.5 * (0.15 + 0.85 * diff * att);
    vec3 niche = mix(wall, glass, smoothstep(0.45, 0.65, c.niche));

    color = mix(metal, niche, smoothstep(0.05, 0.35, c.niche) * (1.0 - c.rib));
    color *= ao * tierLight;
    // Darks sink to obsidian, not to a dark olive of the gold.
    float lum = dot(color, vec3(0.3, 0.55, 0.15));
    color = mix(vec3(lum), color, smoothstep(0.02, 0.2, lum));
    // Glints on the niche tips: the hats.
    // A star: a hot point with a cross of light.
    vec2 tq = vec2(c.x * 1.4, (c.v - 0.86) * 2.0);
    float tip = smoothstep(0.12, 0.0, length(tq)) + 0.5 * smoothstep(0.03, 0.0, min(abs(tq.x), abs(tq.y))) * smoothstep(0.35, 0.0, length(tq));
    float spark = step(hash12(vec2(c.id, c.tier + floor(uBeats * 4.0))), 0.45 * uHat + 0.04);
    color += hotN * tip * spark * (0.4 + 1.2 * uHat) * near;
    // The far side fades toward the deep, a little.
    color *= 1.0 - clamp((float(t) - 1.2) * 0.25, 0.0, 0.35);
  }

  // The shaft of light under the oculus, and the lead's beam in the air.
  highp vec3 w = ro;
  highp float along = max(-dot(w.xz, rd.xz) / max(dot(rd.xz, rd.xz), 1e-4), 0.0);
  along = min(along, t);
  highp vec3 q = ro + rd * along;
  float axis = float(length(q.xz));
  float shaft = exp(-axis * axis / 0.05) * smoothstep(-0.8, 0.9, float(q.y));
  color += uColorHot * shaft * (0.08 + 0.1 * uEnergy + 0.2 * land.x) * (1.0 - 0.7 * mdBuild);

  // Hold a colour past white back by its brightest channel.
  float peak = peakOf3(color);
  color *= 1.0 / max(1.0, peak * 0.85);
  fragColor = vec4(max(color, 0.0), 1.0);
  // The corner pixel keeps the snare count for the next frame.
  if (gl_FragCoord.x < 1.0 && gl_FragCoord.y < 1.0) {
    fragColor = vec4((mdSnares * 16.0 + 8.0) / 255.0, uSnare, 0.0, 1.0);
  }
}

#endif
