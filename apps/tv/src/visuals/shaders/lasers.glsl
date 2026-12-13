// LASERS: a headline set seen from the crowd, where the show is drawn
// from the song itself. A truss across the top carries 24 moving heads
// whose beams cut down through dark haze; laser fans scan up from the
// stage's edge; the album cover plays on a video wall of 4 x 4 panels,
// placed and sized per part of the song; a line of laser draws the
// melody of the next two bars across the rig; the LED lip under the stage
// is the score, the coming kicks and snares riding in from both ends to
// meet in the middle as they are heard; a wet floor mirrors it all over
// the crowd's heads.
//
// Programmed like a lighting desk running a chase list: a new programme
// every four bars, its order set by the part of the song (looks cut on
// the backbeat; a fan shaped by the spectrum about to play; a tunnel of
// beams turning round the focus; a wave rolling along the truss with the
// lasers in sheets). Between kicks the rig pans a step each eighth note
// and the bass sweeps it. Every kick re-aims the heads (they hold the new
// aim for the beat), throws every fan wide, pushes the wall's panels out
// and pushes the camera in; any snare swaps every beam to the palette's
// other side, flips half the wall's panels and the look; the hats step a
// chase along the beams and the truss lights; one hero head follows the
// voice's pitch. A build counts down a beat at a time: the beams close on
// the middle, each of the last four beats a big step, the fans gain a
// beam, the lip fills in from its ends with a white-hot edge; the rig
// stays lit through the last beat, under the engine's iris; the landing
// snaps all 24 out with white-hot cores. A ballad is a slow stage of wide
// soft beams in warm and cool hues, swaying with the strums.
//
// Four draws. This file's `main` is the room: haze lit by what lit it last
// frame, short trails, the video wall, the truss, the LED lip, the floor's
// reflection and the crowd. Then three added layers, which share the rig
// below (`with_scene`): the beams (`lasers.vert`), the lasers
// (`lasers_laser.vert`) and the lenses and truss lights (`lasers_lens.vert`).

const float TRUSS_Y = 0.43;
const float LENS_Y = 0.395;
// The stage's edge: the floor and its reflection below.
const float FLOOR_Y = -0.18;
const float LIP = 0.034;
const float CROWD_Y = -0.4;
const int FIXTURES = 24;
// The LED wall: the cover, centred a little right, behind the beams.
// The video wall's place and size are set per part of the song (a big
// wall, a smaller one off to a side), so a verse and a chorus are staged
// differently: see `wallFrame`.

// Where a build pulls every beam.
highp vec2 focusPoint() {
  return vec2(0.1, -0.02);
}

// The video wall: its centre and half size, a layout for each part of the
// song.
vec3 wallFrame() {
  float h = hash12(vec2(uSection * 3.0 + 5.0, uSeed * 11.0));
  if (h < 0.4) return vec3(0.1, 0.1, 0.28);
  if (h < 0.7) return vec3(-0.32, 0.12, 0.24);
  return vec3(0.0, 0.14, 0.31);
}

// 1 when the palette's hues sit close together (one hue family), so the
// rig forces their opposite onto half of itself.
float paletteNarrow() {
  vec3 a = normalize(pal(0.0) + 0.001);
  vec3 b = normalize(pal(0.5) + 0.001);
  return smoothstep(0.88, 0.97, dot(a, b));
}

// Half the truss's width.
highp float rigHalf() {
  return uRes.x / uRes.y * 0.46;
}

// 1 for a slow song (under about 100 beats a minute; its beat wanders,
// so the edge is sharp and low): a calm stage whatever its sections do.
float slowSong() {
  return smoothstep(0.55, 0.6, uBeatSeconds);
}

// How hard the rig runs, 0 calm to 1 the drop.
float rigEnergy() {
  // The section's intensity, nudged by how loud it is now.
  float e = uIntensity + 0.3 * (uEnergy - 0.5) + 0.3 * uCueClimax;
  e = e * mix(0.65, 1.0, clamp(uDrums * 2.0, 0.0, 1.0)) - 0.3 * slowSong();
  return clamp(e, 0.0, 1.0);
}

// 1 while a build is under way.
float building() {
  return uCueIn < 90.0 ? 1.0 : 0.0;
}

// The build's last beat was once black but one beam; the engine's iris
// now closes the picture there, so the rig stays lit and wound up under
// it. Kept as 0 so its uses read as before.
float blackout() {
  return 0.0;
}

// The latest landing, 1 on its frame and gone over two bars: a drop's,
// or a quieter landing's (`uCueSince`), which `uDrop` leaves out.
float landing() {
  highp float beats = uCueSince / max(uBeatSeconds, 0.2);
  float cue = uCueLanded * clamp(1.0 - beats / 8.0, 0.0, 1.0) * step(uCueSince, 90.0);
  return max(uDrop, cue);
}

