// ORRERY: the next two bars as a turning score. The cover burns as a sun a
// little right of the middle, in a tilted plane of orbits, one orbit for
// each part of the band: kicks, snares, hats, the bass, the lead's line.
// A body on an orbit IS a hit to come, as many beats round from the bright
// "now" line (at the front, nearest the viewer) as it is in the future, so
// the whole system turns in time and each body fires as it crosses the
// line: a kick is a ringed planet that bursts in a shock ring and punches
// the sun, a snare a white comet with a clean tail that flares, a hat a
// spark that sprays twenty sparks, the lead gems set out by their pitch,
// the bass a ribbon as thick as it is loud. A loop reads as a pattern
// that comes round again; ticks on the orbits count the beats, brighter on
// each bar. Behind them the gas is the spectrum to come, laid out the same
// way (round: time; out: from low to high).
//
// The camera (the plane's tilt, its distance and turn) and which orbit is
// lit change with each part of the song (`uSection`) and every eight bars.
// A build pulls the orbits in, flattens the plane and winds the score
// faster (fewer beats a turn); the landing is a supernova (the gas drops
// away, a saturated shell with a white-hot rim flies out, the orbits blow
// out and come back), and the drop holds a bigger system for four bars.
// A stop freezes the picture.
//
// Two draws: this file's `main` (the sky, the gas, the orbits, the ticks,
// the now line, the bass ribbon and the sun), then the bodies as points
// (`orrery.vert`), added, sharing this file's orbit math. The bodies are
// hard-edged and never fed back.

// Seconds of the score's future.
const float AHEAD = 6.0;
// How much of a turn the beats to come take (the rest, just behind the
// now line, is where new bodies come in).
const float SWEEP = 0.86;
// The now line's angle in the plane: the front.
const float NOW = -1.5708;

float beatSec() {
  return max(uBeatSeconds, 0.2);
}

// 0 to 1 through a build, toward its landing.
float windUp() {
  return step(uCueIn, 98.0) * clamp(uCueBuild, 0.0, 1.0);
}

// How hot the section is: a verse near 0, a drop or chorus 1.
float heat() {
  return clamp((uEnergy - 0.45) * 2.2 + 0.4 * (uIntensity - 0.5), 0.0, 1.0);
}

// How far through the two bars after the latest landing, 0 to 1.
float sinceLanding() {
  return clamp(uCueSince / (8.0 * beatSec()), 0.0, 1.0);
}

// The supernova: full on a landing's frame, as big as the landing was,
// fading over two bars.
float supernova() {
  float left = 1.0 - sinceLanding();
  float landed = max(uDrop, clamp(uCueLanded, 0.0, 1.0) * left);
  return landed * sqrt(max(landed, 0.0));
}

// The four bars after a landing: the drop holds a bigger system.
float afterLanding() {
  float landed = max(uDrop, smoothstep(0.0, 0.15, uCueLanded));
  return landed * smoothstep(16.0, 10.0, uCueSince / beatSec());
}

// The programme: the camera and the lit orbit for a block of eight bars
// in a part of the song. x the tilt (how squashed upright the plane is),
// y the distance (a scale), z the plane's turn, w the lit orbit (0 to 4).
vec4 programmeOf(float block) {
  float h = hash12(vec2(uSection * 7.31 + 1.7, block * 3.17 + 0.5));
  float k = hash12(vec2(block * 5.9 + 2.3, uSection * 1.3 + uSeed * 11.0));
  return vec4(0.34 + 0.3 * h, 0.88 + 0.24 * k, 0.45 * (fract(h * 7.7) - 0.5), floor(fract(k * 5.3) * 5.0));
}

// This moment's programme: each block's eased in over its first beat.
vec4 programme() {
  highp float bars = floor(uBeats / 4.0);
  highp float block = floor(bars / 8.0);
  vec4 now = programmeOf(block);
  vec4 before = programmeOf(block - 1.0);
  float into = (bars - block * 8.0) * 4.0 + mod(uBeats, 4.0);
  float ease = smoothstep(0.0, 1.0, into);
  return vec4(mix(before.xyz, now.xyz, ease), now.w);
}

