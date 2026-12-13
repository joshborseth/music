// SKYLINE: flying low over an endless neon city at night, under a huge
// low moon that is the album cover. The city is the music still to come:
// a row of towers for every half beat, each as tall as the song's
// spectrum will be when you fly over it (the score), so a drop shows on
// the horizon as a wall of skyscrapers. The camera glides one block a
// beat down the avenue, banking on the bar; it rides up and down with the
// melody and dips on the bass.
//
// The kick fires the red beacons on the towers it lands on and runs a
// light up every tower's windows; the snare swings searchlights across
// the sky; the hats strobe the street lights down the avenue in turn. A
// change of chord sends a new colour through the roofs toward the
// horizon. A build lifts the camera until the whole city is in view,
// turning, and tips it nose down in the last two seconds; the landing
// dives into the avenue, every window hot and every tower at full height.
//
// This file is the sky, the moon, the far skyline, and the wet streets
// (their reflections read the last frame, mirrored); the towers
// (`skyline.vert`) and the beacons and searchlights (`skyline_lights.vert`)
// are layers drawn on top, sharing the camera and the city's plan below.
// Without a score the city shows the spectrum just heard instead.

// The city's plan, in world units: x across (the avenue at 0), y up, z
// ahead. A lot every LOT along and across; a cross street every block
// (two lots), which the camera passes on every beat.
const highp float LOT = 0.5;
// Rows of lots drawn ahead, lots each side of the avenue, and boxes a lot
// (`scenes.rs` draws `18 * BOXES * ROWS * 2 * SIDE` vertices): a film is
// deep and dense, two towers a lot with setbacks and spires; the TV draws
// a shallower city, one box a lot, and the far skyline stands in.
#ifdef FILM
const int ROWS = 32;
const int SIDE = 14;
const int BOXES = 6;
#else
const int ROWS = 14;
const int SIDE = 10;
const int BOXES = 1;
#endif
// Street lamps down the avenue, half each side.
const int LAMPS = 2 * ROWS;
const float AVENUE = 0.6;
const float NEAR_PLANE = 0.1;
const float FAR_PLANE = 60.0;
const float FOCAL = 0.85;
// Street lamps' heads are drawn after the beacons, and after them the
// melody's ribbon: this many lights, a quarter beat apart.
const int MELODY = 48;
// Where now stands: the row this far ahead (in blocks) is heard as it
// plays, so its kick fires in view.
const highp float NOW_AHEAD = 1.5;
// How many blocks a landing's dive throws the camera forward.
const highp float DIVE = 10.0;

struct Cam {
  highp vec3 pos;
  highp vec3 right;
  highp vec3 up;
  highp vec3 fwd;
};

// How hard the kick hits the picture: what lunges the camera, widens the
// view, and slams the nearest towers up. Softer in calm music.
float kickHit() {
  return max(uHit, uKick * (0.45 + 0.55 * uIntensity));
}

// The lens: wider on the kick.
float focal() {
  return FOCAL * (1.0 - 0.2 * kickHit());
}

// How hard a landing is still hitting, 1 on its frame and falling away
// over two bars: a drop, or a quieter landing (`uCueLanded`).
float landing() {
  float bars = max(uBeatSeconds, 0.25) * 8.0;
  return max(uDrop, uCueLanded * exp(-uCueSince / bars * 1.6));
}

// Where now is along the avenue: one block a beat, and a dive's rush on
// a landing.
highp float timeZ() {
  highp float d = landing();
  return uBeats + DIVE * (1.0 - d * d);
}

// How far down the avenue the camera is: where now is, and a lunge
// forward on each kick that eases back.
highp float cityZ() {
  return timeZ() + 0.5 * kickHit();
}

// The build, only while one is under way.
float building() {
  return uCueBuild * step(uCueIn, 60.0);
}

float hash11f(highp float x) {
  return hash12(vec2(x, uSeed * 13.0 + 1.7));
}

