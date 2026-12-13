// MARBLE: a marbler's bath at dusk, flown over low. The water is a sheet
// of the cover's own inks in bands, the cover itself floating in the
// middle, and the song works it a beat at a time in the marbler's moves:
// each kick drops a disc of ink (its rings and a three-lobed curl inside,
// a fine vein down every band) that pushes everything round it outward,
// lifts the water as it lands and sends a ripple out; every second beat a
// comb drags the sheet into feathers, back and forth, the dragged edges
// burning; every four bars a rake, every two an eddy. The next discs wait
// as faint rings where they will drop. The bass swells the waves, the
// lead's line runs across the water as a crest, hats glint off it.
//
// It is real water under a real camera: each pixel's ray meets the
// rippled surface (a few steps on its height), which is lit by a low sun
// ahead (a glint path toward the camera), reflects the sky at a grazing
// angle, and fades into the cover's deep tint far off. The camera circles
// the bath and cuts to a new side, on the downbeat, every eight bars and on each new
// part of the song; a build pulls it in low over a whirlpool opening in
// the middle, the sheet winding into it, faster as the landing nears; the
// landing throws the camera back and up as a great disc of ink bursts out
// of the middle in a swell of water.
//
// Nothing is kept from frame to frame. Every move is one of Jaffer's
// closed-form maps (a drop, a tine line, a turn) with an exact inverse, so
// a point of the water runs the inverses of the last moves, newest first,
// and takes the colour of whatever it lands on. The moves are a pure
// function of the beat and the part; each grows over its first beat and
// fades out over its last beats in the window, so none pops. Colour is a
// function of a smooth coordinate, smoothed over one pixel, and bands
// finer than a pixel (far off) fade to a wash. Every ink is one of the
// cover's swatches, lit by multiplying, never mixed with another hue.

#ifndef LAYER
#ifdef FILM
const int MOVES = 40;
const int HEIGHT_STEPS = 4;
const int RIPPLES = 3;
const int COMING = 4;
#else
const int MOVES = 3;
const int HEIGHT_STEPS = 1;
const int RIPPLES = 1;
const int COMING = 1;
#endif

// A random number, 0 to 1, for `n` (one texel of the noise, the same for
// every pixel, so it costs next to nothing).
vec2 chance(highp float n, int row) {
  return texelFetch(uNoise, ivec2(int(mod(n, 256.0)), row), 0).rg;
}

float easeOut(float t) {
  t = clamp(t, 0.0, 1.0);
  return 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t);
}

// The part's set of inks: six of the cover's swatches, in turn, every
// third a deep one. A ballad's are deeper still.
float gBallad;
float gTurn;
float gStride;
float gHeat;
// How much of the cover is grey (0 to 1), and its greyest swatch: a
// mostly black-and-white cover keeps its accent to one ink in six.
float gMono;
vec3 gNeutral;
vec3 gWash;
float gQuiet;
// 1 where the water's fine detail can show, 0 far off.
float gFine;
float chromaOf(vec3 c) {
  return max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
}
vec3 ink(float i) {
  // (The part also sets the stride through the set: every ink, every
  // other, or backward, so a chorus is laid in other pairings.)
  float n = mod(floor(i) * gStride + gTurn, 6.0);
  vec3 c;
  if (n < 0.5) c = uColorA;
  else if (n < 1.5) c = uColorD;
  else if (n < 2.5) c = uColorDeep * 0.8;
  else if (n < 3.5) c = uColorE;
  else if (n < 4.5) c = uColorF;
  else c = uColorB;
  // (A mostly grey cover: the anchor is its one accent, and the other
  // five inks are its greys, from paper white to black.)
  if (gMono > 0.0 && n > 0.5) {
    float level = n < 1.5 ? 1.35 : (n < 2.5 ? 0.1 : (n < 3.5 ? 0.6 : (n < 4.5 ? 1.0 : 0.25)));
    // (A ballad's greys are frost: mostly white and silver.)
    level = mix(level, n < 1.5 ? 1.45 : (n < 2.5 ? 0.3 : (n < 3.5 ? 0.95 : (n < 4.5 ? 1.25 : 0.6))), gBallad);
    c = mix(c, gNeutral * level, gMono);
  } else if (gMono > 0.0) {
    // (A ballad's accent stays muted, a bronze, not a gold.)
    // (A ballad's is mostly frost, the accent only a tint in it.)
    c = mix(c, gNeutral * 1.15, 0.7 * gMono * gBallad);
  }
  // A ballad: everything but the anchor sinks toward its own deep shade.
  if (gBallad > 0.0 && n > 0.5) c *= mix(1.0, 0.6, gBallad * (1.0 - gMono));
  // Through a build the light inks burn brighter, more as it nears.
  if (n < 0.5 || n > 2.5 && n < 4.5) c *= 1.0 + gHeat;
  return c;
}