// The sun's middle, in centred coordinates: a little right of the middle.
highp vec2 sunAt() {
  return vec2(0.12 + 0.05 * (fract(uSeed * 3.7) - 0.5), 0.03);
}

float planeTurn() {
  return programme().z;
}

// How squashed upright the plane is: flatter through a build, opening up
// on the landing.
float squash() {
  return programme().x - 0.16 * windUp() + 0.12 * supernova();
}

float sunRadius() {
  float r = 0.155 + 0.015 * heat() + 0.02 * uBass + (0.012 + 0.03 * heat()) * uHit
    + 0.03 * afterLanding() + 0.05 * supernova();
  return r;
}

// Every orbit's radius is scaled by this: the camera's distance, pulled in
// through a build, blown out on a landing.
float orbitScale() {
  return programme().y * (1.0 - 0.28 * windUp()) * (1.0 + 0.08 * afterLanding()) * (1.0 + 0.8 * supernova());
}

// Each part's orbit: 0 kick, 1 snare, 2 hats, 3 bass, 4 the lead's band
// (from its low edge, `pitch` 0, to its high edge).
float orbitOf(int part, float pitch) {
  float r = part == 0 ? 0.35 : part == 1 ? 0.45 : part == 2 ? 0.54 : part == 3 ? 0.62
    : 0.7 + 0.2 * pitch;
  return r * orbitScale();
}

// Beats a whole sweep holds: 8, winding down to 4 through a build.
float lookBeats() {
  return 8.0 - 4.0 * windUp();
}

float spinSign() {
  return fract(uSeed * 9.1) > 0.5 ? 1.0 : -1.0;
}

// Where something `ahead` seconds away sits round its orbit.
highp float angleAt(highp float ahead) {
  return NOW + spinSign() * TAU * SWEEP * (ahead / beatSec()) / lookBeats();
}

highp vec2 toScreen(highp vec2 q) {
  return sunAt() + rot(planeTurn()) * vec2(q.x, q.y * squash());
}

// A hue at full strength: saturated, its brightest channel 1.
vec3 vivid(vec3 c) {
  vec3 s = saturate3(c, 1.5);
  return s / max(peakOf3(s), 1e-3);
}

// 1 when the cover's colors are all near one hue, 0 when they already
// span the wheel.
float narrowPalette() {
  return 1.0 - smoothstep(0.25, 0.8, max(distance(uPalette[0], uPalette[2]), distance(uPalette[1], uPalette[3])));
}

// Each part's color, the anchor for the kicks. On a cover of one hue the
// parts fan out round the wheel from it, and the lead takes its far side.
vec3 partColor(int part) {
  float section = hash12(vec2(uSection + 3.7, 1.9));
  float turn = floor(section * 4.0) * 0.25;
  vec3 c = part == 0 ? uColorA : pal(0.25 * float(part) + turn);
  float fan = 0.13 * float(part) * (0.4 + 0.6 * narrowPalette());
  // A cool or one-hue cover's hats and lead take its far side (blue's
  // amber and coral), so the system never sits in one color.
  float far = max(narrowPalette(), smoothstep(0.0, 0.3, uColorA.b - uColorA.r));
  fan += (part == 2 ? 0.5 : part == 4 ? 0.42 : 0.0) * far;
  return vivid(max(hueTurn(c, fan), 0.0));
}

float litOrbit(int part) {
  return abs(float(part) - programme().w) < 0.5 ? 1.0 : 0.0;
}

#ifndef LAYER
// A thin bright line `d` away (in pixels): a hard core and a short glow.
float line(float d, float width) {
  return smoothstep(width + 1.0, width - 0.5, d) + 0.25 * exp(-d * 0.25);
}