Cam camera() {
  highp float beats = uBeats;
  float build = building();
  float lead = smoothstep(0.1, 0.5, uLead);
  float melody = mix(0.45, uMelody, lead);
  // Last two seconds of a build: nose down.
  float tip = build * smoothstep(2.0, 0.2, uCueIn);
  float land = landing();
  float dive = land * land;
  dive *= dive;
  // Calm music flies high and slow over the roofs; busy music low and fast.
  float alt = 2.5 - 0.9 * uIntensity + 1.2 * melody - 0.45 * uBass * (0.3 + 0.7 * uHit)
    + 0.25 * uIntensity * uHit;
  alt += 6.5 * build * build;
  alt += 3.0 * dive * land * land;
  alt = max(alt, 0.16);
  float pitch = -0.02 - 0.06 * alt - 0.25 * build - 0.75 * tip - 1.0 * dive;
  highp float bank = sin(PI * beats / 4.0 + uSeed * 6.0);
  float yaw = 0.05 * bank + build * build * 0.9 * sin(beats * TAU / 48.0 + uSeed * 9.0);
  // Banking harder, and kicked sideways on the beat, in busy music.
  float busy = uIntensity * uIntensity;
  // The rocking is a parabola for a sine, and the roll and yaw small
  // enough for series: this runs at every pixel of the sky and streets.
  float ph = float(fract(beats / 2.0)) * 2.0 - 1.0;
  float roll = (0.03 + 0.12 * busy) * bank * (1.0 - 0.5 * build)
    - 0.4 * busy * ph * (1.0 - abs(ph)) * (1.0 - build);
  Cam c;
  // cityZ(), with the landing already in hand.
  highp float z = beats + DIVE * (1.0 - land * land) + 0.5 * kickHit();
  // The camera's line down the avenue moves to a new lane each phrase.
  highp float phr = beats / 16.0;
  float lane = mix(hash11f(floor(phr)), hash11f(floor(phr) + 1.0), smoothstep(0.8, 1.0, float(fract(phr))));
  c.pos = vec3(-(0.1 + 0.25 * uIntensity) * cos(PI * beats / 4.0 + uSeed * 6.0) + (lane - 0.5) * 0.5,
    alt + (lane - 0.5) * 0.6 * (1.0 - build), z);
  // The yaw stays under a radian, so its series will do.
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

// The palette's colour nearest crimson or magenta, at full strength: the
// night's own hue, which a build's sky and the asphalt lean to (a cover's
// deep shade can be olive or brown).
vec3 nightHue() {
  vec3 best = uPalette[0];
  float top = -9.0;
  for (int i = 0; i < 4; i++) {
    vec3 p = uPalette[i] / max(peakOf3(uPalette[i]), 0.05);
    float s = peakOf3(p) - min(p.r, min(p.g, p.b)) + 0.6 * (p.r + p.b - 2.0 * p.g);
    if (s > top) {
      top = s;
      best = p;
    }
  }
  return saturate3(best, 1.5);
}

// The haze the city fades into: the sky at the horizon. Through a build
// it deepens to the anchor's deep shade, more saturated as it winds up.
vec3 fogColor() {
  vec3 haze = saturate3(mixVivid(uColorC, uColorD, 0.35) * 0.2 + uColorDeep * 0.22, 1.5);
  // Leaned toward violet, so no cover gives a brown night.
  haze = mix(haze, vec3(0.16, 0.03, 0.3) * (0.5 + peakOf3(haze)), 0.35);
  // A build deepens the sky to the night's own hue.
  float b = building();
  if (b <= 0.0) return haze;
  // Dark, only tinted: the window rows being swept carry the colour.
  vec3 deep = nightHue() * 0.2;
  return mix(haze, deep, b);
}

// How far into the haze, by distance; the city is deeper from high up.
float fogAt(highp float dist, highp float alt) {
  float f = smoothstep(2.5, 14.7 + alt * 0.4, float(dist));
  return f * f * (3.0 - 2.0 * f);
}

// The moon's direction: low and a little right of ahead, higher in busy
// music so the towers of a drop don't hide it.
vec3 moonDir() {
  return normalize(vec3(0.22, 0.11 + 0.1 * uIntensity, 1.0));
}

// The x range of lot `k` (0 by the avenue) on the right; a side street
// every three lots.
highp vec2 lotX(float k) {
  highp float x0 = AVENUE + k * LOT + floor(k / 3.0) * 0.16;
  return vec2(x0, x0 + 0.38);
}

// The z range of lot row `row`: a cross street before each even row, an
// alley between the two of a block.
highp vec2 lotZ(highp float row) {
  highp float z0 = row * LOT;
  return mod(row, 2.0) < 0.5 ? vec2(z0 + 0.09, z0 + 0.46) : vec2(z0 + 0.04, z0 + 0.41);
}

// Seconds until the music at world depth `z` plays: the camera's row
// plus NOW_AHEAD is now, a block a beat.
highp float aheadOf(highp float z) {
  highp float beat = clamp(uBeatSeconds, 0.25, 1.2);
  return (z - timeZ() - NOW_AHEAD) * beat;
}

// What a tower reads from the music: its level (0 to 1), the kick due on
// its row, its band, and how many seconds until it plays.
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
    // Past the score's six seconds the city sleeps, and rises as the
    // music comes into reach.
    far = smoothstep(5.0, 6.0, float(ahead));
    r.kick = 0.0;
  } else {
    // No score: the city ahead is what was just heard.
    r.level = history(r.band, clamp(float(z - cityZ()) / (float(ROWS) * float(LOT)), 0.0, 1.0));
    r.kick = 0.0;
  }
  r.level = mix(r.level, 0.1, far);
  return r;
}