// The shape of the latest landing whatever its size: 1 on its frame,
// held for a beat, gone after six. A quiet song's landing snaps the rig
// out as fully as a drop's.
float landed() {
  highp float beats = uCueSince / max(uBeatSeconds, 0.2);
  float fresh = step(uCueSince, 90.0) * step(0.15, uCueLanded);
  return fresh * (1.0 - smoothstep(1.0, 6.0, beats));
}

// The kick as a snap: up at once, gone within a sixth of a beat or so.
float kickSnap() {
  return smoothstep(0.35, 0.9, uHit);
}

// Any kick heard now, a ballad's soft thump included: what moves the rig.
float kickNow() {
  return max(smoothstep(0.3, 0.85, uHit), smoothstep(0.35, 0.9, uKick));
}

// How hard the beat playing began: the score's kick (or snare) at its
// start, so a kick re-aims the heads and they hold there for the beat.
float beatStruck() {
  highp float since = fract(uBeats) * uBeatSeconds;
  float k = score(SCORE_KICK, -since + 0.03);
  float s = score(SCORE_SNARE, -since + 0.03);
  return max(max(k, 0.7 * s), smoothstep(0.3, 0.8, uHit) * step(fract(uBeats), 0.3));
}

// How far the landing has thrown the heads into their full-width fan.
float fanOutOf(float drop) {
  return max(smoothstep(0.55, 0.9, drop), smoothstep(0.2, 0.7, landed()));
}

// Beats until a build lands (99 when none is), whole beats only, so the
// countdown steps on each beat.
float beatsLeft() {
  return building() > 0.5 ? ceil(uCueIn / max(uBeatSeconds, 0.2) - 0.05) : 99.0;
}

// The haze's tint: deep violet, leaning toward the palette's deep colour
// (wine, indigo), saturated: never a grey mix nor a dark shade of yellow,
// whatever the cover.
vec3 hazeTint() {
  vec3 d = uColorC / max(peakOf3(uColorC), 0.05);
  vec3 t = mix(vec3(0.42, 0.1, 1.0), d, 0.35);
  t = saturate3(t / max(peakOf3(t), 0.05), 1.4);
  // A ballad's is a lighter lavender, so its lit haze reads as light.
  return mix(t, vec3(0.8, 0.5, 1.0), 0.35 * slowSong());
}

// The camera: a shot for every eight bars (wide, low, close on the right,
// a slow drift in a ballad), pushed in and tilted by the kick, pulled back
// by a landing. x, y: where it looks; z: its zoom; w: its roll.
highp vec4 camera() {
  highp float shot = floor(uBeats / 32.0);
  float h = hash12(vec2(shot + 13.0 * uSection, uSeed * 53.0 + 7.0));
  float h2 = fract(h * 13.7);
  float calm = slowSong();
  highp vec4 c = vec4(0.0, 0.0, 1.0, 0.0);
  if (h < 0.3) {
    c = vec4(0.0, 0.0, 0.97, 0.0);
  } else if (h < 0.55) {
    c = vec4(-0.06, 0.05, 1.1, -0.03);
  } else if (h < 0.8) {
    c = vec4(0.16, 0.02, 1.2, 0.025);
  } else {
    c = vec4(-0.1, -0.04, 1.06, 0.04);
  }
  c.w *= h2 * 2.0 - 1.0;
  // A ballad drifts instead of cutting.
  if (calm > 0.01) {
    highp float t = uBeats * 0.02;
    vec2 drift = vec2(sin(t), sin(t * 1.3));
    c = mix(c, vec4(0.05 * drift.x, 0.02 * drift.y, 1.04 + 0.03 * drift.y, 0.01 * drift.x), calm);
  }
  float snap = kickSnap();
  c.z *= 1.0 + 0.035 * snap * (1.0 - calm) - 0.06 * smoothstep(0.7, 1.0, landing());
  c.y -= 0.012 * snap * (1.0 - calm);
  // Through a build, closer and closer on the focus.
  c.xy = mix(c.xy, focusPoint() * 0.5, uCueBuild * building());
  c.z *= 1.0 + 0.12 * uCueBuild * building();
  return c;
}

highp vec2 viewOf(highp vec2 w, highp vec4 c) {
  return rot(c.w) * ((w - c.xy) * c.z);
}

highp vec2 toScreen(highp vec2 w) {
  return viewOf(w, camera());
}

