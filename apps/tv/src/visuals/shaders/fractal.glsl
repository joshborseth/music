// FRACTAL: a flight down the nave of an endless fractal cathedral. Arches,
// lattices and filigree columns repeat at every scale and fill the frame;
// colour comes from the fold itself (orbit traps), so structure and colour
// are one thing, with white-hot seams in the creases and fog in an accent
// colour. Two worlds, picked by the music: Menger corridors for a driving
// song, a pseudo-Kleinian hall of bubbles for a slow one, either between;
// each landing moves to the other. At the end of the nave the cover
// itself hangs as a round pane, folded outward into a rose window that is
// the far light, so two covers light two different halls.
//
// The folds are the music. The kick jumps the fold's scale and it springs
// back, and punches the view wider; each snare turns the fold a fixed step
// and snaps the whole view a fifth of a turn over, a hard cut, and back on
// the next; the kicks still to come, read from
// the score, are gates of light laid along the seams where the flight will
// be when each one sounds; the hats run glints along
// the seams; the bass breathes the structure and thickens the fog; the
// melody rolls the camera and turns the colours; a chord change sweeps new
// colour through it from far to near. The flight lunges forward on every
// beat and goes faster as the music does; quiet music drifts through a
// calm hall with long shafts of light. A build narrows the nave
// toward a point of light ahead, tightest and brightest on its last beat
// (the engine's iris closes over it); the landing changes world, opens the nave wide around a
// hot centre and holds it for a bar before settling. A stop freezes it.
//
// A film raymarches it in 3D. The TV draws the same flight flat: the
// screen wrapped into a nave whose walls are a 2D Kleinian fold streaming
// past, with the same colours and the same answers to the music.
//
// The alpha channel is the scene's memory: in the bottom-left pixels, the
// snare and chord counts and their last levels, the world flying now, and
// the landing's level last frame.

// Where the flight heads: a little right of the middle, clear of the cover.
const highp vec2 FRACTAL_FOCUS = vec2(0.1, 0.02);

// The counts kept in the corner, 0 to 1 in eighths (see `main`).
struct FractalMemory {
  float snares;
  float chords;
  float snareStep;
  float chordStep;
  float world;     // which world flies now, 0 to 2
  float lastLand;  // the landing's level last frame
  float kick;      // the kick's shape: snaps to the hit, eases out over half a beat
};

FractalMemory fractalMemory() {
  FractalMemory m;
  float fresh = step(uSceneTime, 0.05);
  float snares = texelFetch(uPrev, ivec2(0, 0), 0).a * (1.0 - fresh);
  float lastSnare = texelFetch(uPrev, ivec2(1, 0), 0).a * (1.0 - fresh);
  float chords = texelFetch(uPrev, ivec2(2, 0), 0).a * (1.0 - fresh);
  float lastChord = texelFetch(uPrev, ivec2(3, 0), 0).a * (1.0 - fresh);
  // A snare counts on the frame it rises past the line, however slowly
  // it rises; a chord change the same.
  float snareOn = step(0.55, uSnare) * step(lastSnare, 0.55);
  float chordOn = step(0.6, uChordChange) * step(lastChord, 0.6);
  m.snares = fract(floor(snares * 8.0 + 0.5) / 8.0 + snareOn / 8.0);
  m.chords = fract(floor(chords * 8.0 + 0.5) / 8.0 + chordOn / 8.0);
  // A hard cut: the new step lands with the snare.
  m.snareStep = floor(m.snares * 8.0 + 0.5);
  m.chordStep = m.chords * 8.0;
  // The world: picked by the music when the scene comes on (the bubble
  // hall for a slow song, the Menger corridors for a fast one, either
  // between), and the other one on every landing.
  float stored = texelFetch(uPrev, ivec2(4, 0), 0).a;
  m.lastLand = texelFetch(uPrev, ivec2(5, 0), 0).a * (1.0 - fresh);
  float first = uBeatSeconds > 0.68 ? 2.0 : (uBeatSeconds < 0.465 || fract(uSeed * 3.7) > 0.5 ? 1.0 : 2.0);
  m.world = fresh > 0.5 || stored < 0.05 ? first : floor(stored * 4.0 + 0.01) - 1.0;
  // The kick's shape: it jumps to the hit and runs down over six tenths of
  // a beat, so the geometry it moves still shows a third of a beat later.
  float lastKick = texelFetch(uPrev, ivec2(6, 0), 0).a * (1.0 - fresh);
  m.kick = max(uHit * uHit, lastKick - uDt / (0.6 * uBeatSeconds));
  return m;
}