void main() {
  highp vec2 p = centered();
  vec4 prog = programme();
  float sq = squash();
  mat2 plane = rot(prog.z);
  highp vec2 q = (p - sunAt()) * plane;
  q.y /= sq;
  float r = length(q);
  float rs = sunRadius();
  float scale = orbitScale();
  float hot = heat();
  float nova = supernova();
  float build = windUp();
  float sc = hasScore();

  // A pixel's size across the orbits, in the plane (worked out, not
  // fwidth: cheaper on the TV).
  vec2 radial = q / max(r, 1e-3);
  float pixel = 1.0 / (uRes.y * length(vec2(radial.x, radial.y * sq)));

  // Where this point is in the score: the beats to come round from the
  // now line, and the seconds.
  highp float around = (atan(q.y, q.x) - NOW) * spinSign();
  around = around - TAU * floor(around / TAU);
  highp float beats = around / (TAU * SWEEP) * lookBeats();
  highp float ahead = beats * beatSec();
  // New bodies come in over the stretch behind the now line.
  float horizon = smoothstep(lookBeats() / SWEEP, lookBeats(), beats) * smoothstep(AHEAD + 0.3, AHEAD - 0.5, ahead);

  // The gas: the spectrum to come, laid out like the score, low notes
  // near the sun and high ones out, each band its own hue.
  float band = clamp((r - rs) / (0.95 * scale), 0.0, 1.0);
  float fut = sc > 0.5 ? futureSpectrum(band, clamp(ahead, 0.0, 5.4)) : history(band, clamp(ahead / AHEAD, 0.0, 1.0));
  vec2 n = fbm2(q * 2.2 + vec2(0.0, uSeed * 7.0));
  float section = hash12(vec2(uSection + 3.7, 1.9));
  // Clearly lit or dark, never a dim middle, and cooled toward violet and
  // magenta (a dim warm hue is mud; the warm hues are the bodies'). The
  // stretch behind the now line shows the farthest future, so the disc
  // never has a gap.
  float density = smoothstep(0.15, 0.85, fut) * (0.55 + 0.45 * n.y);
  vec3 gasHue = vivid(mixVivid(pal(band * 0.9 + n.x * 0.3 + section), mix(vec3(0.35, 0.1, 1.0), vec3(1.0, 0.1, 0.65), band), 0.8 - 0.3 * density));
  // A backdrop: dim among the drum orbits so the bodies read, fuller out
  // past the lead's band.
  float lift = (0.13 + 0.05 * hot + 0.12 * build + 0.1 * afterLanding()) * (1.0 + 0.3 * uBass)
    * (0.35 + 0.65 * smoothstep(orbitOf(1, 0.0), orbitOf(4, 0.6), r));
  // On a landing the gas goes near black for the shell's first beats, so
  // the flash lifts only the shell, the bodies and the sun.
  float hush = 1.0 - 0.92 * max(uDrop, smoothstep(0.0, 0.15, uCueLanded)) * smoothstep(0.25, 0.0, sinceLanding());
  vec3 ground = vec3(0.02, 0.01, 0.07) * (0.75 + 0.5 * n.x);
  vec3 color = (ground + gasHue * density * lift * smoothstep(rs, rs + 0.05, r) * smoothstep(2.8, 1.3, r)) * hush;
#ifdef FILM
  // Stars.
  highp vec2 sg = p * 90.0;
  highp vec2 cell = floor(sg);
  vec4 rnd = texelFetch(uNoise, (ivec2(cell) + ivec2(uSeed * 97.0)) & 255, 0);
  float star = smoothstep(0.1, 0.0, length(fract(sg) - 0.5 - (rnd.gb - 0.5) * 0.6)) * step(0.9, rnd.r);
  color += mix(vec3(1.0), partColor(2), 0.5) * star * 0.35 * fract(rnd.r * 37.0);
#endif

  float outside = smoothstep(rs, rs + 2.0 * pixel, r);
  // The orbits, each in its part's color (the programme's lit one bright),
  // with a tick for every beat to come and a longer one on each bar.
  highp float beatPhase = beats + fract(uBeats);
  float tickD = abs(fract(beatPhase + 0.5) - 0.5) * (TAU * SWEEP / lookBeats()) * r / pixel;
  float onBar = step(mod(floor(beatPhase + 0.5) + floor(uBeats), 4.0), 0.5);
  vec3 orbits = vec3(0.0);
  for (int part = 0; part < 4; part++) {
    float ro = orbitOf(part, 0.0);
    float d = abs(r - ro) / pixel;
    if (d < 40.0) {
      float lit = 0.5 + 0.5 * litOrbit(part) + 0.3 * build;
      // An unlit orbit leans violet rather than dimming (a dim yellow is
      // olive).
      vec3 hue = vivid(mixVivid(partColor(part), vec3(0.4, 0.15, 1.0), 0.55 * (1.0 - litOrbit(part))));
      orbits += hue * line(d, 1.2) * lit * 0.55 * (0.4 + 0.6 * horizon);
      float tickLen = mix(5.0, 12.0, onBar);
      orbits += hue * smoothstep(tickLen, tickLen - 1.0, d) * smoothstep(1.6, 0.6, tickD) * (0.35 + 0.5 * onBar) * lit * horizon;
    }
  }
  // The lead's band: its two edges, faint.
  float leadIn = orbitOf(4, 0.0);
  float leadOut = orbitOf(4, 1.0);
  orbits += partColor(4) * 0.18 * (line(abs(r - leadIn) / pixel, 0.6) + line(abs(r - leadOut) / pixel, 0.6))
    * (0.5 + 0.5 * litOrbit(4)) * horizon;

  // The bass: a ribbon round its orbit as thick as the bass to come.
  float bass = sc > 0.5 ? score(SCORE_BASS, clamp(ahead, 0.0, 5.9)) : uBass * smoothstep(1.0, 0.0, beats);
  float bassR = orbitOf(3, 0.0);
  float thick = (0.002 + 0.032 * bass * bass * bass) * scale;
  float bd = abs(r - bassR);
  float ribbon = smoothstep(thick + pixel, thick - pixel, bd) * horizon * step(0.08, bass);
  float halo = exp(-max(bd - thick, 0.0) / (0.01 + 0.03 * bass * bass)) * bass * bass * horizon;
  vec3 bassHue = partColor(3);
  orbits += bassHue * (ribbon * (0.3 + 0.6 * bass) + halo * 0.25);

  // The now line, from the sun's edge out past the lead's band; it burns
  // brighter as each part fires on it.
  highp vec2 nowDir = vec2(cos(NOW), sin(NOW));
  float along = dot(q, nowDir);
  float across = abs(q.x * nowDir.y - q.y * nowDir.x) / pixel;
  float nowSpan = step(rs, along) * smoothstep(leadOut + 0.08, leadOut + 0.02, along);
  float fire = 0.6 + 0.5 * max(uHit, max(uSnare, uHat));
  vec3 nowColor = mix(partColor(1), vec3(1.0), 0.6);
  float flare = 2.2 + 14.0 * uSnare * uSnare;
  orbits += mix(nowColor, vec3(1.0, 0.95, 0.7), uSnare) * nowSpan * (smoothstep(flare, flare - 1.4, across) * fire + (0.2 + 0.4 * uSnare) * exp(-across * 0.12));

  // A kick just heard: a thin shock ring out along the orbits, in the
  // kicks' color.
  float front = rs + (1.0 - uHit) * 0.9 * scale;
  orbits += partColor(0) * smoothstep(3.0 * pixel, 0.0, abs(r - front)) * uHit * uHit * 0.8;

  color = color + orbits * outside;

  // The sun: the cover on a sphere, with a corona (worked out only near
  // it). The cover stays itself, never washed to white.
  highp vec2 ds = p - sunAt();
  float dr = length(ds);
  float disc = 0.0;
  if (dr < rs + 0.2) {
    vec2 sp = ds / rs;
    float z = sqrt(max(1.0 - dot(sp, sp), 0.0));
    highp vec2 suv = 0.5 + 0.5 * sp / (0.55 + 0.45 * z);
    vec3 surface = saturate3(cover(suv), 1.2) * (0.5 + 0.5 * z);
    float limb = 1.0 - z;
    surface += partColor(0) * limb * limb * limb * 0.8;
    disc = smoothstep(rs, rs - 2.0 / uRes.y, dr);
    float rays = fbm(ds / max(dr, 1e-3) * 1.7 + vec2(dr * 3.0 - uTime * 0.2, uSeed * 9.0));
    float edge = max(dr - rs, 0.0) / 0.06;
    float corona = exp(-edge * 3.0) * (0.5 + 0.7 * rays * rays) * (0.6 + 0.5 * uBass + 0.4 * uHit);
    corona *= smoothstep(rs + 0.2, rs + 0.1, dr);
    color = mix(color + partColor(0) * corona * (1.0 - disc), surface, disc);
  }

  // The landing's supernova: a saturated shell thrown out from the sun
  // with a white-hot rim, torn into filaments, over two bars.
  if (nova > 0.003) {
    float shellR = rs + sinceLanding() * 1.6 + 0.03;
    vec2 fil = fbm2(ds / max(dr, 1e-3) * 2.5 + dr * 2.0 + uSeed * 3.0);
    float shell = exp(-abs(dr - shellR) * (24.0 + 26.0 * fil.x));
    float rim = exp(-abs(dr - shellR + 0.012) * 110.0);
    vec3 fireColor = vivid(mixVivid(uColorF, uColorE, fil.y)) * shell * (0.6 + 1.2 * fil.x * fil.x)
      + mix(partColor(0), vec3(1.0), 0.6) * rim * 0.8;
    color += fireColor * nova * (1.0 - disc);
  }

  // A stop freezes the picture.
  if (uStop > 0.01) {
    vec3 prev = texture(uPrev, vUv).rgb;
    color = mix(color, prev, 0.97 * uStop);
  }
  fragColor = vec4(color, 1.0);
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
  // 1 on a lead note's first row, less along the rest of it.
  float accent;
  float seed;
};