// The look the moving heads hold: it cuts to a new one on each backbeat
// (where the snare is), once a bar in music without drums.
highp float lookNumber() {
  highp float bar = floor((uBeats - uBar * 4.0) / 4.0 + 0.5);
  float drumsy = step(0.3, uDrums) * (1.0 - slowSong());
  return drumsy > 0.5 ? bar * 2.0 + step(0.245, uBar) + step(0.745, uBar) : floor(bar / 2.0);
}

// The desk's chase list: which programme the rig runs, a new one every
// sixteen beats (four bars), never the same twice running, its order set
// by the part of the song. 0: looks cut on the backbeat; 1: the fan is
// the shape of the spectrum about to play; 2: a tunnel, every beam aimed
// round a turning ring; 3: a wave rolling along the truss, the lasers in
// sheets.
int programme() {
  highp float n = floor(uBeats / 16.0);
  float h = hash12(vec2(uSection * 7.0 + 1.0, uSeed * 31.0 + 1.0));
  float stride = h < 0.5 ? 1.0 : 3.0;
  return int(mod(n * stride + floor(h * 8.0), 4.0));
}

#ifdef LAYER
// One moving head's state this frame, worked out the same by the beams
// and the lenses.
struct Fixture {
  vec2 lens;
  // Off straight down, toward +x, in radians.
  float angle;
  // How bright its beam is (0: off) and its lens.
  float level;
  float lensLevel;
  vec3 color;
  // How white-hot its core is (the landing).
  float white;
  // The beam's width far out.
  float width;
};