// One tower: the lot `k` out on `side` (-1 left, 1 right) of lot row
// `row`, and of the `subs` towers a film puts on a lot, number `sub`
// (one front, one behind). Its box, a hash of its own, whether the lot
// is built on, and what it reads from the music. `lotAt` works out the
// footprint alone (cheap, so empty lots and hidden faces stop there);
// `raise` reads the music and sets the height.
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
    highp float mid = 0.5 * (zr.x + zr.y);
    zr = sub == 0 ? vec2(zr.x, mid - 0.02) : vec2(mid + 0.02, zr.y);
  }
  t.hash = hash12(vec2(row * 2.0 + float(sub), k * side - 17.0));
  // Busier music builds on more lots; the avenue's front always.
#ifdef FILM
  float density = 0.5 + 0.45 * uEnergy + 0.5 * landing() + (k < 4.5 ? 1.0 : 0.0);
#else
  // The TV's smaller city: every lot built.
  float density = 1.0;
#endif
  t.built = step(hash12(vec2(row + 0.5, k * side + 90.0)), density);
  t.lo = vec3(xr.x, 0.0, zr.x);
  t.hi = vec3(xr.y, 0.0, zr.y);
  return t;
}

// The avenue's own two rows are the spectrum heard now, laid along the
// avenue: bass at the near end, treble far down it. The band of row
// `row` there (0 to 1; past 1 beyond the chart).
const float CHART = 4.0;
float avenueBand(highp float row) {
  return float(row * LOT - cityZ() - 0.6) / CHART;
}

// Which four-bar phrase this is, and how far into it: a verse's slow
// programme (the district lit, the camera's line) steps on each.
highp float phrase() {
  return floor(uBeats / 16.0);
}

// The kick due as the camera's NOW reaches row `row` (0 without a score).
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
  if (k < 0.5) {
    // The avenue's rows: a bar chart of the spectrum now, tall and plain,
    // bars far down the avenue drawn taller so they stay readable.
    // Each of a row's two towers its own band, so the chart is fine.
    float band = avenueBand(row) + float(sub) * 0.5 * LOT / CHART;
    float b01 = clamp(band, 0.0, 1.0);
    float now = hasScore() > 0.5
      ? mix(futureSpectrum(b01, 0.05), spectrum(b01), 0.5)
      : spectrum(b01);
    // Stretched, so neighbouring bars differ by several times.
    now = pow(smoothstep(0.15, 0.85, now), 1.6);
    float inChart = step(0.0, band) * step(band, 1.0);
    level = mix(level, now, inChart);
    t.music.band = clamp(band, 0.0, 1.0);
    t.music.level = level;
    float far = float(row * LOT - cityZ());
    float h = (0.06 + 1.9 * level) * (0.7 + 0.08 * max(far, 0.0));
    float near = 1.0 - smoothstep(1.5, 4.5, far);
    h += near * kickHit() * 0.9;
    float land = landing();
    h = mix(h, max(h, 1.3 + 1.6 * t.hash * t.hash), land * land * land);
    t.hi.y = inChart > 0.5 ? h : h * 0.7;
    return;
  }
  // The band's level and little else, so each row is a bar chart of the
  // spectrum to come (bass by the avenue, treble out at the edge) rolling
  // toward the camera; a rare skyscraper where the level is high.
  // The city behind lower, so the avenue's chart stands out.
  float slope = mix(0.8, 0.35, (k + 0.5) / float(SIDE));
  float h = (0.05 + 0.04 * t.hash
    + level * (0.25 + 1.25 * level) * (0.9 + 0.2 * t.hash)) * slope
    + 1.4 * level * level * step(0.96, t.hash) * step(5.5, k);
  // Low beside the avenue, so the chart's outline stands clear of it.
  h *= mix(0.45, 1.0, smoothstep(1.5, 6.0, k));
  // Breathing on the bass, so a groove keeps the city moving between kicks.
  h *= 0.85 + 0.3 * uBass;
  // The nearest rows crouch between kicks and slam up on each one, by a
  // clear height even in loud music.
  float near = 1.0 - smoothstep(1.5, 4.5, float(row * LOT - cityZ()));
  float kh = kickHit();
  h = h * mix(1.0, 0.6, near) + near * kh * (0.8 + 0.6 * t.hash);
  // A landing: every tower punches up to full height.
  float land = landing();
  h = mix(h, max(h, 1.3 + 1.6 * t.hash * t.hash), land * land * land);
  t.hi.y = h;
}

