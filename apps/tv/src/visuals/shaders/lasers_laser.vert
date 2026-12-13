// LASERS (lasers): razor-thin beams in pure single hues, added over the
// room and the moving heads. Comes after lasers.glsl (`with_scene`).
//
// The quads (`uVertices` / 6 of them, more in a film) are split seven
// ways: four emitters along the stage's edge with a fan of `K` beams each,
// and a line of `3 K` segments drawing the melody. Louder music lights
// more emitters (1 to 4). Each emitter either scans a fan, sweeping on an
// eight-beat period, or spreads a sheet so dense it reads as one plane of
// light, rippling with the bass (always in the desk's wave programme).
// The kick throws every fan wide and back; the snare opens it further. A
// build counts down: each emitter's fan closes on the focus a beam more
// and a little tighter every beat; the landing fires every emitter in a
// full-width fan.
//
// The melody line is the song's own: the next two bars of the lead's
// pitch from the score, as a line across the rig scrolling in to now at
// the left, kicked up where the kicks are coming. A slow song wakes the
// fans only for its biggest swells.

out float vAcross;
out float vCore;
out vec3 vColor;
out highp vec2 vWorld;

// Emitter `e`'s colour: pure accents and the anchor.
vec3 laserHue(int e) {
  vec3 c = e == 0 ? uColorE : (e == 1 ? uColorF : (e == 2 ? uColorA : uColorD));
  return c / max(peakOf3(c), 0.05);
}

void nowhere() {
  gl_Position = NOWHERE;
  vAcross = 0.0;
  vCore = 1.0;
  vColor = vec3(0.0);
  vWorld = vec2(0.0);
}

// The melody `ahead` seconds from now: its height on the rig and how
// clearly it sings; the coming kicks bump it.
vec2 melodyPoint(highp float ahead) {
  // Smoothed over a fifth of a second, so it curves rather than steps.
  float h = 0.25 * (score(SCORE_MELODY, ahead - 0.1) + 2.0 * score(SCORE_MELODY, ahead) + score(SCORE_MELODY, ahead + 0.1));
  float lead = score(SCORE_LEAD, ahead);
  float kick = score(SCORE_KICK, ahead);
  return vec2(0.0 + 0.22 * h + 0.03 * kick, lead);
}