Fixture fixture(int i) {
  Fixture fx;
  float rigE = rigEnergy();
  float calm = slowSong();
  float build = building() * smoothstep(0.0, 0.5, uCueBuild);
  float drop = landing();
  float dark = blackout();
  highp float x = ((float(i) + 0.5) / float(FIXTURES) * 2.0 - 1.0) * rigHalf();
  fx.lens = vec2(x, LENS_Y);
  float xn = x / rigHalf();
  float side = xn < 0.0 ? -1.0 : 1.0;
  // Pairs counted from the ends in: 0 outermost, 11 the middle pair.
  int pair = min(i, FIXTURES - 1 - i);

  // How many beams: 6 in quiet parts, 12 (and always in a ballad), 24 at
  // the drop. A build and any landing light all 24.
  int every = rigE > 0.7 || drop > 0.05 || build > 0.05 ? 1 : (rigE > 0.42 || calm > 0.5 ? 2 : 4);
#ifndef FILM
  // The TV draws at most 12 (each brighter): the cones are its cost.
  every = max(every, 2);
#endif
  float shown = (pair % every) == (every == 1 ? 0 : 1) ? 1.0 : 0.0;
  // Its place among the beams shown, for its colour.
  int k = pair / every;
  highp float sixteenth = floor(uBeats * 4.0);

  // The look: a fan out, a V in, both sides panned, scissors, straight
  // down, or the score (each beam lit by the kick or snare coming at it,
  // the outer ones furthest ahead, so light runs in to the middle pair
  // and hits as the drum does). It cuts on the backbeat, and any snare
  // heard flips it while it sounds. Over it, a slow sweep.
  highp float look = lookNumber() + 0.5 * step(0.35, uSnare);
  float h1 = hash12(vec2(look, uSeed * 91.0));
  float h2 = hash12(vec2(look + 17.0, uSeed * 13.0));
  float spread = 0.15 + 0.55 * h2;
  // Each cut lands on a different kind of look from the one before.
  float kind = mod(floor(look) * 2.0 + floor(h1 * 2.0) + 2.0 * step(0.25, fract(look)), 6.0);
  float scoreLook = 0.0;
  float angle;
  if (kind < 0.5) angle = side * (0.12 + spread * abs(xn));
  else if (kind < 1.5) angle = -side * (0.1 + 0.5 * spread * (1.0 - abs(xn)));
  else if (kind < 2.5) angle = (h2 - 0.5) * 1.4 + 0.15 * xn;
  else if (kind < 3.5) angle = -side * spread + 0.2 * xn;
  else if (kind < 4.5) angle = 0.08 * xn + side * 0.5 * spread * step(0.5, fract(float(pair) * 0.5));
  else {
    scoreLook = hasScore();
    angle = -side * (0.08 + 0.4 * abs(xn));
  }
  highp float period = calm > 0.5 || rigE < 0.35 ? 16.0 : 8.0;
  highp float ph = uBeats * TAU / period - float(pair) * 0.13;
  angle += side * (0.08 + 0.2 * rigE) * sin(ph);
  if (calm > 0.5) {
    // A ballad: wide, slow, and swaying with the strums.
    angle = side * (0.15 + 0.35 * abs(xn)) + side * 0.18 * sin(ph);
    angle += 0.12 * sin(ph * 1.7 + float(pair)) * uBass;
  }
  // The melody: the middle pair tilts with its height.
  if (pair == FIXTURES / 2 - 1) {
    angle = mix(angle, side * (0.05 + 0.85 * uMelody), clamp(uLead * 1.4, 0.0, 1.0));
  }

  // The programme running (calm songs and builds keep the looks).
  int prog = calm > 0.5 ? 0 : programme();
  float specLevel = 1.0;
  if (prog == 1) {
    // The coming spectrum: each beam's spread is its band's level two
    // beats ahead, lows in the middle, highs out at the ends.
    float sp = futureSpectrum(0.04 + 0.85 * abs(xn), 2.0 * uBeatSeconds);
    angle = side * (0.06 + 1.1 * sp * abs(xn) + 0.1 * sp);
    specLevel = 0.35 + 1.5 * sp;
  } else if (prog == 2) {
    // A tunnel: aimed round a ring about the focus that turns a step on
    // each beat.
    highp float turn = (float(i) / float(FIXTURES)) * TAU + beatSteps() * 0.4;
    vec2 ring = focusPoint() + vec2(cos(turn) * 0.62, sin(turn) * 0.3 - 0.12);
    vec2 to = ring - fx.lens;
    angle = atan(to.x, -to.y);
  } else if (prog == 3) {
    // A wave rolling along the truss, two beats a crest.
    angle = 0.6 * sin(xn * 5.0 - uBeats * PI * 0.5) + 0.1 * xn;
  }

  // Between the kicks: the whole rig pans a step every eighth note, and
  // the bass sweeps it.
  highp float eighth = floor(uBeats * 2.0);
  float stepT = smoothstep(0.0, 0.25, fract(uBeats * 2.0));
  float pan0 = sin(eighth * 2.3 + uSeed) ;
  float pan1 = sin((eighth + 1.0) * 2.3 + uSeed);
  angle += 0.09 * mix(pan0, pan1, stepT) * (1.0 - calm) * (1.0 - build);
  angle += side * 0.14 * uBass * sin(uBeats * PI + float(pair) * 0.4) * (1.0 - build);

  // Every kick re-aims the heads, and they hold there for the beat (gently
  // in a ballad, but they move).
  highp float beat = floor(uBeats);
  float reaim = (hash12(vec2(float(pair) + 3.0 * side, beat + uSeed * 7.0)) - 0.5);
  float struck = beatStruck() * (1.0 - fanOutOf(drop));
  angle += reaim * struck * mix(0.5, 0.16, calm) * (1.0 - build);
  // ...and throws every beam out and back as it hits.
  angle += side * (0.04 + 0.26 * rigE) * kickNow() * mix(1.0, 0.35, calm) * (1.0 - 0.6 * build);

  // The hero: one head follows the voice's pitch, low left to high right,
  // while a lead sings.
  float hero = float(i == FIXTURES / 2) * smoothstep(0.15, 0.4, uLead) * (1.0 - calm);
  angle = mix(angle, (uMelody - 0.5) * 1.5, hero);

  // A build pulls every beam onto the focus, a little tighter each beat:
  // the beams cross over a span that closes beat by beat.
  highp vec2 focus = focusPoint();
  float left = beatsLeft();
  // The last four beats each a big step tighter.
  float spanW = left <= 4.0 ? 0.03 + 0.07 * (left - 1.0) : 0.25 + 0.02 * (min(left, 16.0) - 4.0);
  vec2 target = focus + vec2(xn * spanW, 0.0);
  vec2 d = target - fx.lens;
  angle = mix(angle, atan(d.x, -d.y), build);

  // The landing: all 24 snap out into one full-width fan.
  float fanOut = fanOutOf(drop);
  angle = mix(angle, xn * 1.3, fanOut);
  fx.angle = angle;

  // The last beat of a build: only the middle beam, straight at the focus.
  float lone = float(i == FIXTURES / 2) * dark;
  float level = (0.42 + 0.35 * rigE) * (1.0 + 0.25 * uHit);
  #ifdef FILM
  level *= max(shown, step(0.05, drop));
#else
  level *= shown;
#endif
  // More beams, each dimmer, so a drop fills the room with beams, not white.
  level *= every == 1 ? 0.45 : (every == 2 ? 0.75 : 1.0);
  // A build burns brighter toward its landing, a flash on every beat.
  level *= 1.0 + (0.5 * uCueBuild + 0.6 * onBeat(7.0) * uCueBuild + 0.25 * max(0.0, 5.0 - left)) * building();
  // The hats: a chase steps along the beams, a sixteenth a step.
  float chase = float(int(mod(float(k) + sixteenth, 3.0)) == 0);
  level *= 1.0 + smoothstep(0.15, 0.6, uHat) * (1.6 * chase - 0.5) * mix(1.0, 0.8, calm);
  // The score look: lit by the drum coming at it.
  if (scoreLook > 0.5) {
    highp float ahead = abs(xn) * 1.2 * uBeatSeconds;
    float coming = max(score(SCORE_KICK, ahead), 0.8 * score(SCORE_SNARE, ahead));
    level *= 0.2 + 2.0 * coming;
  }
  level *= specLevel;
  level = mix(level, max(level, 0.9), hero * shown) + hero * 0.5 * (1.0 - shown);
  level *= 1.0 - dark;
  level = max(level, lone * 1.4);
  level *= 1.0 - 0.7 * uStop;
  fx.level = level;
  if (lone > 0.5) fx.angle = atan(focus.x - fx.lens.x, fx.lens.y - focus.y);

  // The lenses glow even when dark; on the hats they sparkle (lasers_lens).
  fx.lensLevel = max(level, 0.3 * shown * (1.0 - dark) + 0.25 * dark);

  // Colour: each beam shown takes the next hue of the palette, and every
  // two bars the whole truss takes the next one, rolling across from the
  // left over a beat. A snare heard swaps every beam to the palette's
  // other side. A ballad sets warm rose and amber against the palette's
  // cool, beam by beam, trading places each bar and on the snare.
  highp float roll = floor((uBeats + float(FIXTURES - 1 - i) * 0.04) / 8.0);
  float snared = step(0.35, uSnare);
  // Each part of the song pairs the hues its own way; a chorus comes back as itself.
  float part = hash12(vec2(uSection, 3.7 + uSeed));
  vec3 hue = pal(float(k) * (0.25 + 0.25 * step(0.5, part)) + roll * 0.25 + part + 0.5 * snared * (1.0 - calm));
  int barNo = int(floor(uBeats / 4.0)) + int(snared);
  if (calm > 0.5) {
    int slot = (k + barNo) % 3;
    hue = slot == 0 ? vec3(1.0, 0.32, 0.48) : (slot == 1 ? vec3(1.0, 0.62, 0.22) : hue);
  } else if ((every == 4 || paletteNarrow() > 0.5) && k % 2 == 1) {
    vec3 turned = max(hueTurn(hue, 0.5), 0.0);
    hue = turned * peakOf3(hue) / max(peakOf3(turned), 0.05);
  }
  fx.color = hue;
  // A chord change rolls a flash of the hot white across the truss.
  float front = 1.0 - uChordChange;
  float flash = step(0.05, uChordChange) * exp(-pow((xn * 0.5 + 0.5) - front, 2.0) * 60.0);
  // The lone beam is marked by a white over 1.5 (lasers.frag draws it solid).
  fx.white = max(max(max(smoothstep(0.5, 0.9, drop), landed()), 0.7 * flash), 0.8 * hero) + 2.0 * lone;
  fx.width = (0.05 + 0.08 * uBass + 0.1 * (1.0 - rigE) + 0.24 * calm) * (every == 1 ? 0.7 : 1.0);
  // Narrow through a build and at the landing: light in the cores.
  fx.width *= (1.0 - 0.4 * build) * (1.0 - 0.4 * fanOut) * (1.0 - 0.6 * lone);
  return fx;
}
#endif