Tower towerAt(highp float row, float k, float side, int sub, int subs) {
  Tower t = lotAt(row, k, side, sub, subs);
  raise(t, row, k, side, sub);
  return t;
}

// Where world point `w` lands on the screen, as clip coordinates with a
// depth (the near and far planes above).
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

// The colour of a district's roofs: a hue a few blocks, and on a change
// of chord the next hue sweeps out from the camera toward the horizon.
vec3 districtHue(highp float row, float k, float side) {
  // Across the city the hue runs with the band, bass to treble, through
  // the palette's colours, the same on both sides: the city is a chart,
  // not a patchwork.
  float h = sqrt((k + 0.5) / float(SIDE)) * 0.8 + 0.12
    + 0.14 * hash12(vec2(floor(row / 4.0), floor(k / 3.0) + side * 7.0));
  // The avenue's chart: each bar its band's colour, bass to treble round
  // the palette, so every frame carries all its hues.
  highp float dz = row * LOT - cityZ();
  if (k < 0.5) {
    // The avenue's chart: warm bass near, cool treble far, in five steps
    // between the cover's warmest and coolest colours.
    float step5 = floor(clamp(avenueBand(row), 0.0, 0.99) * 5.0) / 4.0;
    vec3 warm = uPalette[0], cool = uPalette[0];
    float wv = -9.0, cv = -9.0;
    for (int i = 0; i < 4; i++) {
      vec3 p = uPalette[i] / max(peakOf3(uPalette[i]), 0.05);
      float w = p.r - p.b + 0.3 * p.g;
      if (w > wv) { wv = w; warm = p; }
      if (-w > cv) { cv = -w; cool = p; }
    }
    vec3 bar = mixVivid(saturate3(warm, 1.4), saturate3(cool, 1.4), step5);
    return mix(bar, mixVivid(bar, cool, 0.5), step(0.03, uChordChange) * smoothstep(1.5, 0.0, abs(float(dz) - (1.0 - uChordChange) * 20.0)));
  }
  float front = (1.0 - uChordChange) * 20.0;
  float sweep = step(0.03, uChordChange) * smoothstep(1.5, 0.0, abs(float(dz) - front));
  return mixVivid(pal(h), pal(h + 0.25), sweep) * (1.0 + 1.5 * sweep);
}

// How lit street lamp `i` (a lamp a lot down each side of the avenue)
// is: always a little, and on the hats a strobe running down the avenue,
// two lamps a sixteenth.
float lampLight(highp float i) {
  highp float runner = floor(uBeats * 4.0);
  float seq = step(mod(i - runner * 2.0, 8.0), 1.5);
  return 0.25 + uHat * (1.2 + 2.2 * seq) + 0.2 * uHit;
}

#ifndef LAYER