void main() {
  int quads = uVertices / 6;
  int K = quads / 7;
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  float rigE = rigEnergy();
  float calm = slowSong();
  float phrase = floor(uBeats / 16.0);
  float drop = landing();
  float build = building() * smoothstep(0.1, 0.6, uCueBuild);
  float big = step(0.42, rigE);
  float snap = kickSnap();
  // How many emitters fire: 1 calm to 4, all in a build or a drop.
  float emitters = 1.0 + floor(3.0 * smoothstep(0.4, 0.85, rigE) + 0.5);
  emitters = max(emitters, 4.0 * big * max(step(0.05, drop), build));
  // The lasers sleep in quiet music, but the snare fires a fan (not in a
  // slow song, whose lasers wait for its biggest swells).
  float awake = smoothstep(0.4, 0.75, rigE) + 0.9 * uSnare * big;
  awake = mix(awake, smoothstep(0.75, 0.95, uEnergy) * 0.6, calm);
  float dark = (1.0 - blackout()) * (1.0 - 0.75 * uStop);
  highp vec2 focus = focusPoint();
  float aspect = uRes.x / uRes.y;

  vec2 a;
  vec2 b;
  float level;
  vec3 hue;
  if (id < 4 * K) {
    int e = id / K;
    int k = id - e * K;
    float s = float(k) / float(K - 1) * 2.0 - 1.0;
    float fe = float(e);
    if (fe >= emitters) {
      nowhere();
      return;
    }
    float xs[4] = float[4](0.24, -0.46, 0.62, -0.74);
    // Where the emitters hang is set per part of the song: along the
    // stage's edge firing up, or on the truss firing down over the crowd.
    float up = calm < 0.5 && hash12(vec2(uSection * 5.0 + 2.0, uSeed * 7.0)) > 0.55 ? -1.0 : 1.0;
    a = vec2(xs[e] * aspect * 0.5, up > 0.0 ? FLOOR_Y + 0.006 : LENS_Y - 0.03);
    hue = laserHue(e);
    // When the cover's hues sit close together, the left bank takes their
    // opposite (amber against cyan, magenta against green).
    if (xs[e] < 0.0) hue = mix(hue, max(hueTurn(hue, 0.5), 0.0), paletteNarrow());
    bool sheet = e < 2 && (hash12(vec2(phrase * 1.3 + fe, uSeed * 37.0)) < 0.45 || (calm < 0.5 && programme() == 3)) && rigE > 0.45
      && drop < 0.05 && build < 0.05;
    if (sheet) {
      // A sheet: so many beams so close it reads as a plane, its far
      // edge rippling with the bass and jolted by the kick.
      float ripple = (0.02 + 0.07 * uBass) * sin(s * 9.0 + uTime * 4.0 + fe * 2.0);
      b = vec2(s * aspect * (0.62 + 0.25 * snap), up > 0.0 ? 0.3 - 0.08 * fe + ripple + 0.06 * snap : -0.05 - 0.06 * fe + ripple - 0.05 * snap);
      level = 0.13 * 16.0 / float(K);
    } else {
      // A fan, scanning; the kick throws it wide and back, the snare
      // further; a landing throws it across the whole room.
      highp float aim = (0.3 + 0.4 * rigE) * sin(uBeats * PI * (rigE > 0.68 ? 0.5 : 0.25) + fe * 2.1);
      // The bass swings each fan.
      aim += 0.35 * uBass * sin(uBeats * PI + fe * 1.7);
      float spread = (0.14 + 0.3 * rigE) * (1.0 + 1.3 * snap) + 0.45 * uSnare;
      aim = mix(aim, 0.0, smoothstep(0.3, 0.8, drop));
      spread = mix(spread, 1.45, smoothstep(0.3, 0.8, drop));
      // Sixteen crisp beams (twelve thrown wide for a drop; eight on the
      // TV), not a wedge.
#ifdef FILM
      int every = drop > 0.05 ? max(K / 12, 1) : max(K / 16, 1);
#else
      int every = 2;
#endif
      float reach = 1.6;
      if (build > 0.05) {
        // The countdown: each emitter's fan closes on the focus, a beam
        // more and a little tighter every beat.
        // Its beams aim along a span through the focus, so they cross in
        // a web, not a wedge; the span closes beat by beat.
        float left = min(beatsLeft(), 16.0);
        float n = clamp(13.0 - floor(left / 2.0), 5.0, 12.0);
        every = max(K / 12, 1);
        float slot = float(k / every);
        if (slot >= n) {
          nowhere();
          return;
        }
        s = (slot + 0.5) / n * 2.0 - 1.0;
        vec2 toFocus = focus + vec2(s * (0.04 + 0.035 * left), 0.0) - a;
        aim = atan(toFocus.x, up * toFocus.y);
        spread = 0.0;
        reach = length(toFocus) * 1.3;
      }
      if (k % every != 0) {
        nowhere();
        return;
      }
      float angle = aim + s * spread;
      b = a + vec2(sin(angle), up * cos(angle)) * reach;
      level = (0.32 + 0.5 * uSnare) * (drop > 0.05 ? 0.85 : 1.0);
      // A build's beams brighten with the seconds left, flashing on each beat.
      if (build > 0.05) {
        // Each beam dimmer as they gather, so the crossing stays lines.
        float n = clamp(13.0 - floor(min(beatsLeft(), 16.0) / 2.0), 5.0, 12.0);
        level = (0.35 + 0.4 * uCueBuild) * (1.0 + 0.8 * onBeat(8.0)) * 4.0 / (n + 2.0);
      }
    }
    level *= max(awake, build);
  } else {
    // The melody line, drawn by fast beams, its persistence left by the
    // room's trails.
    int j = id - 4 * K;
    int G = quads - 4 * K;
    hue = laserHue(2);
    {
      // The melody, as a line across the rig: now at the left, the next
      // two bars running right; its height the melody's, its light how
      // clearly a lead sings, kicked up where the kicks are coming.
      int seg = j;
      int S = G;
      highp float t0 = float(seg) / float(S);
      highp float t1 = float(seg + 1) / float(S);
      highp float span = 8.0 * uBeatSeconds;
      vec2 e0 = melodyPoint(t0 * span);
      vec2 e1 = melodyPoint(t1 * span);
      float R = rigHalf() * 0.75;
      a = vec2(mix(-R, R, t0), e0.x);
      b = vec2(mix(-R, R, t1), e1.x);
      float sings = smoothstep(0.08, 0.3, 0.5 * (e0.y + e1.y));
      // Brightest at now, fading into the future.
      level = sings * (0.3 + 0.9 * exp(-t0 * 3.0)) * (calm > 0.5 ? 0.5 : 0.8 + 0.3 * uHit);
      level *= 1.0 - 0.8 * build;
      hue = pal(0.5 * (e0.x + e1.x) * 1.5 + 0.3);
      hue /= max(peakOf3(hue), 0.05);
    }
  }
  level *= dark;
  if (level < 0.004) {
    nowhere();
    return;
  }

#ifdef FILM
  float width = pixels(13.0);
#else
  float width = pixels(7.0);
#endif
  // The melody line: thin and hard, not a chart.
  if (id >= 4 * K) width *= 0.8;
  vec2 uv;
  vec2 sa = toScreen(a);
  vec2 sb = toScreen(b);
  vec2 at = beam(sa, sb, width, corner, uv);
  gl_Position = placed(at);
  vAcross = uv.y;
  vCore = pixels(1.6) / (0.5 * width);
  // The landing burns them white.
  vColor = mix(hue, uColorHot, 0.45 * smoothstep(0.8, 1.0, drop)) * level;
  vWorld = at;
}