// Bands of ink along `x` (one band per unit), each edge smoothed over one
// pixel, fading to a wash where they are finer than a pixel.
vec3 bands(highp float x, float offset) {
  highp float w = fwidth(x);
  highp float i = floor(x);
  float f = fract(x);
  vec3 a = ink(i + offset);
  vec3 b = ink(i + 1.0 + offset);
  // (A grey ballad's bands are frost, melting into each other.)
  highp float sw = max(w, 0.45 * gMono * gBallad);
  vec3 c = mix(a, b, smoothstep(1.0 - sw, 1.0, f));
#ifdef FILM
  c = mix(ink(i - 1.0 + offset), c, smoothstep(0.0, sw, f) * 0.5 + 0.5);
#endif
  // (Finer than a pixel: the anchor's deep shade, one hue, not the grey
  // the inks' mean would be.)
  return mix(c, gWash, smoothstep(0.2, 0.6, w));
}

// THE WATER's height at a point of the bath: the waves (swelled by the
// bass), the ripple and lift of the last kicks' drops, the furrows of the
// newest comb, the whirlpool of a build, the landing's swell, and the
// lead's crest.
float gSize;
float gWind;
float gSince;
float gBurstR;
float gCombA;
float gCombAge;
float gCombOff;
highp vec2 gCentre;
// The marbler's clock: the beats, held still over the last beat and a
// half before a landing.
highp float gBeats;
// The last kicks' drops, worked out once a pixel (not once a height):
// where (xy), the ring's radius now (z), how strong (w).
highp vec4 gRipple[3];
vec2 gLift[3];
float gWaveAmp;
highp float gPhase1;
highp float gPhase2;
void prepareWater() {
  gWaveAmp = (0.008 + 0.03 * uBass) * (1.0 - gQuiet);
  gPhase1 = mod(uTime * 1.3, TAU);
  gPhase2 = mod(uTime * 1.7, TAU);
  float kickEvery = gBallad > 0.5 ? 2.0 : 1.0;
  highp float last = floor(gBeats / kickEvery) * kickEvery;
  for (int i = 0; i < RIPPLES; i++) {
    highp float b = last - float(i) * kickEvery;
    float age = float(gBeats - b);
    vec2 hh = chance(b * 3.236 + uSection * 37.0, 1);
    vec2 hh2 = chance(b * 4.828 + uSection * 53.0, 2);
    float r = (0.1 + 0.09 * hh2.x) * gSize * mix(1.0, 1.5, gBallad);
        gRipple[i] = vec4(hh.x * 1.4 - 0.62, hh.y * 0.76 - 0.38, r + age * 0.3, 0.0);
    gRipple[i].w = exp(-age * 1.3) * (1.0 - gQuiet);
    gLift[i] = vec2(r, 0.08 * exp(-age * 4.0) * (1.0 - gQuiet));
  }
}
highp float water(highp vec2 q) {
  float h = gWaveAmp * (sin(dot(q, vec2(7.0, 3.0)) - gPhase1) + 0.6 * sin(dot(q, vec2(-4.0, 9.0)) + gPhase2));
  for (int i = 0; i < RIPPLES; i++) {
    float d = length(q - gRipple[i].xy);
    float x = (d - gRipple[i].z) / 0.035;
#ifdef FILM
    h += 0.03 * exp(-x * x) * cos(x * 2.5) * gRipple[i].w;
#else
    // (Live: the same ring, a crest between two troughs, in polynomials.)
    float k = max(1.0 - x * x * 0.25, 0.0);
    h += 0.03 * k * k * (1.0 - 1.5 * x * x) * gRipple[i].w;
#endif
    // (The drop lifts the water inside the disc as it lands.)
    float r = gLift[i].x;
    h += gLift[i].y * max(1.0 - d * d / (r * r), 0.0);
  }
  // The newest comb's tines leave furrows that settle.
#ifdef FILM
  if (gCombAge < 1.5) {
    vec2 n = vec2(-sin(gCombA), cos(gCombA));
    float across = dot(q - gCentre, n) / 0.07 - gCombOff;
    float window = 1.0 - smoothstep(3.5, 4.5, abs(across));
    h -= 0.012 * window * (1.0 - gCombAge / 1.5) * (0.5 + 0.5 * cos(TAU * across)) * (1.0 - gQuiet) * gFine;
  }
#endif
  float dc = length(q - gCentre);
  if (gWind > 0.0) h -= 0.16 * gWind * exp(-dc * dc * 9.0);
  if (gSince < 3.0) {
    float s = gSince;
    float rr = max(gBurstR * 1.3, 0.05);
    float dome = max(1.0 - dc * dc / (rr * rr), 0.0);
    h += 0.28 * exp(-s * 1.2) * dome * dome;
    // (The shock ring races out to the edges of the frame.)
    float x = (dc - gBurstR - s * 1.6) / 0.06;
    h += 0.07 * exp(-x * x) * exp(-s * 0.6);
  }
  float crest = (dot(q - gCentre, vec2(cos(gCombA), sin(gCombA))) - (uMelody - 0.5) * 0.8) / 0.06;
  float ck = max(1.0 - crest * crest * 0.25, 0.0);
  h += 0.05 * uLead * ck * ck * (1.0 - gQuiet);
  return h;
}