// The landing: the drop, or any landing the song makes (a quieter one has
// no drop), fading over two bars.
float fractalLanding() {
  float landed = uCueLanded * (1.0 - smoothstep(0.0, 8.0 * uBeatSeconds, uCueSince)) * step(uCueSince, 98.0);
  return max(uDrop, landed);
}

// A build under way: 0 until eight seconds out, 1 at the landing.
float fractalBuild() {
  return smoothstep(8.0, 0.4, uCueIn) * step(uCueIn, 98.0);
}

// The build's last beat: the shapes stop flexing, wound tight.
float fractalHold() {
  return smoothstep(uBeatSeconds * 1.05, uBeatSeconds * 0.6, uCueIn) * step(uCueIn, 98.0);
}

// How far the flight has come, in cells: a lunge each beat, and a cruise
// that runs faster in busy music and through a build (`uDrive`).
highp float fractalTravel() {
  highp float f = fract(uBeats);
  float lunge = 1.0 - (1.0 - f) * (1.0 - f) * (1.0 - f);
  return 0.32 * (floor(uBeats) + mix(f, lunge, 0.55 + 0.4 * uIntensity)) + 0.42 * uDrive;
}

// The camera's roll: a slow sway, and the melody's height.
float fractalRoll(FractalMemory m) {
  // Each snare snaps the whole view a fifth of a turn over, and back.
  return 0.22 * sin(uDrive * 0.11 + uSeed * 20.0) + (uMelody - 0.5) * 0.9 * uLead + mod(m.snareStep, 2.0) * 0.4;
}

// Where the colours sit on the traps: the seed, the melody, the chords,
// the snares.
float fractalHue(FractalMemory m) {
  // Each snare also cuts the colours a third of the palette over, and back.
  // Each part of the song (`uSection`) pairs its own hues, and a chorus
  // comes back in its own.
  return uSeed * 3.7 + 0.18 * uMelody * uLead + 0.25 * m.chordStep + 0.33 * mod(m.snareStep, 2.0) + 0.6 * hash12(vec2(uSection, 3.7));
}

// The chamber: a new one every eight bars and every part of the song, so
// a long steady groove keeps travelling somewhere. 0 to 1.
float fractalChamber() {
  return hash12(vec2(floor(uBeats / 32.0) + 5.0 * uSection, uSeed * 13.0));
}

// OKLab, so colour is shaded by lightness and hue and never mixed through
// grey: olive and khaki cannot come out of it.
vec3 fractalLab(vec3 c) {
  vec3 lms = mat3(0.4122214708, 0.2119034982, 0.0883024619,
                  0.5363325363, 0.6806995451, 0.2817188376,
                  0.0514459929, 0.1073969566, 0.6299787005) * max(c, 0.0);
  lms = pow(lms, vec3(1.0 / 3.0));
  return mat3(0.2104542553, 1.9779984951, 0.0259040371,
              0.7936177850, -2.4285922050, 0.7827717662,
              -0.0040720468, 0.4505937099, -0.8086757660) * lms;
}

vec3 fractalRgb(vec3 lab) {
  vec3 lms = mat3(1.0, 1.0, 1.0,
                  0.3963377774, -0.1055613458, -0.0894841775,
                  0.2158037573, -0.0638541728, -1.2914855480) * lab;
  lms = lms * lms * lms;
  return max(mat3(4.0767416621, -1.2684380046, -0.0041960863,
                  -3.3077115913, 2.6097574011, -0.7034186147,
                  0.2309699292, -0.3413193965, 1.7076147010) * lms, 0.0);
}

