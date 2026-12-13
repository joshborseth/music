// MARBLE: marbled paper being made, by the song. Under everything lies the
// first bath: the cover itself, floated in the middle, among bands of the
// inks in its colours, a deep one (indigo, wine, near-black) in every
// three. Then the song works it, a beat at a time, in the marbler's
// moves: each kick drops a disc of ink (its own rings inside it, a hot
// core, a deeper rim) that pushes everything around it outward; each
// snare draws a comb of eight tines across the middle, which drags every
// band and disc into feathers, its tines white-hot as they pass; every
// four bars a rake drags the whole sheet into chevrons; now and then the
// water turns in an eddy. The next kicks wait as faint rings where they
// will drop. Hats spray fine bright droplets; a change of chord lights the
// veins. A build drops a ring in the middle every beat and winds the
// sheet into a tightening spiral, and the landing bursts out of the
// middle in rings over most of the frame. Each part of the song has its
// own inks, bath, and comb direction, and comes back as itself. A ballad
// works slowly: fewer, larger moves, deeper inks with one accent, and
// more of the cover left to read.
//
// Nothing is kept from frame to frame. Every move is one of Jaffer's
// closed-form maps (a drop, a tine line, a turn) and each has an exact
// inverse, so a pixel runs the inverses of the last moves, newest first,
// on its own place, and colours whatever it lands on: the inside of a
// disc, or the first bath. The moves are a pure function of the beat
// (where, which way, which ink, from a hash of the beat number and the
// part); each grows over its first beat and fades out over its last beats
// in the window, so none pops. Colour is a function of a smooth
// coordinate, so every band and edge is smoothed over exactly one pixel,
// and bands finer than a pixel fade to a smooth wash instead of shimmering.

#ifndef LAYER
#ifdef FILM
const int MOVES = 40;
#else
const int MOVES = 10;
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

// The part's set of inks: six, in turn round the cover's palette, every
// third a deep one. A ballad's are deeper still, with one accent.
float gBallad;
float gTurn;
float gStride;
float gHeat;
vec3 ink(float i) {
  // (The part also sets the stride through the set: every ink, every
  // other, or backward, so a chorus is laid in other pairings.)
  float n = mod(floor(i) * gStride + gTurn, 6.0);
  vec3 c;
  if (n < 0.5) c = uColorA;
  else if (n < 1.5) c = uColorD;
  else if (n < 2.5) c = mix(uColorDeep, vec3(0.03, 0.02, 0.16), 0.5);
  else if (n < 3.5) c = uColorE;
  else if (n < 4.5) c = uColorF;
  else {
    vec3 wine = hueTurn(uColorC, -0.08);
    c = wine * (0.26 / max(peakOf3(wine), 1e-3));
  }
  // (A drab cover's inks pushed to full colour, never grey or olive.)
  c = saturate3(c, 1.45);
  // Through a build, the light inks give way to the hot one, more as the
  // landing nears.
  if (gHeat > 0.0 && (n < 0.5 || n > 3.5 && n < 4.5)) c = mix(c, uColorHot * 1.1, gHeat);
  // A ballad: everything but the anchor sinks toward its deep shade.
  if (gBallad > 0.0 && n > 0.5) c = mix(c, c * 0.45 + uColorDeep * 0.4, 0.6 * gBallad);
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
  vec3 c = mix(a, b, smoothstep(1.0 - w, 1.0, f));
  c = mix(ink(i - 1.0 + offset), c, smoothstep(0.0, w, f) * 0.5 + 0.5);
  // (Finer than a pixel, a smooth wash along the palette, not the grey
  // their mean would be.)
  return mix(c, pal(x * 0.03) * 0.85, smoothstep(0.35, 0.9, w));
}