// The sky above the horizon: deep overhead to the haze, a band of the
// second colour, clouds, the cover as the moon, and the far skyline.
vec3 sky(highp vec3 d, vec3 fog) {
  float up = float(d.y);
  // Round the horizon, fixed in the world.
  highp float az = atan(d.x, d.z);
  // A deep night overhead, the haze's colour only low down.
  vec3 zenith = mix(uColorDeep * 0.22, vec3(0.05, 0.01, 0.12), 0.5) + nightHue() * 0.03;
  vec3 col = mix(fog * 1.1, zenith, smoothstep(0.0, 0.22, up));
  col += glowIn(0.55, uColorD) * 0.35 * exp(-up * 14.0);

#ifdef FILM
  // Stars, sparse.
  {
    highp vec2 sp = vec2(az, up) * 260.0;
    highp vec2 cell = floor(sp);
    float star = hash12(cell + 17.0);
    vec2 off = fract(sp) - 0.5 - (vec2(hash12(cell + 3.1), hash12(cell + 9.7)) - 0.5) * 0.6;
    float twinkle = 0.6 + 0.4 * sin(float(uTime) * 3.0 + star * 50.0);
    col += uColorHot * step(0.985, star) * exp(-dot(off, off) * 40.0) * twinkle
      * smoothstep(0.06, 0.3, up) * 0.8;
  }
  col += uColorE * 0.08 * exp(-abs(up - 0.18) * 9.0);
#endif

  // Clouds: thin streaks drifting.
  highp vec2 cuv = vec2(az * 2.2 + uTime * 0.01, up * 16.0 + uSeed * 5.0);
  float cloud = smoothstep(0.52, 0.8, fbm(cuv)) * smoothstep(0.02, 0.1, up) * (1.0 - smoothstep(0.3, 0.5, up));

  // The moon: the cover, a disc, hazy low down, with a halo.
  vec3 md = moonDir();
  highp vec3 mr = normalize(vec3(md.z, 0.0, -md.x));
  highp vec3 mu = cross(md, mr);
  highp vec2 mp = vec2(dot(d, mr), dot(d, mu));
  float facing = step(0.0, dot(d, md));
  float radius = 0.19;
  float ang = length(mp);
  float disc = smoothstep(radius, radius - 0.008, ang) * facing;
  vec3 rimHue = mixVivid(uColorA, nightHue(), 0.4);
  if (disc > 0.0) {
    vec3 art = cover(mp / (2.0 * radius) + 0.5);
    // Its contrast stretched and its colours pushed hard, so a pale or
    // dull cover still shows its picture in neon; the shadows go to the
    // palette's deep shade, not black.
    // Stretched about the cover's own middle grey (five samples), so a
    // pale cover and a dark one both span dark to light.
    vec3 mean = (cover(vec2(0.5)) + cover(vec2(0.25)) + cover(vec2(0.75))
      + cover(vec2(0.25, 0.75)) + cover(vec2(0.75, 0.25))) * 0.2;
    vec3 lifted = clamp((art - mean) * 2.6 + 0.5, 0.0, 1.0);
    float lum = dot(lifted, vec3(0.299, 0.587, 0.114));
    float chroma = peakOf3(art) - min(art.r, min(art.g, art.b));
    vec3 vivid = saturate3(lifted, 2.0 + 2.0 * (1.0 - smoothstep(0.05, 0.3, chroma)));
    // A grey cover takes the palette's hues by its light.
    float tone = smoothstep(0.2, 0.85, lum);
    vec3 duo = mix(nightHue() * 0.25, saturate3(rimHue, 1.6) * 0.95, tone)
      + uColorHot * 0.3 * smoothstep(0.8, 1.0, tone);
    vec3 moon = mix(duo, vivid, clamp(chroma * 3.0, 0.35, 0.85));
    // Lifted well clear of the sky: its darkest parts a dim rim colour.
    moon = max(moon, saturate3(rimHue, 1.4) * 0.3) * (1.05 + 0.2 * uBass) / max(1.0, peakOf3(moon) * 1.05);
    col = mix(col, moon, disc);
  }
  // A hot rim, and a halo that swells with the bass.
  float edgeD = (ang - radius) * 140.0;
  col += saturate3(rimHue, 1.5) * exp(-edgeD * edgeD) * facing * (0.9 + 0.6 * uBass);
  float halo = exp(-max(ang - radius, 0.0) * (16.0 - 6.0 * uBass)) * facing * (1.0 - disc);
  col += glowIn(0.6, rimHue) * halo * (0.25 + 0.45 * uBass);
  col = mix(col, mix(fog * 1.6, uColorHot, 0.25 + 0.5 * halo), cloud * 0.55);

  // The far skyline past the city's lots: a silhouette on the horizon.
  highp float sx = az * 90.0;
  float tower = hash12(vec2(floor(sx), 4.0));
  float sil = (0.006 + 0.03 * tower * tower + 0.02 * step(0.92, tower)) * (1.0 + 0.8 * uEnergy + 1.2 * uDrop);
  if (up < sil + 0.004) {
    vec3 farCity = fog * 0.75;
#ifdef FILM
    // Windows pricked in it, and its roofs' edges lit.
    highp vec2 wg = vec2(sx * 6.0, up * 900.0);
    float win = step(0.72, hash12(floor(wg) + floor(sx) * 3.0)) * step(0.3, fract(wg.x)) * step(0.35, fract(wg.y));
    farCity += mix(uColorHot, uColorE, 0.35) * win * 0.35 * (0.6 + 0.6 * uEnergy);
    col += pal(tower * 0.9) * 0.6 * smoothstep(0.004, 0.0, abs(up - sil));
#endif
    col = up < sil ? farCity : col;
  }
  return col;
}