// A palette colour's hue (OKLab angle) at full strength; a grey cover's
// colour takes a hue from the seed.
float fractalHueOf(vec3 c) {
  vec3 lab = fractalLab(c);
  return length(lab.yz) < 0.02 ? uSeed * TAU : atan(lab.z, lab.y);
}

// Light and shade on a surface of hue `h`: lit faces at full chroma in
// that hue, shade turning toward indigo (never grey, never the hue
// darkened to brown), the key light's highlight in the palette's hot.
const float FRACTAL_INDIGO = -1.72;
vec3 fractalShade(float h, float light) {
  // The hue arrives only on the lit faces; half-lit ones sit between it
  // and indigo (through crimson for warm hues), never at a dark orange.
  float toward = smoothstep(0.08, 0.7, light);
  // Yellow-greens go to gold and greens to emerald-teal first, the two
  // places olive and khaki live.
  h = mod(h + PI, TAU) - PI;
  h += (1.05 - h) * exp(-pow((h - 1.75) / 0.42, 2.0));
  h += (3.0 - h) * exp(-pow((h - 2.45) / 0.35, 2.0));
  float dh = mod(h - FRACTAL_INDIGO + PI, TAU) - PI;
  float hh = FRACTAL_INDIGO + dh * toward;
  float L = mix(0.18, 0.84, light);
  float C = mix(0.12, 0.21, toward);
  return fractalRgb(vec3(L, C * cos(hh), C * sin(hh)));
}

#ifdef FILM

// The worlds: 1 a Menger lattice, 2 a pseudo-Kleinian hall (0 is unused,
// so a world reads back from memory unchanged).

// The fold's live parameters, set once a pixel in `main`.
float fScale;   // the fold's scale (Kleinian) or opening (Menger)
mat2 fTurn;     // the turn between folds (the snare's step)
float fNave;    // the nave's radius: the clear path the camera flies
int fFamily;
int fSteps;     // the march's most steps: the hall's big bubbles cost most
float fSeam;    // how tight the seams' light is
float fCut;     // 1 where the last distance was the nave's cut wall
float fSquare;  // the nave's cross-section, 0 round to 1 square

// The camera's path through the cells, sideways sway as it goes.
highp vec2 fractalPath(highp float z) {
  return vec2(0.16 * sin(z * 0.23 + uSeed * 9.0), 0.12 * sin(z * 0.17 + uSeed * 4.0));
}

// The distance to the fractal alone from `p` (cell units). With `TRAP`,
// also its orbit trap: x, y, z how near the fold came to each plane, w to
// the fold's centre. The march uses the lean one; shading the full one.
// The snare's turn is taken once, after the first fold, so the whole
// lattice re-tiles inside every cell.
#define FRACTAL_DE(NAME, TRAP_ARG, TRAP)                                     \
float NAME(highp vec3 p TRAP_ARG) {                                          \
  TRAP(trap = vec4(1e3);)                                                    \
  highp vec3 q = p;                                                          \
  if (fFamily == 1) {                                                        \
    float d = -1e3;                                                          \
    float s = 1.0;                                                           \
    for (int i = 0; i < 4; i++) {                                            \
      highp vec3 a = mod(q * s, 2.0) - 1.0;                                  \
      if (i == 1) a.xy = fTurn * a.xy;                                       \
      s *= 3.0;                                                              \
      vec3 r = abs(1.0 - 3.0 * abs(a));                                      \
      float m = min(max(r.x, r.y), min(max(r.y, r.z), max(r.z, r.x)));       \
      TRAP(trap = min(trap, vec4(abs(r - 1.0), float(i) * 0.25 + 0.5 * m));) \
      d = max(d, (m - fScale) / s);                                          \
    }                                                                        \
    return d;                                                                \
  }                                                                          \
  const vec3 C = vec3(0.92, 0.92, 0.9);                                      \
  q = q.zxy * 1.7;                                                           \
  q = mod(q + 2.0 * C, 4.0 * C) - 2.0 * C;                                   \
  float scale = 1.0;                                                         \
  for (int i = 0; i < 6; i++) {                                              \
    q = 2.0 * clamp(q, -C, C) - q;                                           \
    if (i == 0) q.xy = fTurn * q.xy;                                         \
    float r2 = dot(q, q);                                                    \
    TRAP(trap = min(trap, vec4(abs(q), r2));)                                \
    float k = max(fScale / max(r2, 1e-4), 1.0);                              \
    q *= k;                                                                  \
    scale *= k;                                                              \
  }                                                                          \
  float rxy = length(q.xy);                                                  \
  return 0.5 * max(rxy - 0.92, abs(rxy * q.z) / max(length(q), 1e-4)) / (1.7 * scale); \
}
#define FRACTAL_KEEP(x) x
#define FRACTAL_DROP(x)
#define FRACTAL_TRAP_ARG , out vec4 trap
#define FRACTAL_NO_ARG
FRACTAL_DE(fractalShape, FRACTAL_NO_ARG, FRACTAL_DROP)
FRACTAL_DE(fractalShapeTrap, FRACTAL_TRAP_ARG, FRACTAL_KEEP)

