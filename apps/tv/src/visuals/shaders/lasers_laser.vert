// LASERS (lasers): razor-thin beams in pure single hues, added over the
// room and the moving heads. Comes after lasers.glsl (`with_scene`).
//
// Everything is placed in the room and seen through the shot's camera
// (`camera3D`), so fans tilt out over the crowd and recede into the rig.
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
// pitch from the score, as a ribbon running from the back of the stage
// (two bars ahead) to the front (now), kicked up where the kicks are
// coming. A slow song wakes the
// fans only for its biggest swells.

out float vAcross;
out float vCore;
out vec3 vColor;
out highp vec2 vWorld;
// The video wall on screen (centre, half size) and this vertex's place,
// so the lasers thin over the cover.
out vec3 vWall;
out highp vec2 vScreen;

// Emitter `e`'s colour: pure accents and the anchor (chrome for a neutral
// cover, but for the third bank, which keeps its accent).
vec3 laserHue(int e) {
  vec3 c = e == 0 ? uColorE : (e == 1 ? uColorF : (e == 2 ? uColorA : uColorD));
  c = rigHue(c, e == 2);
  return c / max(peakOf3(c), 0.05);
}

void nowhere() {
  gl_Position = NOWHERE;
  vAcross = 0.0;
  vCore = 1.0;
  vColor = vec3(0.0);
  vWorld = vec2(0.0);
  vWall = vec3(0.0, 0.0, -1.0);
  vScreen = vec2(0.0);
}

// The melody `ahead` seconds from now: its height on the rig and how
// clearly it sings; the coming kicks bump it.
vec2 melodyPoint(highp float ahead) {
  // Smoothed over two fifths of a second, so it curves rather than steps.
  float h = (score(SCORE_MELODY, ahead - 0.2) + 2.0 * score(SCORE_MELODY, ahead - 0.1) + 3.0 * score(SCORE_MELODY, ahead)
    + 2.0 * score(SCORE_MELODY, ahead + 0.1) + score(SCORE_MELODY, ahead + 0.2)) / 9.0;
  float lead = score(SCORE_LEAD, ahead);
  float kick = score(SCORE_KICK, ahead);
  return vec2(h + 0.15 * kick, lead);
}

// The fan direction for aim `angle` in the emitter's plane, tilted
// `tilt` toward the crowd; `up` is 1 firing up from the stage, -1 down
// from the truss.
highp vec3 fanDir(highp float angle, float up, float tilt) {
  return normalize(vec3(sin(angle), up * cos(angle) * cos(tilt), cos(angle) * sin(tilt)));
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
  float dark = 1.0 - 0.75 * uStop;
  highp vec3 focus = focusPoint3D();

  highp vec3 a;
  highp vec3 b;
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
    float xs[4] = float[4](0.3, -0.55, 0.8, -0.92);
    // Where the emitters hang is set per part of the song: along the
    // stage's front edge firing up, or under the middle arch firing down.
    float up = calm < 0.5 && hash12(vec2(uSection * 5.0 + 2.0, uSeed * 7.0)) > 0.55 ? -1.0 : 1.0;
    a = up > 0.0 ? vec3(xs[e] * 2.6, STAGE_Y + 0.03, 1.0 - 0.06 * xs[e] * xs[e])
                 : vec3(xs[e] * 2.6, TRUSS_Y - 0.12, MID_ARCH_Z);
    hue = laserHue(e);
    // How far the fan leans out over the crowd: swaying with the bass,
    // thrown forward by the kick, all the way out at a landing.
    float tilt = 0.35 + 0.25 * sin(uBeats * PI * 0.125 + fe * 1.9) + 0.25 * uBass + 0.3 * snap;
    tilt = mix(tilt, 1.0, smoothstep(0.3, 0.8, drop));
    tilt *= up > 0.0 ? 1.0 : 0.8;
    bool sheet = e < 2 && (hash12(vec2(phrase * 1.3 + fe, uSeed * 37.0)) < 0.45 || (calm < 0.5 && programme() == 3)) && rigE > 0.45
      && drop < 0.05 && build < 0.05;
    float reach = 7.0;
    if (sheet) {
      // A sheet: so many beams so close it reads as a plane over the
      // crowd, its far edge rippling with the bass and jolted by the kick.
      float ripple = (0.05 + 0.18 * uBass) * sin(s * 9.0 + uTime * 4.0 + fe * 2.0);
      float spread = 1.1 + 0.2 * snap;
      b = a + fanDir(s * spread, up, 1.15 + ripple + 0.15 * snap) * reach;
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
      highp vec3 dir = fanDir(aim + s * spread, up, tilt);
      if (build > 0.05) {
        // The countdown: each emitter's beams aim along a span through
        // the focus, so they cross in a web there; the span closes and a
        // beam joins every two beats.
        float left = min(beatsLeft(), 16.0);
        float n = clamp(13.0 - floor(left / 2.0), 5.0, 12.0);
        every = max(K / 12, 1);
        float slot = float(k / every);
        if (slot >= n) {
          nowhere();
          return;
        }
        s = (slot + 0.5) / n * 2.0 - 1.0;
        highp vec3 toFocus = focus + vec3(s * (0.06 + 0.05 * left), 0.0, 0.03 * s * left) - a;
        dir = normalize(toFocus);
        reach = length(toFocus) * 1.35;
      }
      if (k % every != 0) {
        nowhere();
        return;
      }
      b = a + dir * reach;
      // Lasers into the back of the stage stop at the wall.
      if (b.z < WALL_Z) b = a + (b - a) * (WALL_Z - a.z) / min(b.z - a.z, -1e-4);
      level = (0.32 + 0.5 * uSnare) * (drop > 0.05 ? 0.6 : 1.0);
      // A build's beams brighten with the seconds left, flashing on each beat.
      if (build > 0.05) {
        // Each beam dimmer as they gather, so the crossing stays lines.
        float n = clamp(13.0 - floor(min(beatsLeft(), 16.0) / 2.0), 5.0, 12.0);
        level = (0.35 + 0.4 * uCueBuild) * (1.0 + 0.8 * onBeat(8.0)) * 4.0 / (n + 2.0);
      }
    }
    level *= max(awake, build);
  } else {
    // The melody, as a ribbon through the rig: now at the front left,
    // the next two bars running back and right into the stage; its
    // height the melody's, its light how clearly a lead sings.
    // The first half of its segments draw the ribbon, a band with real
    // width; the second half hang a faint curtain of its colour from it
    // down to the floor, so its height reads in the room.
    int j = id - 4 * K;
    int S = (quads - 4 * K) / 2;
    bool mirror = j >= S;
    if (mirror) j -= S;
    highp float t0 = float(j) / float(S);
    highp float t1 = float(j + 1) / float(S);
    highp float span = 8.0 * uBeatSeconds;
    vec2 e0 = melodyPoint(t0 * span);
    vec2 e1 = melodyPoint(t1 * span);
    // It rises off the floor at the front of the stage (now) and runs back
    // into it, its height the pitch.
    float y0 = 0.08 + (0.35 + 1.1 * e0.x) * smoothstep(0.0, 0.12, t0);
    float y1 = 0.08 + (0.35 + 1.1 * e1.x) * smoothstep(0.0, 0.12, t1);
    a = vec3(mix(-1.6, 1.4, t0), STAGE_Y + y0, mix(1.0, WALL_Z + 0.25, t0));
    b = vec3(mix(-1.6, 1.4, t1), STAGE_Y + y1, mix(1.0, WALL_Z + 0.25, t1));
    float sings = smoothstep(0.08, 0.3, 0.5 * (e0.y + e1.y));
    // Brightest at now, fading into the future.
    level = sings * (0.3 + 0.9 * exp(-t0 * 3.0)) * (calm > 0.5 ? 0.5 : 0.8 + 0.3 * uHit);
    if (mirror) level *= 0.16;
    level *= 1.0 - 0.8 * build;
    hue = rigHue(coverSwatch(int(lookNumber())), false);
    hue /= max(peakOf3(hue), 0.05);
  }
  level *= dark;
  if (level < 0.004) {
    nowhere();
    return;
  }

  Cam3D cam = camera3D();
  if (!clipSegmentToNear(cam, a, b)) {
    nowhere();
    return;
  }
  highp vec3 pa = project3D(cam, a);
  highp vec3 pb = project3D(cam, b);
  bool melody = id >= 4 * K;
  bool curtain = melody && id - 4 * K >= (quads - 4 * K) / 2;