void main() {
  highp vec2 p = centered();
  float beat = uBeatSeconds;
  // A ballad, by its slow beat (a sung rubato swings the beat's length
  // from beat to beat, so the line sits well below it).
  gBallad = smoothstep(0.5, 0.56, beat);
  float ballad = gBallad;
  float sectionHash = hash12(vec2(uSection, 3.7));
  gTurn = floor(sectionHash * 6.0);
  float strideHash = hash12(vec2(uSection, 9.3));
  gStride = strideHash < 0.4 ? 1.0 : (strideHash < 0.7 ? 5.0 : 2.0);
  float style = floor(hash12(vec2(uSection, 1.3)) * 3.0);
  float combBase = hash12(vec2(uSection, 7.1)) * PI;
  float size = 0.7 + 0.6 * uEnergy;
  // A move may fall on every half beat; a ballad's on every beat, and
  // fewer, larger and slower.
  float stepB = ballad > 0.5 ? 1.0 : 0.5;
  int moves = ballad > 0.5 ? MOVES / 3 : MOVES;
  float fadeFrom = float(moves) - (ballad > 0.5 ? 3.0 : 6.0);
  
  // The landing: when the last one was (or the next will be), in beats.
  bool building = uCueIn < 50.0 && uCueBuild > 0.0;
  highp float landing = uCueIn < 50.0 ? uBeats + uCueIn / beat : uBeats - uCueSince / beat;
  bool landed = uCueIn >= 50.0 && uCueSince < 90.0;
  gHeat = building ? 0.75 * (1.0 - smoothstep(0.0, 12.0, uCueIn)) : 0.0;
  // The build's last eight seconds drop rings in the middle.
  float buildBeats = 8.0 / beat;

  highp vec2 x = p;
  highp vec2 centre = vec2(0.1, 0.0);

  // THE BUILD winds the sheet into a spiral round the middle, tighter as
  // the landing nears; the landing's burst unwinds it.
  float wind = 0.0;
  if (building) wind = pow(1.0 - clamp(uCueIn / 8.0, 0.0, 1.0), 2.0) * 4.5;
  else if (landed && uCueSince < beat) wind = 4.5 * (1.0 - easeOut(uCueSince / (beat * 0.4)));
  wind *= mix(1.0, 0.5, ballad);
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
  highp float newest = floor(uBeats / stepB) * stepB;
  for (int k = 0; k < MOVES; k++) {
    if (k >= moves) break;
    highp float b = newest - float(k) * stepB;
    // How long ago, in beats, and in moves (for the fade out).
    float age = uBeats - b;
    float fade = 1.0 - smoothstep(fadeFrom, float(moves), age / stepB);

    // THE LANDING bursts out of the middle, in rings.
    if (landed && !burst && b < landing) {
      burst = true;
      float since = uBeats - landing;
      float r = mix(0.6, 0.48, ballad) * easeOut(uCueSince / (beat * mix(0.3, 1.5, ballad))) * (1.0 - smoothstep(fadeFrom, float(moves), since / stepB));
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

    // Which move: a disc on each beat, a comb after every other (a ballad's on
    // every other beat). The score can't tell what played beats ago, and a
    // move must never change its kind once made, so the grid decides; the
    // drums heard now only light the newest.
    bool isKick = ballad > 0.5 ? mod(b, 2.0) < 0.5 : fract(b) < 0.25;
    // (A comb on the off-beat after every second beat, so the feathers
    // have time to read before the next tears them.)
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
      float r = rMax * easeOut(age / mix(0.25, 1.0, ballad)) * fade;
      highp vec2 q = x - c;
      float d = length(q);
      if (age < 0.5 && !inBuild) hot += (1.0 - smoothstep(0.0, 0.012, abs(d - r))) * (1.0 - age * 2.0) * max(0.4, smoothstep(0.3, 0.7, uKick));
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
      // THE SNARE's comb: eight tines drawn across the middle (and every
      // four bars a rake of the whole sheet); each drags what is near it
      // along, the more the nearer (λ/(d+λ)), which feathers every edge.
      // (Its direction turns with the part, and again every eight bars.)
      // Combs go back and forth, each the other way from the last and its
      // tines half a gap over, as a marbler draws a feather: the second
      // pass folds the first's points back into hooks.
      float ci = floor(b / 2.0);
      float back = mod(ci, 2.0);
      float a = combBase + floor(b / 32.0) * 1.1 + (rake ? (h.x - 0.5) * 0.6 : (h.x - 0.5) * 0.12) + back * PI;
      vec2 m = vec2(cos(a), sin(a));
      vec2 n = vec2(-m.y, m.x);
      float spacing = rake ? 0.16 : 0.07;
      float across = dot(x - centre, n) - (rake ? (h2.x - 0.5) * 0.2 : (back * 0.5 - 0.25) * spacing);
      float window = rake ? 1.0 : 1.0 - smoothstep(3.5, 4.5, abs(across) / spacing);
      // Distance to the nearest tine, rounded only right at the tine.
      float s = across / spacing - floor(across / spacing + 0.5);
      float d = spacing * sqrt(s * s + 0.0025);
      float lambda = rake ? 0.02 : 0.012;
      float pull = (rake ? 0.35 : 0.2) * mix(1.0, 0.5, ballad) * easeOut(age / mix(0.5, 1.5, ballad)) * fade * window;
      // The comb itself is not drawn: the edges it drags burn hot.
      if (!rake && age < 0.6) combHeat = max(combHeat, window * (1.0 - age / 0.6) * mix(1.0, 0.5, ballad) * max(0.5, smoothstep(0.1, 0.5, uSnare)));
      float g = lambda / (d + lambda);
      // (Near a tine the ink also leans in toward it, so each point curls
      // over as it is dragged.)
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
  highp vec2 base = rot(uTime * 0.01) * (x - centre) + centre;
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
  // (The landing's burst, ink 0's disc, carries twice the rings.)
  // Inside a disc the rings curl: a three-lobed wave that winds tighter
  // toward the middle as the disc ages (sin 3θ from the cube of the disc's
  // coordinate, so there is no seam).
  highp vec2 d2 = vec2(disc.x * disc.x - disc.y * disc.y, 2.0 * disc.x * disc.y);
  highp vec2 d3 = vec2(d2.x * disc.x - d2.y * disc.y, d2.x * disc.y + d2.y * disc.x) / max(r * r * r, 1e-4);
  float twist = 5.0 * (1.0 - r) * (1.0 - r) * min(discAge, 3.0) + discSeed;
  float curl = (d3.y * cos(twist) + d3.x * sin(twist)) * 0.4 * smoothstep(0.05, 0.3, r);
  highp float v = inDisc ? r * (burstHit ? 6.5 : 3.5) + curl : bathV;
  vec3 color = bands(v, inDisc ? discInk : 0.0);
  // Ink-black gaps where two bands meet (wider in the landing's burst),
  // and inside a disc a fine bright vein down the middle of every band,
  // following the curl; both smoothed over a pixel and gone where the
  // bands are finer than a few.
  {
    highp float wv = fwidth(v);
    float keep = 1.0 - smoothstep(0.12, 0.3, wv);
    float toEdge = abs(fract(v + 0.5) - 0.5);
    float gapW = burstHit ? 0.07 : 0.035;
    float gap = (1.0 - smoothstep(gapW, gapW + wv * 1.2, toEdge)) * keep;
    color = mix(color, uColorDeep * 0.12, gap * 0.85);
    float toMid = abs(fract(v) - 0.5);
    float lit = (1.0 - smoothstep(0.0, wv * 1.3, toMid)) * keep * (inDisc && !inCover ? 1.0 : 0.0);
    float lum = dot(color, vec3(0.299, 0.587, 0.114));
    vec3 veinIn = lum > 0.35 ? uColorDeep * 0.2 : mix(uColorHot, uColorE, 0.4) * 1.4;
    color = mix(color, veinIn, lit * 0.8);
  }
  vec3 shot = cover((base - cc) / (coverR * 2.0) + 0.5);
  // The cover, lit in the palette's own light so a grey photo still
  // reads in ink.
  float shotChroma = max(shot.r, max(shot.g, shot.b)) - min(shot.r, min(shot.g, shot.b));
  vec3 pic = mix(saturate3(shot, 1.6), glowIn(dot(shot, vec3(0.299, 0.587, 0.114)) * 1.1, ink(0.0)), mix(0.8, 0.35, smoothstep(0.05, 0.3, shotChroma)));
  float coverEdge = fwidth(dc);
  float tone = 1.0;
  if (inCover) {
    // The cover, dropped as a disc and marbled since.
    color = mix(saturate3(cover(disc * 0.5 + 0.5), 1.6), glowIn(dot(cover(disc * 0.5 + 0.5), vec3(0.299, 0.587, 0.114)) * 1.1, ink(0.0)), mix(0.8, 0.35, smoothstep(0.05, 0.3, shotChroma)));
  } else if (inDisc) {
    // A hot core, a deeper rim.
    tone = 1.25 - 0.45 * r;
    float core = (1.0 - smoothstep(0.0, 0.3, r)) * (1.0 - smoothstep(0.0, 2.0, discAge));
    color = mix(color, uColorHot, core * 0.6);
  } else {
    // The cover floats in the middle of the first bath.
    color = mix(color, pic, smoothstep(-coverEdge, 0.0, coverR - dc));
    edge = min(edge, abs(dc - coverR));
  }
  color *= tone;
  // Where the moves have torn the sheet finer than the pixels can hold
  // (neighbours landing in different discs), a deep smooth wash instead
  // of a salt-and-pepper speckle: the deep shadow between the inks.
  float pxSize = 1.0 / uRes.y;
  float torn = smoothstep(10.0, 26.0, length(fwidth(x)) / pxSize);
  vec3 deepWash = mix(mix(uColorDeep * 1.4, vec3(0.07, 0.05, 0.3), 0.5) * 0.6, pal(dot(p, vec2(0.4, 0.25)) + uTime * 0.01) * 0.3, 0.25);
  color = mix(color, deepWash, torn);

  // VEINS along every edge between moves, smoothed over a pixel: deep, or
  // lit by a change of chord; and the thin-film colour beside them.
  float fw = max(fwidth(edge), 1e-4);
  // Where edges crowd closer than a few pixels, veins would be a dark
  // speckle: they fade out there.
  float px = 1.0 / uRes.y;
  float sparse = 1.0 - smoothstep(3.0 * px, 8.0 * px, fw);
  float vein = (1.0 - smoothstep(fw * 0.8, fw * 2.2, edge)) * sparse;
  vec3 veinColor = mix(uColorDeep * 0.35, mix(uColorE, uColorHot, 0.3) * 1.3, smoothstep(0.2, 0.8, uChordChange));
  float sheen = (1.0 - smoothstep(fw * 2.0, fw * 6.0, edge)) * (1.0 - vein) * sparse;
  color = mix(color, film(edge * 30.0 + uTime * 0.05), sheen * 0.25);
  veinColor = mix(veinColor, mix(uColorA, uColorHot, 0.5) * 1.8, combHeat);
  color = mix(color, veinColor, vein * mix(0.9, 1.0, combHeat));
  // Behind the comb the sheet glows a little, where the tines passed.
  color += mix(uColorA, uColorHot, 0.4) * combHeat * 0.12;

  // The comb's tines and the kick's new rim, white-hot.
  color = mix(color, uColorHot * 1.8, clamp(hot, 0.0, 1.0));

  // The next discs wait as faint rings where they will drop.
  if (!building) {
    for (int i = 1; i <= 4; i++) {
      highp float b = newest + float(i) * stepB;
      if (ballad > 0.5 ? mod(b, 2.0) < 0.5 : fract(b) < 0.25) {
        vec2 h = chance(b * 3.236 + uSection * 37.0, 1);
        vec2 h2 = chance(b * 4.828 + uSection * 53.0, 2);
        highp vec2 c = vec2(h.x * 1.4 - 0.62, h.y * 0.76 - 0.38);
        float rMax = (0.1 + 0.09 * h2.x) * size * mix(1.0, 1.5, ballad);
        float d = abs(length(p - c) - rMax);
        float near = 1.0 - (b - uBeats) / (2.0 * stepB);
        color = mix(color, uColorHot * 1.3, (1.0 - smoothstep(0.003, 0.003 + 2.0 / uRes.y, d)) * clamp(near, 0.0, 1.0) * 0.7);
      }
    }
  }

  // HATS spray fine bright droplets over a patch, another each sixteenth.
  float spray = smoothstep(0.12, 0.4, uHat) * (1.0 - clamp(uStop, 0.0, 1.0));
  if (spray > 0.0) {
    highp float sixteenth = floor(uBeats * 4.0) + floor(uSeed * 17.0);
    vec2 g = chance(sixteenth, 3);
    highp vec2 d = p - vec2(g.x * 1.4 - 0.58, g.y * 0.7 - 0.35);
    float region = 1.0 - smoothstep(0.1, 0.32, length(d * vec2(0.75, 1.25)));
    if (region > 0.0) {
      highp vec2 cell = p * 55.0 + sixteenth * 3.7;
      float hh = hash12(floor(cell));
      vec2 o = vec2(hh, fract(hh * 37.3)) * 0.5 + 0.25;
      float r = length(fract(cell) - o);
      float cellPx = 55.0 / uRes.y;
      float dotR = 0.1 + 0.12 * fract(hh * 91.7);
      float speck = (1.0 - smoothstep(dotR - cellPx, dotR + cellPx, r)) * step(0.45, fract(hh * 13.1));
      color = mix(color, uColorHot * 2.0, speck * region * spray);
    }
  }

#ifdef FILM
  // The paper's grain.
  color *= 0.96 + 0.08 * hash12(floor(gl_FragCoord.xy * 0.5));
#endif
  color = saturate3(color, 1.12);
  // The landing's core burns white-hot as it opens; a ballad's swells.
  if (landed && uCueSince < beat * 2.0) {
    highp vec2 c = p - centre;
    float t = uCueSince / (beat * mix(1.0, 2.0, ballad));
    float core = exp(-dot(c, c) * mix(200.0, 14.0, ballad)) * (1.0 - smoothstep(0.0, 0.7, t)) * mix(1.0, 0.6, ballad);
    color = mix(color, uColorHot * 1.5, core);
  }
  fragColor = vec4(color, 1.0);
}
#endif