Body bodyAt(int instrument, int row) {
  Body b;
  float column = instrument == 0 ? SCORE_KICK
    : instrument == 1 ? SCORE_SNARE
    : instrument == 2 ? SCORE_HAT : SCORE_MELODY;
  float v = scoreTexel(column, row);
  float before = scoreTexel(column, row - 1);
  b.ahead = (float(row) - uScoreBehind - uScoreShift - 0.5) / max(uScoreRate, 1.0);
  b.strength = v;
  b.pitch = 0.0;
  b.accent = 1.0;
  if (instrument < 3) {
    b.on = v > 0.1 && v > before * 1.25 + 0.04;
  } else {
    // Every fourth row of a sung note is a gem, its first a big one, so
    // the band holds the lead's line.
    bool first = before == 0.0 || abs(v - before) > 0.02;
    b.on = v > 0.0 && (first || (row & 3) == 0) && scoreTexel(SCORE_LEAD, row) > 0.2;
    b.accent = first ? 1.0 : 0.45;
    b.pitch = v;
    b.strength = scoreTexel(SCORE_LEAD, row);
  }
  float inSweep = lookBeats() * beatSec() / SWEEP;
  b.on = b.on && hasScore() > 0.5 && b.ahead < min(AHEAD + 0.3, inSweep) && b.ahead > -0.45;
  b.seed = hash12(vec2(float(row) * 1.37 + float(instrument) * 31.0, v * 97.0));
  return b;
}

// Where a body `ahead` seconds out sits on its orbit, in the plane.
highp vec2 bodyPlane(int instrument, float pitch, highp float ahead) {
  highp float angle = angleAt(ahead);
  return orbitOf(instrument == 3 ? 4 : instrument, pitch) * vec2(cos(angle), sin(angle));
}
#endif