#ifdef FILM
  float width = pixels(13.0);
#else
  float width = pixels(7.0);
#endif
  float z = 0.5 * (pa.z + pb.z);
  vec2 uv;
  vec2 at;
#ifndef FILM
  // The TV leaves the melody's curtain out: a sheet of additive pixels.
  if (curtain) {
    nowhere();
    return;
  }
#endif
  if (curtain) {
    // The curtain: from the ribbon straight down to the floor, fading out
    // toward it.
    uv = quadCorner(corner);
    highp vec3 top = mix(a, b, uv.x);
    highp vec3 w = uv.y > 0.0 ? top : vec3(top.x, STAGE_Y, top.z);
    highp vec3 pw = project3D(cam, w);
    if (pw.z < NEAR_Z) {
      nowhere();
      return;
    }
    at = pw.xy;
    level *= uv.y > 0.0 ? 1.0 : 0.0;
    level *= exp(-0.12 * max(z - 3.0, 0.0));
    vAcross = 0.0;
    vCore = -1.0;
  } else {
    if (melody) {
      // The ribbon: 9 cm across in the room, so it widens toward the
      // camera and thins into the stage, fading in its haze.
      width = max(0.09 * cam.focal / max(z, NEAR_Z), pixels(9.0));
      level *= exp(-0.12 * max(z - 3.0, 0.0));
    }
    at = beam(pa.xy, pb.xy, width, corner, uv);
    vAcross = uv.y;
    vCore = melody ? max(0.45, pixels(1.6) / (0.5 * width)) : pixels(1.6) / (0.5 * width);
  }
  gl_Position = placed(at);
  // The landing burns them hot.
  vColor = hue * level * (1.0 + 0.8 * smoothstep(0.8, 1.0, drop));
  vWorld = vec2(mix(a.x + 0.6 * a.z, b.x + 0.6 * b.z, uv.x), mix(a.y, b.y, uv.x));
  vScreen = at;
  vec4 cfg = stageConfig();
  highp vec3 wc = project3D(cam, vec3(cfg.xy, WALL_Z));
  vWall = wc.z > NEAR_Z ? vec3(wc.xy, cfg.z * cam.focal / wc.z) : vec3(0.0, 0.0, -1.0);
}