// THE SKY is the cover itself, vast and dim, its foot at the horizon,
// lit toward the low sun.
vec2 gFwdH;
vec2 gRtH;
vec3 skyAt(vec3 d, vec3 sun, float disc) {
  float az = atan(dot(d.xz, gRtH), dot(d.xz, gFwdH));
  float el = max(d.y, 0.0);
  highp vec2 uv = vec2(0.5 + az * 0.7, 0.08 + el * 1.6);
#ifdef FILM
  vec3 c = mix(uColorDeep, cover(uv), uHasCover);
#else
  // (Live: the sky is the cover's deep tint and its anchor's glow low
  // down, not the cover itself.)
  vec3 c = uColorDeep * 1.4 + uColorB * 0.5 * (1.0 - clamp(el * 4.0, 0.0, 1.0));
#endif
  vec3 sky = c * mix(0.5, 0.2, clamp(el * 3.0, 0.0, 1.0)) + uColorDeep * 0.3;
  // (A grey ballad's sky is frost: the cover's own grey, pale, no picture.)
  sky = mix(sky, gNeutral * mix(1.3, 0.75, clamp(el * 3.0, 0.0, 1.0)), gMono * gBallad);
  float toSun = max(dot(d, sun), 0.0);
  float s2 = toSun * toSun, s4 = s2 * s2, s8 = s4 * s4, s16 = s8 * s8, s64 = s16 * s16 * s16 * s16;
  return sky + uColorHot * (0.1 * s8 + 0.25 * s64 + 0.9 * disc * smoothstep(0.99935, 0.9996, toSun));
}