// The streets below: wet asphalt, the lots' kerbs lit, what stands above
// mirrored in it, the avenue's traffic and street lights, then the haze.
vec3 streets(Cam c, highp vec3 d, vec3 fog) {
  highp float t = c.pos.y / max(-d.y, 1e-4);
  highp float gx = c.pos.x + d.x * t;
  highp float gz = c.pos.z + d.z * t;
  float fogF = fogAt(t, c.pos.y);
  if (fogF > 0.995) return fog;
  vec3 ground = uColorDeep * 0.15 + nightHue() * 0.04 + fog * 0.08;
  float ax = float(abs(gx));
  // The lots: kerbs lit in the district's hue (a film), or an accent.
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
  vec3 district = mod(float(k), 2.0) < 0.5 ? uColorD : uColorE;
#endif
  ground = mix(ground, uColorDeep * 0.6 + district * 0.05, lot);
  ground += district * edge * 0.25;

  // Reflections: what stands above, mirrored in the wet street, read from
  // the last frame and smeared down it.
  highp vec3 m = vec3(d.x, -d.y, d.z);
  highp float mz = dot(m, c.fwd);
  if (mz > 0.05) {
    highp float aspect = uRes.x / uRes.y;
    highp vec2 mp2 = vec2(dot(m, c.right), dot(m, c.up)) * focal() / mz;
    highp vec2 ruv = vec2(mp2.x / aspect, mp2.y) + 0.5;
    // The puddles ripple out from each kick, a ring at a time.
    float ring = float(gz - c.pos.z) - 1.0 - 6.0 * (1.0 - kickHit());
    ruv.x += sin(ring * 9.0) * exp(-ring * ring * 2.0) * 0.02 * kickHit();
    vec3 refl = vec3(0.0);
#ifdef FILM
    // Smeared down the street into long streaks, as on wet asphalt.
    float ripple = noise(vec2(gx * 14.0, gz * 0.8)) - 0.5;
    ruv.x += ripple * 0.004;
    for (int i = 0; i < 6; i++) {
      refl += texture(uPrev, ruv + vec2(0.0, float(i) * 0.03)).rgb;
    }
    refl /= 6.0;
#else
    refl = texture(uPrev, ruv + vec2(0.0, 0.02)).rgb;
#endif
    float graze = 1.0 - min(float(-d.y) * 2.0, 1.0);
    float fresnel = 0.45 + 0.55 * graze * graze;
    // Not in a landing's dive, where the gaps between towers stay black.
    ground += refl * fresnel * mix(1.1, 0.3, lot) * (1.0 - 0.85 * landing());
  }

  if (ax < AVENUE + 0.1) {
    // The avenue: lane lines, and traffic as streaks of light, head
    // lights coming on the left, tail lights going on the right.
    float dash = step(0.5, fract(float(gz) * 2.0));
    ground += uColorE * 0.25 * dash * exp(-ax * ax * 12000.0);
    float laneX = float(gx) / 0.17 + 2.0;
    float lane = clamp(floor(laneX), 0.0, 3.0);
    float across = (laneX - lane - 0.5) * 0.17;
    float toward = lane < 1.5 ? 1.0 : -1.0;
    highp float flow = gz * 0.9 + lane * 0.37 + toward * uTime * (1.4 + 1.2 * uEnergy);
    // Long trails of light, brighter on the hats.
    float car = smoothstep(0.45, 0.97, float(fract(flow)));
    car *= car;
    vec3 lamp = toward > 0.0 ? uColorHot : mixVivid(uColorE, uColorF, 0.3);
    ground += lamp * car * exp(-across * across * 3000.0) * (0.7 + 0.6 * uEnergy + 1.5 * uHat) * step(ax, AVENUE);
    // The towers on the nearer kerb mirrored across the wet avenue: the
    // last frame read where that tower stands, as high above its foot as
    // this point is out from the kerb, rippled on the kick.
    {
      float sgn = gx < 0.0 ? -1.0 : 1.0;
      float out_ = AVENUE - ax;
      highp vec3 up = vec3(sgn * (AVENUE + 0.19), 0.05 + out_ * 1.4, gz + 0.1 * sin(float(gz) * 7.0 + float(uTime) * 3.0) * kickHit());
      highp vec4 pc = project(c, up);
      if (pc.w > NEAR_PLANE && out_ > 0.0) {
        highp vec2 tuv = pc.xy / pc.w * 0.5 + 0.5;
        vec3 mirror = texture(uPrev, tuv).rgb;
#ifdef FILM
        mirror = 0.5 * mirror + 0.5 * texture(uPrev, tuv + vec2(0.0, 0.02)).rgb;
#endif
        ground += saturate3(mirror, 1.3) * exp(-out_ * 1.6) * 0.75 * (1.0 - 0.8 * landing());
      }
    }
    // The towers along the kerb mirrored as streaks of their own hue,
    // flickering with their windows, from the kerb into the avenue.
    float fromKerb = AVENUE - ax;
    highp float lotRow = floor(gz / LOT);
    float streak = step(0.45, hash12(vec2(lotRow, floor(ax * 40.0) + (gx < 0.0 ? 50.0 : 0.0))));
    ground += saturate3(district, 1.4) * streak * exp(-fromKerb * 3.5) * 0.85 * step(0.0, fromKerb)
      * (1.0 - 0.7 * landing());
    // Neon along both kerbs, in the district's hue.
    float kerb = ax - (AVENUE - 0.015);
    ground += district * exp(-kerb * kerb * 40000.0) * 0.9;
    // The hats send a bar of light across the whole avenue, racing away
    // from the camera.
    float pulse = fract(float(gz - c.pos.z) * 0.5 - float(fract(uBeats * 2.0)));
    ground += mix(saturate3(mixVivid(uColorF, uColorHot, 0.3), 1.4), vec3(1.0), 0.5)
      * smoothstep(0.7, 0.92, pulse) * smoothstep(0.15, 0.5, uHat) * 3.5 * step(ax, AVENUE + 0.02);
    // The street lights: a pool under each, strobing with the hats.
    highp float li = floor(gz / LOT + 0.5);
    vec2 lampD = vec2(ax - (AVENUE - 0.04), float(gz - li * LOT)) * vec2(1.0, 0.35);
    ground += mixVivid(uColorHot, uColorF, 0.45) * exp(-dot(lampD, lampD) * 140.0) * lampLight(li);
  }

  // Past the drawn towers: a sea of low roofs, lights pricked in them.
  float beyond = max(
    smoothstep(float(lotX(float(SIDE)).x), float(lotX(float(SIDE)).x) + 0.5, ax),
    smoothstep(float(ROWS) * float(LOT) - 3.0, float(ROWS) * float(LOT) - 2.0, float(gz - c.pos.z)));
  highp vec2 cell = floor(vec2(gx, gz) * 5.0);
  float roofHash = hash12(cell);
  highp vec2 inCell = fract(vec2(gx, gz) * 5.0);
  float roofLit = step(0.8, roofHash) * step(0.25, float(min(inCell.x, inCell.y)));
#ifdef FILM
  vec3 roof = pal(hash12(cell + 2.0)) * 0.08;
#else
  vec3 roof = district * 0.06;
#endif
  ground += beyond * (roof + mix(uColorHot, uColorE, 0.3) * roofLit * 0.45);

  return mix(ground, fog, fogF);
}

void main() {
  highp vec2 p = centered();
  Cam c = camera();
  highp vec3 d = normalize(c.fwd * focal() + c.right * p.x + c.up * p.y);
  vec3 fog = fogColor();
  vec3 col = d.y >= 0.0 ? sky(d, fog) : streets(c, d, fog);
  // The stop: the lights go out.
  col *= 1.0 - 0.6 * uStop;
  fragColor = vec4(col, 1.0);
}

#endif