// The nave: a clear path along the camera's flight, cut through it.
float fractalNave(highp vec3 p) {
  highp vec2 o = p.xy - fractalPath(p.z);
  return fNave - mix(length(o), max(abs(o.x), abs(o.y)) * 1.12, fSquare);
}

float fractalDe(highp vec3 p, out vec4 trap) {
  float d = fractalShapeTrap(p, trap);
  float nave = fractalNave(p);
  fCut = step(d, nave);
  return max(d, nave);
}

float fractalDist(highp vec3 p) {
  return max(fractalShape(p), fractalNave(p));
}

highp vec3 fractalNormal(highp vec3 p, float e) {
  const vec2 k = vec2(1.0, -1.0);
  return normalize(
    k.xyy * fractalDist(p + k.xyy * e) + k.yyx * fractalDist(p + k.yyx * e) +
    k.yxy * fractalDist(p + k.yxy * e) + k.xxx * fractalDist(p + k.xxx * e));
}

#endif

#ifndef LAYER

void main() {
  FractalMemory m = fractalMemory();
  float build = fractalBuild();
  float hold = fractalHold();
  float drop = fractalLanding();
  // A landing moves on to the next world, on its frame.
  float landOn = step(0.15, drop - m.lastLand);
  float world = m.world < 0.5 ? 2.0 : m.world;
  if (landOn > 0.5) world = world > 1.5 ? 1.0 : 2.0;
  // The kick's shape (`m.kick`), eased: the fold snaps and the walls slam
  // in on the hit and ease back over half a beat.
  float kick = m.kick * m.kick * (3.0 - 2.0 * m.kick) * (1.0 - fractalHold());
  float hue = fractalHue(m);
  vec3 prevRgb = texture(uPrev, vUv).rgb;

#ifdef FILM
  fFamily = int(world + 0.5);
  fSteps = fFamily == 2 ? 40 : 52;
  // The chamber this part of the groove flies through (a new one every
  // eight bars): its fold, its nave's cross-section and its colours.
  float chamber = fractalChamber();
  // The fold: the kick snaps it and slams the walls in, easing back over
  // half a beat; the bass breathes it; a build tightens it; a landing
  // throws it into another regime.
  float breathe = uBass * 0.5 + 0.5 * uBass * sin(uBeats * PI * 0.5);
  float open = sqrt(drop);
  if (fFamily == 1) {
    fScale = 0.96 + 0.1 * chamber - 0.3 * kick - 0.05 * breathe + 0.08 * build - 0.12 * drop;
    fNave = 0.22 - 0.09 * kick - 0.1 * build + 0.35 * open;
    fSeam = 16.0;
  } else {
    fScale = 0.94 + 0.14 * chamber + 0.06 * uIntensity + 0.06 * kick + 0.05 * breathe - 0.08 * build + 0.22 * drop;
    fNave = 0.24 - 0.1 * kick + 0.03 * (1.0 - uIntensity) - 0.1 * build + 0.3 * open;
    fSeam = 16.0;
  }
  // The nave's cross-section: round, or square in some chambers; the kick
  // squares it off for a moment.
  fSquare = clamp(step(0.5, fract(chamber * 7.3)) + kick, 0.0, 1.0);
  // The snare's step, a hard cut: every snare turns the lattices (an
  // eighth of a turn for the corridors, less for the hall, which a large
  // turn scatters) and back on the next.
  float flip = mod(m.snareStep, 2.0);
  float turnBy = fFamily == 1 ? PI * 0.25 : PI * 0.17;
  fTurn = rot(0.1 * sin(uSeed * 31.0) + chamber * 0.6 + flip * turnBy);

  // The hall's structure is finer, so its flight is slower and steadier.
  float pace = fFamily == 2 ? 0.8 : 2.0;
  highp float z = fractalTravel() * pace;
  highp vec3 ro = vec3(fractalPath(z), z);
  // Look ahead along the path.
  highp vec3 ahead = vec3(fractalPath(z + 1.5), z + 1.5);
  highp vec3 fw = normalize(ahead - ro);
  float roll = fractalRoll(m);
  highp vec3 up = vec3(sin(roll), cos(roll), 0.0);
  highp vec3 rt = normalize(cross(up, fw));
  up = cross(fw, rt);

  // How fast the flight goes, cells a second (roughly `fractalTravel`'s
  // pace), so the score's hits can be laid ahead where they will be heard.
  float speed = pace * (0.32 / uBeatSeconds + 0.42 * (0.25 + 1.1 * uIntensity + 0.4 * uEnergy + 1.4 * build * build));
  // The rose window: the cover, round, at the end of the nave, folded
  // outward eight ways into its tracery. Its colour in each direction is
  // cast onto the walls that way.
  highp vec2 rose = centered() - FRACTAL_FOCUS;
  float roseR = length(rose);
  float roseAngle = atan(rose.y, rose.x);
  float roseA = abs(mod(roseAngle + uBeats * 0.02, TAU / 8.0) - TAU / 16.0);
  vec3 castColor = cover(vec2(0.5) + vec2(cos(roseAngle), sin(roseAngle)) * 0.3);
  float castHue = fractalHueOf(castColor);

  // The colours this chamber uses: three of the palette's four, stepped
  // (never blended) by how deep the fold went; the snares and chords move
  // them along.
  int hueBase = int(floor(chamber * 4.0)) + int(m.snareStep) + int(m.chordStep);

  vec3 color = vec3(0.0);
  float px = 1.0 / uRes.y;
  {
    // Jittered a little each frame; the last frame's blend smooths it.
    highp vec2 jitter = (vec2(hash12(vec2(uTime * 60.0, 1.0)), hash12(vec2(uTime * 60.0, 7.0))) - 0.5) * px;
    highp vec2 uv = centered() + jitter - FRACTAL_FOCUS;
    // The kick punches the view wider too.
    float lens = 0.95 + 0.25 * build - 0.3 * drop - 0.35 * kick;
    highp vec3 rd = normalize(uv.x * rt + uv.y * up + lens * fw);

    highp float t = 0.002;
    float steps = 0.0;
    float d = 1.0;
    vec4 trap = vec4(1.0);
    const float FAR = 6.0;
    for (int i = 0; i < 52; i++) {
      if (i >= fSteps) break;
      d = fractalDist(ro + rd * t);
      float eps = px * t * (1.6 - 0.5 * uIntensity);
      if (d < eps || t > FAR) break;
      t += d * 0.9;
      steps += 1.0;
    }
    bool hit = t < FAR;
    fractalDe(ro + rd * t, trap);
    highp vec3 pos = ro + rd * t;

    // The surface's hue: one of the chamber's three, by the fold's depth
    // (orbit trap) and the cell along the nave, so structure is colour.
    // The three: a palette colour, the one across the palette from it,
    // and the palette's hot, so a chamber always has a contrast in it.
    float band = floor(3.0 * fract(1.3 * sqrt(trap.w) + 0.8 * trap.x + 0.21 * floor(pos.z * 1.5)));
    vec3 pick = band < 0.5 ? uPalette[hueBase & 3] : (band < 1.5 ? uPalette[(hueBase + 2) & 3] : uColorHot);
    float h = fractalHueOf(pick);
    // A chord change sweeps the next hue in from the far end.
    float sweep = smoothstep(0.0, 0.3, uChordChange) * step(abs(t - FAR * uChordChange), 0.5);
    h = mix(h, fractalHueOf(uPalette[(hueBase + 1) & 3]), sweep);
    // Where nothing stands: the window's colour, deep.
    vec3 surf = fractalShade(castHue, 0.32);
    if (hit) {
      highp vec3 n = fractalNormal(pos, max(px * t, 1e-4));
      // Occlusion from how hard the march worked.
      float ao = clamp(1.15 - steps / (1.25 * float(fSteps)), 0.1, 1.0);
      ao *= 0.55 + 0.45 * smoothstep(0.0, 0.3, trap.w);
      // The hall's march always works hard; its shade comes from the light.
      if (fFamily == 2) ao = 0.5 + 0.5 * ao;
      highp vec3 key = normalize(ahead + vec3(0.0, 0.6, 2.0) - pos);
      float diff = max(dot(n, key), 0.0);
      float head = max(dot(n, -rd), 0.0);
      // A key light from the far end and a headlamp, into deep shade; the
      // nave's cut walls are in shade; the bubbles darken to their edges.
      float light = ao * (0.06 + 0.06 * uIntensity + 0.7 * diff + 0.3 * head);
      light *= 1.0 - 0.55 * fCut;
      // The hall is lit from the camera too: bubbles bright where they
      // face you, darkening to their edges.
      if (fFamily == 2) light = min(ao * (0.12 + 0.7 * pow(head, 0.7) + 0.35 * diff), 1.0);
      // The window's light in its own colour, on the walls nearest it.
      float near = exp(-roseR * 1.8) * (0.7 + 0.3 * open);
      vec3 lit = fractalShade(mix(h, castHue, 0.0), clamp(light, 0.0, 1.0));
      // and on every kick it floods them.
      lit += fractalShade(castHue, 0.72) * (near * (0.25 + 0.55 * diff) + 0.35 * kick) * ao;
      // The highlight, in the palette's hot.
      float spec = pow(max(dot(reflect(rd, n), key), 0.0), 24.0) * ao;
      lit += uColorHot * spec * 0.7;
      // The seams: where a fold came close to its centre, white-hot.
      // Far seams fade, so fine detail never turns to confetti.
      float seam = (exp(-trap.w * fSeam * (1.0 - 0.4 * drop)) + 0.5 * exp(-min(trap.x, trap.y) * 50.0)) * exp(-t * 0.45);
      // The hits still to come, from the score: thin rings of light along
      // the seams, laid where the flight will be when each kick sounds.
      float ahead_s = (pos.z - ro.z) / speed;
      float aheadAt = max(ahead_s, 0.0);
      float gate = hasScore() * step(ahead_s, 5.8) * smoothstep(0.2, 0.55, score(SCORE_KICK, aheadAt) - score(SCORE_KICK, aheadAt - 0.07));
      // The hats' glints running along them.
      float glint = pow(0.5 + 0.5 * sin(pos.z * 24.0 - uBeats * 12.0 + trap.y * 30.0), 6.0) * uHat;
      float burn = clamp(seam * (0.35 + 0.5 * uSnare + 0.3 * open) + glint * (seam + 0.25) * 2.0, 0.0, 1.0);
      // Near the window the seams burn in its colours.
      vec3 seamColor = mix(uColorF, fractalShade(castHue, 0.85), clamp(near * 1.5, 0.0, 1.0));
      surf = lit + glowIn(burn, seamColor) * burn;
      // Each coming kick: a ring of light right round the nave.
      surf += fractalShade(fractalHueOf(uColorA), 0.9) * gate * 0.8 * (0.4 + 0.6 * ao);
    }
    // Depth: the far end sinks into the window's deep colour.
    float fog = 1.0 - exp(-t * (0.035 + 0.04 * uBass) * (fFamily == 2 ? 0.6 : 1.0));
    vec3 c = mix(surf, fractalShade(castHue, 0.28), fog);
    // The drop is brighter and denser than the verse, all through.
    c *= 0.72 + 0.12 * uIntensity + 0.15 * open + 0.08 * uEnergy;
    color = c;
  }

  highp vec2 fromFocus = rose;
  float r = roseR;
  // The rose window. At its heart the cover itself, round; around it the
  // cover folded eight ways, as stained glass between dark tracery; ringed
  // in hot light. A third of the frame high; it opens wider on a landing
  // and shrinks to a point of light through a build.
  float paneR = 0.19 + 0.02 * open - 0.12 * build;
  float inner = paneR * 0.6;
  vec3 heart = pow(cover(vec2(0.5) + rose / (2.0 * inner)), vec3(1.3)) * 0.95;
  // The petals: the cover's own pixels, folded, as stained glass, each
  // petal leaning to a palette hue.
  vec3 glass = cover(vec2(0.5) + vec2(cos(roseA), sin(roseA)) * (0.1 + 0.8 * (roseR - inner) / max(paneR * 1.3 - inner, 1e-3)));
  int petal = int(floor((roseAngle + uBeats * 0.02) * 8.0 / TAU + 8.5));
  glass = mixVivid(saturate3(glass, 1.7) * 1.15, fractalShade(fractalHueOf(uPalette[(petal + hueBase) & 3]), 0.62), 0.6);
  float spokes = abs(fract((roseAngle + uBeats * 0.02) * 8.0 / TAU) - 0.5) * (roseR * TAU / 8.0);
  float lead = smoothstep(0.003, 0.0015, spokes) + smoothstep(0.003, 0.0012, abs(roseR - inner));
  vec3 paneColor = roseR < inner ? heart * (0.85 + 0.2 * open) : glass * (1.0 - 0.85 * clamp(lead, 0.0, 1.0));
  // Eight petals reach out past the round pane, in the same glass.
  float lobe = pow(abs(cos(4.0 * (roseAngle + uBeats * 0.02))), 2.0);
  float edgeR = paneR * (1.0 + 0.3 * lobe);
  float pane = smoothstep(edgeR, edgeR - 0.004, roseR);
  color = mix(color, paneColor, pane);
  color += uColorHot * exp(-abs(roseR - edgeR) * 260.0) * 0.7;
  // The point of light at the end of the nave, growing through a build.
  color += uColorHot * exp(-r * mix(50.0, 10.0, max(build, open))) * (0.9 * build + 0.4 * open);

#else
  // THE TV: the same flight, flat. The screen is wrapped into a nave
  // around the focus (around, and depth as one over the distance), and
  // its walls are a 2D Kleinian fold: bubbles within bubbles, tiled so
  // the walls stream past without a seam.
  highp vec2 fromFocus = centered() - FRACTAL_FOCUS;
  fromFocus = rot(fractalRoll(m)) * fromFocus;
  float r = max(length(fromFocus), 1e-3);
  // The nave narrows through a build and opens wide on a landing.
  float naveR = 0.34 - 0.12 * build + 0.3 * drop;
  highp float depth = naveR / r;
  // Around: eight tiles of the fold round the nave; each snare turns it
  // over a third of a tile at once (half would mirror onto itself).
  const float C = 0.92;
  highp float angle = atan(fromFocus.y, fromFocus.x);
  highp float around = (angle / TAU + m.snareStep * 0.37 / 8.0) * 8.0 * 4.0 * C;
  // Calm music: larger, slower walls.
  float along = 2.6 + 3.0 * (1.0 - uIntensity);
  highp vec2 q = vec2(around, depth * along + fractalTravel() * 4.0 * C);
  q = mod(q + 2.0 * C, 4.0 * C) - 2.0 * C;
  // The fold's scale: the kick flexes it, the bass breathes it, a build
  // tightens it, a landing throws it wide.
  float S = 1.05 + 0.06 * uIntensity + 0.22 * kick * (1.0 - hold) + 0.05 * uBass - 0.08 * build + 0.22 * drop * drop;
  float scale = 1.0;
  float trap = 1e3;
  for (int i = 0; i < 4; i++) {
    q = 2.0 * clamp(q, -C, C) - q;
    float r2 = dot(q, q);
    trap = min(trap, r2);
    float k = max(S / max(r2, 1e-4), 1.0);
    q *= k;
    scale *= k;
  }
  // How far into the structure: its edge, the rims of the bubbles.
  float edge = 0.5 * abs(q.y) / scale * 3.0;
  // A pixel's size on the walls, so the finest lace fades, not crawls.
  float px = 1.5 * max(along * naveR / (r * r), 4.7 / r) / uRes.y;
  float solid = smoothstep(px, -px, edge - 0.004);
  float rim = exp(-edge / (px * 2.0)) * smoothstep(0.08, 0.02, px);
  float phase = hue + 2.4 * sqrt(trap) + 0.23 * depth;
  // A chord change sweeps a new colour in from the far end.
  phase += 0.35 * smoothstep(0.0, 0.3, uChordChange) * exp(-abs(depth - 6.0 * uChordChange) * 0.8);
  vec3 base = pal(phase);
  // Lit from the far end: walls brighter where they face it, near ones
  // darker; holes in the deep shade.
  float light = 0.25 + 0.75 * smoothstep(0.0, 0.6, trap);
  // The holes look through to the far side: glass in a deeper colour.
  vec3 glass = pal(hue + 0.45 + 0.23 * depth);
  vec3 hole = mix(glass * 0.55, glass * 0.16 + uColorDeep * 0.3, smoothstep(0.0, 0.3, edge));
  vec3 color = mix(hole, base * 1.1 * light, solid);
  // The seams, white-hot, and the hats' glints along them.
  float seam = exp(-trap * 16.0) * solid + rim * 0.5;
  float glint = step(0.85, fract(depth * 3.0 - uBeats * 2.0 + trap * 4.0)) * uHat * rim;
  float burn = clamp(seam * (0.4 + 0.5 * kick + 0.5 * uSnare + 0.3 * drop) + glint, 0.0, 1.0);
  color = color * (1.0 - 0.15 * hold) * (0.8 + 0.3 * uIntensity + 0.2 * drop + 0.3 * uSnare) + glowIn(burn, uColorF) * burn;
  // Fog toward the far end, thicker with the bass.
  float fog = 1.0 - exp(-depth * (0.1 + 0.12 * uBass + 0.08 * (1.0 - uIntensity)));
  // The far light: the cover, folded into a rose window at the focus.
  float roseA = abs(mod(angle, TAU / 8.0) - TAU / 16.0);
  vec3 window = cover(vec2(0.5) + vec2(cos(roseA), sin(roseA)) * min(r * 1.6, 0.48));
  window = mixVivid(saturate3(window, 1.6), pal(hue + r), 0.35);
  vec3 fogColor = mix(mixVivid(uColorD, uColorE, 0.5) * 0.35, window * 0.9, exp(-r * 3.0)) * (0.7 + 0.5 * uEnergy);
  color = mix(color, fogColor, fog);
  color += uColorHot * exp(-r * mix(50.0, 10.0, build)) * (0.1 + 0.9 * build + 0.4 * drop);
  // A touch of the last frame drawn larger: the walls stream past.
  vec3 trail = texture(uPrev, (vUv - 0.5) * 0.985 + 0.5).rgb;
  color = mix(color, max(color, trail * 0.9), 0.35 * min(uDt * 60.0, 1.0) * (1.0 - drop));
#endif

  // A stop freezes the flight.
  color = mix(color, prevRgb, uStop * 0.95);

  // The memory, in the bottom-left pixels' alpha.
  float a = 1.0;
  ivec2 here = ivec2(gl_FragCoord.xy);
  if (here.y == 0 && here.x == 0) a = m.snares;
  if (here.y == 0 && here.x == 1) a = uSnare;
  if (here.y == 0 && here.x == 2) a = m.chords;
  if (here.y == 0 && here.x == 3) a = uChordChange;
  if (here.y == 0 && here.x == 4) a = (world + 1.0) / 4.0;
  if (here.y == 0 && here.x == 5) a = drop;
  if (here.y == 0 && here.x == 6) a = m.kick;
  // A whisper of noise, so smooth light does not band in eight bits.
  color += (hash12(gl_FragCoord.xy + fract(uTime) * 91.0) - 0.5) / 255.0;
  fragColor = vec4(color, a);
}

#endif