void main() {
  highp vec2 sp = centered();
  float beat = uBeatSeconds;
  // A ballad, by its slow beat (a sung rubato swings the beat's length
  // from beat to beat, so the line sits well below it).
  gBallad = smoothstep(0.5, 0.56, beat);
  float ballad = gBallad;
  {
    float chroma = 0.0;
    // (Two looks at the cover, across its middle.)
    chroma = chromaOf(texture(uCover, vec2(0.3, 0.35)).rgb) + chromaOf(texture(uCover, vec2(0.7, 0.65)).rgb);
    gMono = (1.0 - smoothstep(0.08, 0.2, chroma / 2.0)) * uHasCover;
    float cd = chromaOf(uColorD), ce = chromaOf(uColorE), cf = chromaOf(uColorF);
    gNeutral = cd < ce && cd < cf ? uColorD : (ce < cf ? uColorE : uColorF);
    gWash = gNeutral * 0.6;
  }
  float sectionHash = hash12(vec2(uSection, 3.7));
  gTurn = floor(sectionHash * 6.0);
  float strideHash = hash12(vec2(uSection, 9.3));
  gStride = strideHash < 0.4 ? 1.0 : (strideHash < 0.7 ? 5.0 : 2.0);
  float style = floor(hash12(vec2(uSection, 1.3)) * 3.0);
  float combBase = hash12(vec2(uSection, 7.1)) * PI;
  float size = 0.7 + 0.6 * uEnergy;
  gSize = size;
  // A move may fall on every half beat; a ballad's on every beat, and
  // fewer, larger and slower.
  float stepB = ballad > 0.5 ? 1.0 : 0.5;
  int moves = ballad > 0.5 ? MOVES / 3 : MOVES;
  float fadeFrom = max(float(moves) - (ballad > 0.5 ? 3.0 : 6.0), 1.0);

  // The landing: when the last one was (or the next will be), in beats.
  bool building = uCueIn < 50.0 && uCueBuild > 0.0;
  highp float landing = uCueIn < 50.0 ? uBeats + uCueIn / beat : uBeats - uCueSince / beat;
  bool landed = uCueIn >= 50.0 && uCueSince < 90.0;
  float buildT = building ? 1.0 - clamp(uCueIn / 8.0, 0.0, 1.0) : 0.0;
  gBeats = building ? min(uBeats, landing - 2.5) : uBeats;
  gFine = 1.0;
  // (The sheet's winding holds still with it.)
  float windT = building ? 1.0 - clamp(max(uCueIn, beat * 1.5) / 8.0, 0.0, 1.0) : 0.0;
  gHeat = building ? 0.6 * (1.0 - smoothstep(0.0, 12.0, uCueIn)) : 0.0;
  // The last two beats before a landing the water stills to a
  // mirror, holding its breath.
  gQuiet = building ? 1.0 - smoothstep(beat * 1.5, beat * 3.0, uCueIn) : 0.0;
  // The build's last eight seconds drop rings in the middle.
  float buildBeats = 8.0 / beat;
  highp vec2 centre = vec2(0.1, 0.0);
  gCentre = centre;

  // THE BUILD winds the sheet into a spiral round the middle, tighter as
  // the landing nears; the landing's burst unwinds it.
  float wind = 0.0;
  if (building) wind = windT * windT * 4.5;
  else if (landed && uCueSince < beat) wind = 4.5 * (1.0 - easeOut(uCueSince / (beat * 0.4)));
  wind *= mix(1.0, 0.5, ballad);
  gWind = wind / 4.5;
  gSince = landed ? uCueSince / beat : 99.0;
  // (Most of it is there on the landing's own frame; it opens a little
  // more after.)
  gBurstR = mix(0.85, 0.6, ballad) * (0.7 + 0.3 * easeOut(uCueSince / (beat * mix(0.3, 1.2, ballad))));

  // The newest comb, for its furrows.
  {
    highp float bc = ballad > 0.5 ? floor((gBeats - 1.0) / 2.0) * 2.0 + 1.0 : floor((gBeats - 1.5) / 2.0) * 2.0 + 1.5;
    vec2 h = chance(bc * 3.236 + uSection * 37.0, 1);
    float back = mod(floor(bc / 2.0), 2.0);
    gCombA = combBase + floor(bc / 32.0) * 1.1 + (h.x - 0.5) * 0.12 + back * PI;
    gCombAge = float(gBeats - bc);
    gCombOff = back * 0.5 - 0.25;
  }

  // THE CAMERA circles the bath, and cuts to a new side on the downbeat
  // of every eight bars and of each part of the song: the cut is on the
  // hit's own frame, overshooting a little and settling back after.
  highp float eight = floor(uBeats / 32.0);
  float sinceCut = float(uBeats - eight * 32.0);
  float head = hash12(vec2(eight, uSection + 0.37)) * TAU;
  head += 0.3 * (1.0 - easeOut(sinceCut / 0.75)) * (hash12(vec2(eight, 5.1)) < 0.5 ? 1.0 : -1.0);
  head += float(mod(uSceneTime * 0.03, TAU));
  // (Every bar's downbeat swings it to the other side, on the hit,
  // overshooting and settling.)
  {
    highp float bar = floor(uBeats / 4.0);
    float sinceBar = float(uBeats - bar * 4.0);
    float side = mod(bar, 2.0) < 1.0 ? 1.0 : -1.0;
    head += side * mix(0.09, 0.03, ballad) * (1.0 + 0.6 * (1.0 - easeOut(sinceBar / 0.6)));
  }
  // A build pulls it in and down, circling faster as the landing nears;
  // the landing throws it back and up.
  head += 1.6 * buildT * buildT * buildT * mix(1.0, 0.4, ballad);
  // (At its height on the landing's own frame.)
  float punch = landed ? exp(-uCueSince / (beat * mix(1.2, 3.0, ballad))) : 0.0;
  // (The kick dollies it in a little; the snare rolls it.)
  float dist = 1.2 - 0.45 * buildT + 0.6 * punch - 0.16 * smoothstep(0.1, 0.6, uKick);
  float height = 0.38 - 0.16 * buildT + 0.55 * punch + 0.02 * uKick;
  vec3 back3 = vec3(cos(head), 0.0, sin(head));
  gFwdH = -back3.xz;
  gRtH = vec2(-gFwdH.y, gFwdH.x);
  highp vec3 ro = vec3(centre.x, 0.0, centre.y) + back3 * dist + vec3(0.0, height, 0.0);
  highp vec3 target = vec3(centre.x, 0.0, centre.y) - back3 * mix(0.35, 0.1, max(buildT, punch));
  vec3 fw = normalize(target - ro);
  vec3 rt = normalize(cross(fw, vec3(0.0, 1.0, 0.0)));
  vec3 up = cross(rt, fw);
  float roll = 0.075 * uSnare * (mod(floor(uBeats), 4.0) < 2.0 ? 1.0 : -1.0);
  vec3 rt2 = rt * cos(roll) + up * sin(roll);
  up = up * cos(roll) - rt * sin(roll);
  rt = rt2;
  float focal = 1.1 - 0.35 * punch + 0.2 * buildT;
  vec3 rd = normalize(fw * focal + rt * sp.x + up * sp.y);

  // Where the ray meets the water: the flat bath, then a few steps on the
  // waves' height.
  prepareWater();
  vec3 rdh = vec3(rd.x, min(rd.y, -0.003), rd.z);
  const highp float FAR = 14.0;
  highp float t = min(ro.y / -rdh.y, FAR);
  float h0 = 0.0;
  for (int i = 0; i < HEIGHT_STEPS; i++) {
    highp vec3 q = ro + rdh * t;
    h0 = water(q.xz);
    t = min((ro.y - h0) / -rdh.y, FAR);
  }
  highp vec3 hit = ro + rdh * t;
  highp vec2 p = hit.xz;
  // (Far off, where a pixel spans more than the waves, the water lies
  // smooth, so it never sparkles.)
  highp float pw = max(length(fwidth(p)), 1e-6);
  float lod = smoothstep(0.002, 0.009, float(pw));
  gFine = 1.0 - smoothstep(0.0015, 0.005, float(pw));
  float e = 0.004;
#ifdef FILM
  vec3 nrm = normalize(vec3(water(p - vec2(e, 0.0)) - water(p + vec2(e, 0.0)), 2.0 * e, water(p - vec2(0.0, e)) - water(p + vec2(0.0, e))));
#else
  // (Live: from how the surface the march found slopes between
  // neighbouring pixels, at no extra look at the water.)
  highp vec3 sw = vec3(p.x, h0, p.y);
  vec3 nrm = normalize(cross(dFdy(sw), dFdx(sw)));
  nrm *= sign(nrm.y + 1e-6);
#endif
  nrm = normalize(mix(nrm, vec3(0.0, 1.0, 0.0), lod));

  highp vec2 x = p;
  if (wind > 0.0) {
    highp vec2 c = x - centre;
    x = centre + rot(-wind / (dot(c, c) * 14.0 + 0.6)) * c;
  }

  // Run the moves backward, newest first.
  float edge = 1e3;
  float inside = -1.0;
  highp vec2 disc = vec2(0.0);
  float discInk = 0.0;
  float discAge = 0.0;
  float hot = 0.0;
  bool burst = false;
  bool burstHit = false;
  bool inCover = false;
  float combHeat = 0.0;
  float discSeed = 0.0;
  highp float newest = floor(gBeats / stepB) * stepB;
  for (int k = 0; k < MOVES; k++) {
    if (k >= moves) break;
    highp float b = newest - float(k) * stepB;
    float age = float(gBeats - b);
    float fade = 1.0 - smoothstep(fadeFrom, float(moves), age / stepB);

    // THE LANDING bursts out of the middle, in rings.
    if (landed && !burst && b < landing) {
      burst = true;
      float since = float(uBeats - landing);
      float r = gBurstR * (1.0 - smoothstep(fadeFrom, float(moves), since / stepB));
      highp vec2 q = x - centre;
      float d = length(q);
      if (d < r) {
        inside = 1.0;
        burstHit = true;
        disc = q / r;
        discInk = 0.0;
        discAge = since;
        edge = min(edge, r - d);
        break;
      }
      edge = min(edge, d - r);
      x = centre + q * sqrt(1.0 - r * r / max(d * d, 1e-6));
    }

    vec2 h = chance(b * 3.236 + uSection * 37.0, 1);
    vec2 h2 = chance(b * 4.828 + uSection * 53.0, 2);
    bool onBeat = fract(b) < 0.25;
    bool inBuild = onBeat && (building || landed) && landing - b > 0.0 && landing - b <= buildBeats;

    // Which move: a disc on each beat, a comb after every other (a
    // ballad's on every other beat). A move never changes its kind once
    // made, so the grid decides; the drums heard now only light the
    // newest.
    bool isKick = ballad > 0.5 ? mod(b, 2.0) < 0.5 : fract(b) < 0.25;
    bool isComb = ballad > 0.5 ? !isKick : abs(mod(b, 2.0) - 1.5) < 0.25;
    // THE COVER floats in again in the middle every eight bars (four, in
    // a ballad), to be marbled away by what follows.
    if (onBeat && !inBuild && mod(b, mix(32.0, 16.0, ballad)) < 0.25) {
      float r = mix(0.3, 0.4, ballad) * easeOut(age / 1.0) * fade;
      highp vec2 q = x - centre;
      float d = length(q);
      if (d < r) {
        inside = 1.0;
        inCover = true;
        disc = q / r;
        discAge = age;
        edge = min(edge, r - d);
        break;
      }
      edge = min(edge, d - r);
      x = centre + q * sqrt(1.0 - r * r / max(d * d, 1e-6));
    } else if (inBuild || isKick) {
      // THE KICK's disc, somewhere new, full within a quarter beat; or,
      // through a build, a ring in the middle on every beat.
      highp vec2 c = inBuild ? centre : vec2(h.x * 1.4 - 0.62, h.y * 0.76 - 0.38);
      float rMax = inBuild ? 0.13 : (0.1 + 0.09 * h2.x) * size * mix(1.0, 1.5, ballad);
      // (Near full on the kick's own frame.)
      float r = rMax * easeOut(age / mix(0.08, 0.5, ballad)) * fade;
      highp vec2 q = x - c;
      float d = length(q);
      if (age < 0.5 && !inBuild) hot += (1.0 - smoothstep(0.0, 0.012, abs(d - r))) * (1.0 - age * 2.0) * max(0.4, smoothstep(0.3, 0.7, uKick)) * (1.0 - gQuiet);
      if (d < r) {
        inside = 1.0;
        disc = q / r;
        // (Every eight bars the discs move on to other inks.)
        discInk = inBuild ? (mod(b, 2.0) < 1.0 ? 0.0 : 3.0) : floor(h2.y * 3.0) + floor(b / 32.0) * 2.0;
        discSeed = h.y * 6.28;
        discAge = age;
        edge = min(edge, r - d);
        break;
      }
      edge = min(edge, d - r);
      x = c + q * sqrt(1.0 - r * r / max(d * d, 1e-6));
    }
    bool rake = mod(b, 16.0) == 12.0;
    if (isComb || rake) {
      // THE SNARE's comb, eight tines (every four bars a rake of the
      // whole sheet), each dragging what is near it along, the more the
      // nearer (λ/(d+λ)). Combs go back and forth, each the other way
      // from the last with its tines half a gap over, as a marbler draws
      // a feather: the second pass folds the first's points into hooks.
      float back = mod(floor(b / 2.0), 2.0);
      float a = combBase + floor(b / 32.0) * 1.1 + (rake ? (h.x - 0.5) * 0.6 : (h.x - 0.5) * 0.12) + back * PI;
      vec2 m = vec2(cos(a), sin(a));
      vec2 n = vec2(-m.y, m.x);
      float spacing = rake ? 0.16 : 0.07;
      float across = dot(x - centre, n) - (rake ? (h2.x - 0.5) * 0.2 : (back * 0.5 - 0.25) * spacing);
      float window = rake ? 1.0 : 1.0 - smoothstep(3.5, 4.5, abs(across) / spacing);
      float s = across / spacing - floor(across / spacing + 0.5);
      float d = spacing * sqrt(s * s + 0.0025);
      float lambda = rake ? 0.02 : 0.012;
      float pull = (rake ? 0.35 : 0.2) * mix(1.0, 0.5, ballad) * easeOut(age / mix(0.5, 1.5, ballad)) * fade * window;
      if (!rake && age < 0.6) combHeat = max(combHeat, window * (1.0 - age / 0.6) * mix(1.0, 0.5, ballad) * max(0.5, smoothstep(0.1, 0.5, uSnare)) * (1.0 - gQuiet));
      float g = lambda / (d + lambda);
      // (Near a tine the ink also leans in toward it, so each point
      // curls over as it is dragged.)
      x -= m * pull * g + n * pull * g * 0.3 * sin(TAU * s) * (1.0 - 2.0 * back);
    }

    // Every two bars the water turns in an eddy.
    if (mod(b, 8.0) == 6.0) {
      highp vec2 c = vec2(h2.y * 1.2 - 0.5, h.x * 0.6 - 0.3);
      highp vec2 q = x - c;
      float turn = 2.0 * easeOut(age / 2.0) * fade * exp(-dot(q, q) * 12.0);
      x = c + rot(-turn) * q;
    }
  }

  // The first bath drifts slowly.
  highp vec2 base = rot(float(mod(uTime * 0.01, TAU))) * (x - centre) + centre;
  // The coordinate the bands are laid along, worked out for every pixel
  // alike (its slope sets the smoothing): inside a disc, its own rings;
  // in the first bath, stripes, rings, or a wave, by the part.
  highp vec2 cc = vec2(0.1 + 0.25 * (sectionHash - 0.5), 0.0);
  float coverR = mix(0.32, 0.46, ballad);
  highp float dc = length(base - cc);
  highp float bathV;
  if (style < 0.5) bathV = dot(base, vec2(cos(combBase), sin(combBase))) * 6.0 + sin(base.y * 5.0) * 0.6;
  else if (style < 1.5) bathV = dc * 7.0;
  else bathV = base.x * 5.0 + sin(base.y * 7.0 + base.x * 2.0) * 1.2;
  float r = length(disc);
  bool inDisc = inside > 0.0;
  // Inside a disc the rings curl: a three-lobed wave that winds tighter
  // toward the middle as the disc ages (sin 3θ from the cube of the
  // disc's coordinate, so there is no seam).
  highp vec2 d2 = vec2(disc.x * disc.x - disc.y * disc.y, 2.0 * disc.x * disc.y);
  highp vec2 d3 = vec2(d2.x * disc.x - d2.y * disc.y, d2.x * disc.y + d2.y * disc.x) / max(r * r * r, 1e-4);
  float twist = 5.0 * (1.0 - r) * (1.0 - r) * min(discAge, 3.0) + discSeed;
  float curl = (d3.y * cos(twist) + d3.x * sin(twist)) * 0.4 * smoothstep(0.05, 0.3, r);
  highp float v = inDisc ? r * (burstHit ? 6.5 : 3.5) + curl : bathV;
  vec3 color = bands(v, inDisc ? discInk : 0.0);
  // Ink-dark gaps where two bands meet (wider in the landing's burst),
  // and inside a disc a fine vein down the middle of every band,
  // following the curl; both smoothed over a pixel and gone where the
  // bands are finer than a few.
  {
    highp float wv = fwidth(v);
    float keep = 1.0 - smoothstep(0.12, 0.3, wv);
    float toEdge = abs(fract(v + 0.5) - 0.5);
    float gapW = burstHit ? 0.05 : 0.018;
    float gap = (1.0 - smoothstep(gapW, gapW + wv * 1.2, toEdge)) * keep * (1.0 - 0.7 * ballad);
    color *= 1.0 - 0.6 * gap;
    float toMid = abs(fract(v) - 0.5);
    float lit = (1.0 - smoothstep(0.0, wv * 1.3, toMid)) * keep * (inDisc && !inCover ? 1.0 : 0.0);
    float lum = dot(color, vec3(0.299, 0.587, 0.114));
    vec3 veinIn = lum > 0.35 ? uColorDeep * 0.3 : uColorHot;
    color = mix(color, veinIn, lit * 0.8);
  }
  highp vec2 coverUv = (base - cc) / (coverR * 2.0) + 0.5;
  // (One look at the cover: the floating one, or the one dropped as a
  // disc.)
  vec3 shot = cover(inCover ? disc * 0.5 + 0.5 : coverUv);
  float coverEdge = fwidth(dc);
  if (inCover) {
    // The cover, dropped as a disc and marbled since.
    color = shot;
  } else if (inDisc) {
    // A brighter core, a deeper rim (by light, not by another colour).
    color *= 1.25 - 0.45 * r;
    float core = (1.0 - smoothstep(0.0, 0.3, r)) * (1.0 - smoothstep(0.0, 2.0, discAge));
    color *= 1.0 + core * 1.5;
  } else {
    // The cover floats in the middle of the first bath.
    color = mix(color, shot, smoothstep(-coverEdge, 0.0, coverR - dc));
    edge = min(edge, abs(dc - coverR));
  }
  // Where the moves have torn the sheet finer than the pixels can hold, a
  // deep smooth wash instead of a speckle.
  float torn = smoothstep(2.0, 5.0, length(fwidth(x)) / pw);
  color = mix(color, gWash, torn);

  // VEINS along every edge between moves, smoothed over a pixel: deep, or
  // lit by a change of chord; burning where a comb has just passed.
  float fwe = max(fwidth(edge), 1e-6);
  float sparse = 1.0 - smoothstep(3.0, 8.0, fwe / pw);
  float vein = (1.0 - smoothstep(fwe * 0.8, fwe * 2.2, edge)) * sparse;
  vec3 veinColor = uColorDeep * 0.25;
  veinColor = mix(veinColor, uColorE * 2.0, smoothstep(0.2, 0.8, uChordChange));
  veinColor = mix(veinColor, uColorHot * 1.6, combHeat);
  color = mix(color, veinColor, vein * mix(mix(0.6, 0.3, ballad), 1.0, max(combHeat, uChordChange)));

  // THE LIGHT. The ink is lit by a low sun ahead; the water reflects the
  // sky at a grazing angle and the sun in a glint path toward the camera.
  vec3 sun = normalize(-back3 + vec3(0.0, 0.035, 0.0));
  float diffuse = max(dot(nrm, sun), 0.0);
  vec3 lit = color * (0.75 + 0.5 * diffuse + 0.25 * uBass);
  vec3 refl = reflect(rd, nrm);
  float fr = 1.0 - max(dot(-rd, nrm), 0.0);
  float fr2 = fr * fr;
  float fres = 0.03 + 0.97 * fr2 * fr2 * fr;
#ifdef FILM
  vec3 skyRefl = skyAt(normalize(vec3(refl.x, max(refl.y, 0.0), refl.z)), sun, 0.0);
#else
  // (Live: one look at the sky serves the water's reflection, the haze
  // far off, and the sky itself.)
  vec3 skyRefl = skyAt(rd.y > 0.0 ? rd : normalize(vec3(refl.x, max(refl.y, 0.0), refl.z)), sun, rd.y > 0.0 ? 1.0 : 0.0);
#endif
  float rs = max(dot(refl, sun), 0.0);
  float r2 = rs * rs, r4 = r2 * r2, r8 = r4 * r4, r32 = r8 * r8 * r8 * r8, r128 = r32 * r32 * r32 * r32;
  // (Far off the glint narrows, so the path stays a path, not a pillar.)
  float glint = r128 * mix(1.0, r128 * r128 * 0.12, lod);
  float halo = r32 * (1.0 - 0.7 * lod);
  // (In the hush before a landing the water is a still mirror of the sky.)
  lit = mix(lit, skyRefl, max(fres * 0.45, 0.7 * gQuiet));
  lit += uColorHot * (glint * 2.5 * (1.0 - gQuiet) + halo * fres * 0.25);

  // What glows on the water: the new discs' rims, the next discs' rings,
  // the hats' glints.
  vec3 glowAdd = uColorHot * 2.4 * clamp(hot, 0.0, 1.0);
  if (!building) {
    for (int i = 1; i <= COMING; i++) {
      highp float b = newest + float(i) * stepB;
      if (ballad > 0.5 ? mod(b, 2.0) < 0.5 : fract(b) < 0.25) {
        vec2 h = chance(b * 3.236 + uSection * 37.0, 1);
        vec2 h2 = chance(b * 4.828 + uSection * 53.0, 2);
        highp vec2 c = vec2(h.x * 1.4 - 0.62, h.y * 0.76 - 0.38);
        float rMax = (0.1 + 0.09 * h2.x) * size * mix(1.0, 1.5, ballad);
        float d = abs(length(p - c) - rMax);
        float near = 1.0 - float(b - uBeats) / (2.0 * stepB);
        glowAdd += uColorHot * 0.9 * (1.0 - smoothstep(0.003, 0.003 + 2.0 * float(pw), d)) * clamp(near, 0.0, 1.0);
      }
    }
  }
#ifdef FILM
  // HATS glint off the water in a patch, another each sixteenth.
  float spray = smoothstep(0.12, 0.4, uHat) * (1.0 - clamp(uStop, 0.0, 1.0)) * (1.0 - gQuiet);
  if (spray > 0.0) {
    highp float sixteenth = floor(uBeats * 4.0) + floor(uSeed * 17.0);
    vec2 g = chance(sixteenth, 3);
    highp vec2 d = p - vec2(g.x * 1.4 - 0.58, g.y * 0.7 - 0.35);
    float region = 1.0 - smoothstep(0.1, 0.32, length(d * vec2(0.75, 1.25)));
    if (region > 0.0) {
      highp vec2 cell = p * 11.0 + sixteenth * 3.7;
      float hh = hash12(floor(cell));
      vec2 o = vec2(hh, fract(hh * 37.3)) * 0.5 + 0.25;
      float rr = length(fract(cell) - o);
      float cellPx = 11.0 * float(pw) + 0.06;
      float dotR = 0.1 + 0.12 * fract(hh * 91.7);
      float speck = (1.0 - smoothstep(dotR - cellPx, dotR + cellPx, rr)) * step(0.8, fract(hh * 13.1));
      glowAdd += uColorHot * 1.8 * speck * region * spray;
    }
  }
#else
  // (Live: the hats glint on the waves' crests instead, at no cost.)
  glowAdd += uColorHot * smoothstep(0.12, 0.4, uHat) * (1.0 - gQuiet) * glint * 1.5;
#endif
  // The landing's core burns as it opens; a ballad's swells.
  if (landed && uCueSince < beat * 2.0) {
    highp vec2 c = p - centre;
    float tt = uCueSince / (beat * mix(1.0, 2.0, ballad));
    float core = exp(-dot(c, c) * mix(200.0, 14.0, ballad)) * (1.0 - smoothstep(0.0, 0.7, tt)) * mix(1.0, 0.6, ballad);
    glowAdd += uColorHot * 1.2 * core;
  }
  // The landing's shock ring, racing out over the water.
  if (gSince < 3.0) {
    float rx = (length(p - centre) - gBurstR - gSince * 1.6) / (0.012 + 2.0 * float(pw));
    glowAdd += uColorHot * 1.4 * exp(-rx * rx) * exp(-gSince * 0.9);
  }
  lit += glowAdd;

  // Far off, the water fades into the sky at the horizon.
  float fogK = 1.0 - exp(-max(float(t) - 1.4, 0.0) * 0.5);
#ifdef FILM
  vec3 sky = skyAt(normalize(vec3(rd.x, max(rd.y, 0.0), rd.z)), sun, 1.0);
#else
  vec3 sky = skyRefl;
#endif
  lit = mix(lit, sky, fogK);
  color = mix(lit, sky, smoothstep(-0.004, 0.004, rd.y));

#ifdef FILM
  // A fine grain.
  color *= 0.97 + 0.06 * hash12(floor(gl_FragCoord.xy * 0.5));
#endif
  fragColor = vec4(color, 1.0);
}
#endif