#ifndef LAYER
// Centered coordinates to the texture's.
highp vec2 toUv(highp vec2 p) {
  return vec2(p.x * uRes.y / uRes.x, p.y) + 0.5;
}

void main() {
  highp vec2 p = centered();
  // Worked out once: the camera, and where this pixel is in the room.
  highp vec4 cam = camera();
  highp vec2 w = rot(-cam.w) * p / cam.z + cam.xy;
  float rigE = rigEnergy();
  float land = landing();
  float dark = blackout();
  float snap = kickSnap();
  vec3 tint = hazeTint();

  // The haze: two slow layers of fbm drifting through the room, thicker
  // with the bass, in the deep tint: lit only where light is.
  highp vec2 hq = w * vec2(1.4, 2.6) + vec2(0.045, -0.02) * uDrive * 0.6;
#ifdef FILM
  hq += 0.35 * fbmSlope(hq * 0.5 + 3.0);
#endif
  vec2 hz = fbm2(hq);
  float haze = hz.x * 0.75 + hz.y * 0.35;
  float density = 0.55 + 0.45 * uBass + 0.25 * (1.0 - rigE);
  float lift = smoothstep(LENS_Y, CROWD_Y, w.y);
  // Near black, in the cover's strong hue; darker still through a build.
  float buildDark = building() * smoothstep(0.0, 0.4, uCueBuild);
  // A ballad's room is a lit indigo haze, not black: it fills the frame.
  vec3 room = tint * (0.012 + 0.05 * slowSong() + (0.075 + 0.1 * slowSong()) * haze * density) * (0.7 + 0.5 * lift);
  // A landing keeps its light in the beams' cores: the room drops away.
  room *= (1.0 - dark) * (1.0 - 0.3 * buildDark) * (1.0 - 0.6 * fanOutOf(land) * (1.0 - 0.6 * slowSong()));

  // The trails: last frame a touch larger about the focus (more on the
  // beat), fading back to the room.
  highp vec2 f = viewOf(focusPoint(), cam);
  float step60 = uDt * 60.0;
  float zoom = 1.0 - (0.004 + 0.006 * rigE + 0.01 * snap) * step60;
  highp vec2 q = f + (p - f) * zoom;
  vec3 prev = texture(uPrev, toUv(q)).rgb;
  float keep = 0.4 + 0.1 * rigE - 0.2 * land - 0.3 * dark;
  keep = mix(keep, 0.85, uStop);
  keep = pow(max(keep, 0.0), step60);

  // The haze scatters what lit it: the beams' light spread wide. On the
  // kick, the haze flares where beams cross (where it is brightest). A
  // landing keeps its light in the beams.
#ifdef FILM
  vec3 spread = vec3(0.0);
  for (int k = 0; k < 8; k++) {
    float a = float(k) * 2.39996 + haze * 3.0;
    float r = 0.012 + 0.013 * float(k);
    spread += texture(uPrev, toUv(q + r * vec2(cos(a), sin(a)))).rgb;
  }
  spread /= 8.0;
#else
  vec3 spread = prev;
#endif
  // The whole loop (trails plus scatter) stays well under a gain of one.
  vec3 glowing = max(spread - room, 0.0);
  float lum = dot(glowing, vec3(0.3, 0.5, 0.2));
  float scatter = (0.13 - 0.05 * rigE) * (0.5 + haze) * density * (1.0 - 0.7 * land) * (1.0 - dark);
  vec3 lit = glowing * scatter;
  lit += glowing * (lum / (1.0 + 2.0 * lum)) * (0.1 + 0.5 * uHit) * haze * (1.0 - land);
  vec3 color = room + lit + max(prev - room, 0.0) * keep;

  // The video wall: the cover at full detail behind the rig, graded to the
  // palette, cut into 4 x 4 panels with dark seams. The kick pushes the
  // panels at you (they swell over the seams, out from the middle, each a
  // little differently); a snare flips half of them edge-on and back,
  // mirrored, a new half each backbeat. The beams' scattered light falls
  // on it, so a dark, flat cover still shows where the rig lights it.
  vec3 wf = wallFrame();
  vec2 wq = (w - wf.xy) / wf.z;
  if (max(abs(wq.x), abs(wq.y)) < 1.08) {
    const float PANELS = 3.0;
    vec2 g = (wq * 0.5 + 0.5) * PANELS;
    vec2 panel = clamp(floor(g), 0.0, PANELS - 1.0);
    highp vec2 local = g - panel - 0.5;
    float h = hash12(panel + 17.0 * uSeed);
    float push = (smoothstep(0.25, 0.9, max(uHit, 0.8 * uKick)) + 0.35 * uBass) * (0.6 + 0.4 * h) * (1.0 - dark);
    vec2 outward = (panel + 0.5) / PANELS - 0.5;
    local = (local - outward * 0.2 * push) / (0.94 + 0.1 * push);
    float flips = step(0.5, hash12(panel + vec2(lookNumber(), 3.0)));
    float squash = mix(1.0, abs(cos(smoothstep(0.0, 1.0, uSnare) * 1.5)), flips * (1.0 - slowSong()));
    local.x /= max(squash, 0.05);
    float inPanel = step(abs(local.x), 0.5) * step(abs(local.y), 0.5) * step(abs(wq.x), 1.0 + 0.1 * push) * step(abs(wq.y), 1.0 + 0.1 * push);
    highp vec2 cuv = (panel + 0.5 + clamp(local, -0.5, 0.5)) / PANELS;
    vec3 c = cover(cuv);
    // Graded: its light stretched about the cover's own average (five
    // samples), so a dark cover's shapes come up; mapped through the
    // palette (violet darks, the anchor, hot highlights) where it is grey,
    // its own colour made vivid where it has some.
    const vec3 LUM = vec3(0.3, 0.5, 0.2);
    float mean = 0.2 * dot(cover(vec2(0.5)) + cover(vec2(0.25)) + cover(vec2(0.75)) + cover(vec2(0.25, 0.75)) + cover(vec2(0.75, 0.25)), LUM);
    float l = smoothstep(0.3 * mean, min(2.4 * mean + 0.1, 1.0), dot(c, LUM));
    float chroma = peakOf3(c) - min(min(c.r, c.g), c.b);
    vec3 anchor = uColorA / max(peakOf3(uColorA), 0.05);
    vec3 ramp = l < 0.5 ? mix(tint * 0.06, tint * 0.75, l * l * 4.0) : mix(mix(tint * 0.75, anchor, smoothstep(0.5, 0.7, l)), uColorHot * 0.8, smoothstep(0.9, 1.0, l));
    vec3 own = saturate3(c / max(peakOf3(c), 0.05), 1.7) * (0.15 + 0.95 * l);
    c = mix(ramp, own, smoothstep(0.06, 0.25, chroma) * smoothstep(0.15, 0.4, l));
    float scan = exp(-abs(cuv.y - (1.0 - uBar)) * 30.0);
    float level = (0.4 + 0.08 * push + 0.15 * scan * rigE) * (1.0 - 0.35 * fanOutOf(land));
    level *= (1.0 - dark) * (1.0 - 0.3 * buildDark);
    // A panel's edge: a hairline seam, and a rim when it is pushed out.
    float edge = smoothstep(0.5, 0.485, max(abs(local.x), abs(local.y)));
    // The rig's light on it counts most where the cover is dark.
    // A dark cover is lifted.
    level *= mix(1.5, 1.0, smoothstep(0.08, 0.3, mean));
    vec3 led = c * (level + min(1.6 * dot(spread, vec3(0.33)), 0.3) * (1.0 - 0.6 * l)) * edge * inPanel;
    // On the kick the gaps between the pushed panels go dark.
    color *= mix(1.0, 1.0 - 0.6 * push, step(max(abs(wq.x), abs(wq.y)), 1.0) * (1.0 - inPanel));
    color = color * mix(1.0, 0.35, inPanel) + led;
  }

  // The truss: two chords and a zigzag of struts, dark metal lit from
  // below by the lenses and catching the haze's light.
  highp float trussHalf = rigHalf() + 0.04;
  float ty = w.y - TRUSS_Y;
  float inTruss = step(abs(ty), 0.026) * step(abs(w.x), trussHalf);
  float chords = smoothstep(0.0045, 0.002, abs(abs(ty) - 0.021));
  highp float cell = w.x / 0.042;
  float zig = abs(fract(cell) - 0.5) * 2.0;
  float strut = smoothstep(0.006, 0.0025, abs(ty / 0.021 - (zig * 2.0 - 1.0)) * 0.021);
  float metal = max(chords, strut * 0.8) * inTruss;
  vec3 steel = tint * 0.03 + spread * 0.5 + uColorHot * 0.04 * smoothstep(0.0, -0.02, ty);
  color = mix(color, steel * (1.0 - 0.8 * dark), metal);

  // The stage's lip: an LED strip. Its top rows carry the spectrum; its
  // bottom row is the score: each coming kick (and snare, in the second
  // colour) rides in from both ends and meets in the middle as it is
  // heard, two seconds ahead at the ends. On the hats, a chase runs along.
  float lipY = w.y - FLOOR_Y;
  if (lipY > -LIP && lipY <= 0.0) {
    highp float aspectHalf = uRes.x / uRes.y * 0.5;
    float sx = abs(w.x) / aspectHalf;
    highp vec2 led = vec2(w.x / 0.011, lipY / 0.0085);
    vec2 ledCell = fract(led) - 0.5;
    float row = floor(-lipY / 0.0085);
    float bulb = smoothstep(0.5, 0.3, max(abs(ledCell.x), abs(ledCell.y)));
    vec3 ledColor;
    if (row < 2.5) {
      float level = spectrum(0.04 + sx * 0.8) * (0.7 + 0.6 * uHit);
      float on = step(row * 0.33, level * 1.2);
      // Through a build's last eight beats it fills in from both ends, a
      // step a beat, all of it lit on the last.
      float fill = building() * clamp(1.0 - (beatsLeft() - 1.0) / 16.0, 0.0, 1.0);
      float filled = step(1.0 - fill, sx);
      on = mix(on, filled, building());
      ledColor = pal(sx * 0.9 + uBeats * 0.03) * (0.15 * (1.0 - 0.8 * building()) + (1.4 + 1.2 * fill) * on);
      // Its edge: a white-hot cell where the fill has reached.
      ledColor += uColorHot * 2.5 * building() * step(0.02, fill) * step(abs(sx - (1.0 - fill)), 0.03);
      // The hat chase: a block of light running across, a sixteenth a step.
      highp float n16 = floor(uBeats * 4.0);
      float at = mod(floor(led.x) - n16 * 3.0, 24.0);
      ledColor += uColorHot * step(at, 2.5) * (0.2 + 1.5 * uHat) * rigE;
    } else {
      highp float ahead = sx * 2.0;
      float kick = score(SCORE_KICK, ahead);
      float snare = score(SCORE_SNARE, ahead);
      float now = exp(-sx * 30.0);
      ledColor = mix(uColorE, uColorHot, 0.4) * kick * 1.8 + mix(uColorF, uColorHot, 0.4) * snare * 1.8;
      ledColor += uColorHot * now * (0.3 + 1.5 * uHit);
      ledColor += tint * 0.04;
    }
    color = ledColor * bulb * (1.0 - 0.8 * dark) + tint * 0.01;
  }

  // The floor: wet, so it mirrors the room above the lip, rippled, deeper
  // in colour and fading as it comes toward you. The kick sends a ring of
  // light out across it from the middle.
  float below = FLOOR_Y - LIP - w.y;
  if (below > 0.0) {
    highp vec2 rw = vec2(w.x, FLOOR_Y - LIP + below);
#ifdef FILM
    float ripple = fbm(vec2(w.x * 3.0, below * 26.0 - uTime * 0.6)) - 0.5;
#else
    float ripple = 0.3 * sin(w.x * 17.0 + below * 90.0 - uTime * 3.0) * sin(w.x * 5.0 - below * 40.0);
#endif
    rw.x += ripple * (0.012 + 0.08 * below) * (1.0 + 2.0 * snap);
    vec3 mirrored = texture(uPrev, toUv(viewOf(rw, cam))).rgb;
    vec3 tint = mix(vec3(1.0), uColorB / max(peakOf3(uColorB), 0.05), 0.45);
    float fade = (0.55 + 0.35 * land * (1.0 - 0.7 * slowSong()) + 0.3 * snap) * exp(-below * 4.0);
    color = tint * (0.012 + 0.02 * slowSong() + 0.03 * haze) * (1.0 - dark) + mirrored * tint * fade;
    float ring = length(vec2(w.x - focusPoint().x, below * 5.0));
    color += mix(uColorD, uColorHot, 0.3) * exp(-abs(ring - (1.0 - uHit) * 0.9) * 40.0) * uHit * 0.5;
#ifdef FILM
    color += lit * 0.4 * smoothstep(0.55, 0.8, fbm(vec2(w.x * 1.2, below * 40.0)));
#else
    color += lit * 0.4 * smoothstep(0.1, 0.3, ripple);
#endif
  }

  // The crowd, in front of you: heads and shoulders against the light,
  // jumping on the kick, hands up through a drop. Rim-lit by the room.
  if (p.y < CROWD_Y + 0.16) {
    highp float cx = p.x * 11.0 + uSeed * 17.0;
    float headCell = floor(cx);
    // Across the cell, in the picture's units (a cell is 1/11 across).
    float dx = (fract(cx) - 0.5 - 0.3 * (hash12(vec2(headCell, 5.0)) - 0.5)) / 11.0;
    float jump = 0.012 * uHit * step(0.4, hash12(vec2(headCell, floor(uBeats))));
    float headH = 0.05 + 0.04 * hash12(vec2(headCell, 3.0));
    float r = 0.022;
    float head = headH + jump - r + sqrt(max(r * r - dx * dx, 0.0)) - step(r, abs(dx));
    float shoulders = headH + jump - 0.045 - 0.25 * max(abs(dx) - 0.03, 0.0);
    highp float hx = dx * 11.0;
    float up = 0.05 + 0.5 * land + 0.25 * rigE * clamp(uDrums * 2.0, 0.0, 1.0) * (1.0 - slowSong());
    float hand = step(hash12(vec2(headCell, 7.0)), up);
    float armX = hx - (hash12(vec2(headCell, 9.0)) - 0.5) * 0.5;
    float arm = hand * smoothstep(0.1, 0.06, abs(armX)) * (0.13 + 0.03 * uHit);
    float top = CROWD_Y + max(max(head, shoulders), arm) + 0.004 * sin(p.x * 190.0);
    float crowd = smoothstep(top + 0.002, top - 0.002, p.y);
    vec3 rim = (lit + spread * 0.5) * 1.3 * exp(-max(top - p.y, 0.0) * 70.0);
    color = mix(color, tint * 0.008 + rim, crowd);
  }

  // A little noise, so the haze's slow gradients don't band.
  color += (hash12(gl_FragCoord.xy + fract(uTime) * 91.0) - 0.5) / 128.0;
  fragColor = vec4(max(color, 0.0), 1.0);
}
#endif
