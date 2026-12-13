// MONTAGE: the song's own pictures (key frames of its music video, or the
// artist's photos and covers) hung in a dark room as a wall of screens the
// camera moves around, cut on the beat like a VJ cutting the official video
// live. Which picture shows, when it cuts, the camera's pose for each cut,
// the look, and how finely the wall is tiled are worked out once a frame
// (montage.rs, `Cutter`); here, raytraced:
//
// - The wall: one big screen in calm music, a wall of screens (3 or 4 rows)
//   when busier, each a lit slab with an edge of dark metal. A cut flips
//   the screens over to the new picture in a wave (across, down, out from
//   the middle, or scattered) while the camera whips to its new pose.
// - The music is built into the wall: each column is a band of the
//   spectrum and each row a moment of the score ahead (the bottom row is
//   now), so the loud parts to come push screens out at the top and step
//   down as they play. The kick sends a ring of screens out from the
//   middle; the snare flaps a checker of them; the bass swells the bottom
//   rows; the melody pushes out the row at its height; the hats glint on
//   the edges. In the RELIEF look the picture's own light pushes them out.
// - A build turns the screens edge-on like blinds closing, the wall's light
//   leaking through, and draws the camera in; a landing blows them at the
//   camera, spinning, flips them to the new picture, and punches the view
//   wide.
// - Two wings at the sides show other pictures; the floor is wet glass
//   reflecting it all, with the kicks and snares to come as bands of light
//   running to the wall's foot.
// - Each picture keeps its own light, with its hues pulled to the nearest
//   of the cover's: a hue the cover lacks goes grey.

uniform sampler2D uMontage;
// Columns, rows, pictures, a cell's width over its height.
uniform vec4 uMontageGrid;
// The picture showing and the one before it: index, camera x and y, zoom
// (montage.rs keeps x and y small, within what the zoom would hide).
uniform vec4 uMontageA;
uniform vec4 uMontageB;
// Seconds since the cut, how hard it landed (0 to 1), the look (0 square
// on, 1 at an angle, 2 relief, 3 mosaic), the grid (1 to 3).
uniform vec4 uMontageCut;
// The wing screens' pictures, left and right, of the cut showing and then
// of the one before: montage.rs picks the next best after the wall's.
uniform vec4 uMontageMix;
// How much the light of the picture showing and of the one before is
// raised or lowered, so dark and bright pictures grade alike; then half a
// texel of the atlas, in a cell's units, across and down.
uniform vec4 uMontageTone;

#ifdef FILM
const int WALL_STEPS = 22;
const int MIRROR_STEPS = 9;
#else
// Live traces only the wall, through fewer cells; the floor reflects the
// picture flat, the screens' edges the room's average light.
const int WALL_STEPS = 7;
#endif

// Where `uv` (0 to 1 across the picture, y up, mirrored past its edges)
// of picture `picture` is in the atlas, kept half a texel inside its cell.
// Its column and row are counted in whole numbers: in mediump a `mod` of
// floats can land on the count itself, a cell past the atlas.
highp vec2 atlasUv(float picture, highp vec2 uv) {
  int index = int(picture + 0.5);
  int columns = max(int(uMontageGrid.x + 0.5), 1);
  float column = float(index % columns);
  float row = float(index / columns);
  highp vec2 inset = uMontageTone.zw;
  highp vec2 m = mirrored(uv);
  highp vec2 inCell = clamp(vec2(m.x, 1.0 - m.y), inset, 1.0 - inset);
  return (vec2(column, row) + inCell) / uMontageGrid.xy;
}

float lightOf(vec3 c) {
  return dot(c, vec3(0.299, 0.587, 0.114));
}

float sq(float x) {
  return x * x;
}

// THE GRADE. How strongly a cover swatch claims the hue `dir` (a unit
// chroma vector) of a pixel of light `l`: only a swatch with a hue of its
// own, only close to it, and a pale one (a cream) only a pale pixel, as a
// pale hue darkened turns khaki.
void claim(vec3 swatch, vec3 dir, float l, inout vec4 sum, inout float best) {
  float lightness = lightOf(swatch);
  vec3 chroma = swatch - lightness;
  float size = length(chroma);
  float near = size > 0.06 ? dot(dir, chroma) / size : -1.0;
  near *= mix(1.0, smoothstep(0.3, 0.6, l), smoothstep(0.55, 0.75, lightness));
  float n = max(near, 0.0);
  n *= n;
  n *= n;
  n *= n;
  sum += vec4(swatch, 1.0) * n;
  best = max(best, near);
}

// A picture's pixel in the cover's colors: its own light, evened out and
// lit (`gain`, the screen's light in it) under a soft shoulder, so faces
// keep their middle tones, a lit screen gets brighter in its middle, and no
// highlight clips (white sky stays a light grey with its clouds in it); its
// hue moved to the nearest cover swatch's when it has a clear one (the
// swatch at its own lightness), else grey, its highlights a breath of the
// cover's color.
// The brightest a picture gets (`main` sets it): under white by what the
// final pass will lift the frame by, on the kick and on a landing.
float gTop;
// The cover's color its highlights take: a lit white is the cover's light,
// never a clipped screen.
vec3 gWarm;

// Straight up to the knee, then rolled off toward `gTop`, never flat.
float rolled(float x, float knee, float top) {
  float room = top - knee;
  return x < knee ? x : knee + room * (1.0 - exp(-(x - knee) / room));
}
float shoulder(float x) {
  return rolled(x, 0.55 * gTop, gTop);
}

vec3 graded(vec3 raw, float gain) {
  float light = lightOf(raw);
  float l = shoulder(light * gain);
  l = mix(l, l * l * (3.0 - 2.0 * l), 0.15);
  // A lit screen is never quite black: its blacks glow a little, more
  // the louder the music, so a dark frame still reads as a screen.
  l += (0.03 + 0.05 * uIntensity) * (1.0 - l / gTop) * step(l, gTop);
  vec3 chroma = raw - light;
  float size = length(chroma);
  vec3 dir = chroma / max(size, 1e-4);
  vec4 sum = vec4(0.0);
  float best = -1.0;
  claim(uColorA, dir, l, sum, best);
  claim(uColorD, dir, l, sum, best);
  claim(uColorE, dir, l, sum, best);
  claim(uColorF, dir, l, sum, best);
  vec3 hue = sum.a > 1e-4 ? sum.rgb / sum.a : vec3(l);
  float hueLight = max(lightOf(hue), 0.05);
  // The swatch's hue at the pixel's own chroma: as colorful as the pixel
  // was (lit as its light was), never more than the swatch at its
  // lightness, so a sky's faint blue stays faint and a sweater keeps its
  // folds, rather than either snapping to a flat blob of the swatch.
  vec3 swatchChroma = (hue - hueLight) * (l / hueLight);
  float most = length(swatchChroma);
  float own = 1.3 * size * l / max(light, 0.03);
  vec3 tinted = vec3(l) + swatchChroma * (min(own, most) / max(most, 1e-4));
  float amount = smoothstep(0.55, 0.8, best);
  vec3 grey = vec3(l) * mix(vec3(1.0), gWarm, smoothstep(0.35, 0.9, l / gTop));
  vec3 color = mix(grey, tinted, amount);
  // A swatch's brightest channel runs past its lightness: rolled off under
  // the top as the light is, so a bright sweater keeps its folds rather
  // than going one flat block (only ever multiplied, never paled).
  float peak = max(peakOf3(color), 1e-3);
  return color * (rolled(peak, 0.7 * gTop, 1.15 * gTop) / peak);
}

// THE FRAME's settings, worked out once in `main`.
highp vec2 gWall;  // the wall's width and height
highp vec2 gCell;  // one screen's cell on it
vec2 gGrid;        // columns and rows
float gGap;        // the gap round a screen, a share of its cell
float gDepth;      // half a screen's thickness
float gWind;       // how wound up a build is, 0 to 1
float gBoom;       // a landing slamming the wall at the camera, 0 to 1
float gSpread;     // then blowing its screens apart, 0 to 1
float gClose;      // a build's last two beats, the blinds shutting, 0 to 1
float gSeam;       // how soft the seams between the cover's screens are
float gRelief;     // how far the score pushes screens out
float gPins;       // how far the picture's light does
float gKick;       // the kick's ring
float gKind;       // how this cut flips the screens: 0 to 3
float gFlipAge;    // seconds since the cut
float gFlipTime;   // seconds one screen takes to flip
float gStagger;    // seconds from the first screen's flip to the last
float gMosaic;     // 1 when screens show different pictures
float gExposure;   // the screens' light
float gFloor;      // the floor's height
highp vec2 gSlab;  // the wall's depth, nearest to farthest (z)
vec3 gGlow;        // the light the picture showing gives the room
vec3 gRoom;        // the cover's light, on average: the room's
vec3 gBounce;      // the dark room's own light: the cover's, and its accent the louder
const vec3 KEY = vec3(-0.42, 0.72, -0.55);

struct Screen {
  highp vec3 centre;
  vec3 size;   // half sizes
  vec2 turn;   // about x, about y
  float flip;  // 0 to PI: the old picture's side to the new one's
  float lift;  // how much the melody lifts it
};

struct Hit {
  highp float t;
  int what;       // 0 nothing, 1 a screen of the wall, 2 a wing
  vec3 normal;    // in the screen's frame
  highp vec3 at;  // in the screen's frame
  mat3 turned;    // the screen's frame to the room's
  vec2 cell;      // a wing: its side, -1 or 1
  vec3 size;
  float lift;
};

mat3 turnedBy(vec2 turn) {
  float cx = cos(turn.x), sx = sin(turn.x);
  float cy = cos(turn.y), sy = sin(turn.y);
  mat3 aboutY = mat3(cy, 0.0, -sy, 0.0, 1.0, 0.0, sy, 0.0, cy);
  mat3 aboutX = mat3(1.0, 0.0, 0.0, 0.0, cx, sx, 0.0, -sx, cx);
  return aboutY * aboutX;
}

highp vec3 safe(highp vec3 d) {
  return vec3(
    abs(d.x) < 1e-5 ? 1e-5 : d.x,
    abs(d.y) < 1e-5 ? 1e-5 : d.y,
    abs(d.z) < 1e-5 ? 1e-5 : d.z
  );
}

// Where the ray meets a box of half sizes `size` turned by `turned` about
// its centre `c`: the distance (or -1), its normal and the point, both in
// the box's own frame.
highp float hitBox(
  highp vec3 ro, highp vec3 rd, highp vec3 c, mat3 turned, vec3 size,
  out vec3 normal, out highp vec3 at
) {
  highp vec3 o = (ro - c) * turned;
  highp vec3 d = safe(rd * turned);
  highp vec3 m = 1.0 / d;
  highp vec3 n = m * o;
  highp vec3 k = abs(m) * size;
  highp vec3 t1 = -n - k;
  highp vec3 t2 = -n + k;
  highp float near = max(max(t1.x, t1.y), t1.z);
  highp float far = min(min(t2.x, t2.y), t2.z);
  normal = vec3(0.0);
  at = vec3(0.0);
  if (near > far || near < 0.0) return -1.0;
  normal = -sign(d) * step(t1.yzx, t1.xyz) * step(t1.zxy, t1.xyz);
  at = o + d * near;
  return near;
}

// How far into its flip a screen is, `delay` seconds after the first.
float flipped(float delay) {
  float f = clamp((gFlipAge - delay) / gFlipTime, 0.0, 1.0);
  f = 1.0 - (1.0 - f) * (1.0 - f) * (1.0 - f);
  return PI * f;
}

// Where on the picture (0 to 1) a point of the wall is.
highp vec2 wallUv(highp vec2 xy) {
  return xy / gWall + 0.5;
}

// The screen in `cell` this frame.
Screen screenAt(vec2 cell) {
  Screen s;
  float wall = step(1.5, gGrid.y);
  vec2 n = (cell + 0.5) / gGrid * 2.0 - 1.0;
  highp vec2 xy = (cell + 0.5) * gCell - 0.5 * gWall;
  float h1 = hash12(cell * 1.7 + 0.37);
  float h2 = hash12(cell.yx * 2.3 + 7.1);
  float h3 = hash12(cell * 0.9 + 3.3);
  float across = (cell.x + 0.5) / gGrid.x;
  float up = (cell.y + 0.5) / gGrid.y;
  float ring = length(n * vec2(gWall.x / gWall.y, 1.0)) / (gWall.x / gWall.y + 1.0);

  // The score ahead: each row a moment, the bottom one now; or, without a
  // score, the spectrum heard rising up the wall.
  float level = hasScore() > 0.5
    ? futureSpectrum(across, cell.y * 0.17)
    : history(across, up * 0.45);
  float push = level * level * gRelief * wall;
  // The kick: a ring out from the middle each beat, and the whole wall.
  float beat = fract(uBeats);
  float kicked = exp(-sq((ring - beat * 1.6) * 7.0)) * exp(-beat * 2.5);
  push += gKick * kicked * (0.4 + 0.6 * wall);
  push += 0.14 * uHit;
  push += 0.7 * uBass * sq(1.0 - up) * wall;
  float lift = uLead * exp(-sq((up - uMelody) * gGrid.y * 1.1)) * wall;
  push += 0.6 * lift;
  // The hats: the top rows chatter, a few screens at a time.
  push += 0.25 * uHat * step(0.7, up) * step(0.6, hash12(cell * 2.9 + floor(uBeats * 4.0))) * wall;
  if (gPins > 0.01) {
    float light = lightOf(texture(uMontage, atlasUv(uMontageA.x, wallUv(xy))).rgb);
    push += gPins * light * uMontageTone.x;
  }
  // A build: the middle sinks back and the edges come forward, a funnel.
  push += gWind * (0.75 * ring - 0.4) * wall;
  // A landing slams the whole wall at the camera, then blows it apart.
  push += 0.55 * gBoom + 1.4 * h1 * gSpread;

  s.centre = vec3(xy, -push);
  s.size = vec3(gCell * 0.5 * (1.0 - gGap), gDepth);
  float checker = mod(cell.x + cell.y, 2.0) * 2.0 - 1.0;
  // Blinds closing through a build, screens flapping on the snare,
  // spinning when blown out.
  s.turn = vec2(
    (0.6 * wall + 0.12) * uSnare * checker - 0.3 * lift,
    gWind * gWind * mix(0.35, 1.05, wall) + gClose * mix(0.2, 0.45, wall)
  );
  s.turn += gSpread * (vec2(h2, h3) - 0.5) * 1.4;

  // The cut's flip, in a wave.
  float delay = gKind < 0.5
    ? across
    : (gKind < 1.5 ? 1.0 - up : (gKind < 2.5 ? ring : h1));
  s.flip = flipped(delay * gStagger * wall);
  s.lift = lift + 0.8 * kicked * gKick * wall;
  return s;
}

// A screen's frame: its turn and its flip, about y, or about x in the
// tumbling kind.
mat3 frameOf(Screen s) {
  vec2 turn = s.turn;
  if (gKind > 0.5 && gKind < 1.5) turn.x += s.flip;
  else turn.y += s.flip;
  return turnedBy(turn);
}

// The wall, walked through cell by cell along the ray (the cells it
// crosses, in order, so the first screen hit is the nearest).
void traceWall(highp vec3 ro, highp vec3 rd, int steps, inout Hit hit) {
  highp vec3 inv = 1.0 / safe(rd);
  highp vec3 lo = vec3(-0.5 * gWall, gSlab.x);
  highp vec3 hi = vec3(0.5 * gWall, gSlab.y);
  highp vec3 ta = (lo - ro) * inv;
  highp vec3 tb = (hi - ro) * inv;
  highp vec3 tmin = min(ta, tb);
  highp vec3 tmax = max(ta, tb);
  highp float t0 = max(max(max(tmin.x, tmin.y), tmin.z), 0.0);
  highp float t1 = min(min(min(tmax.x, tmax.y), tmax.z), hit.t);
  if (t0 >= t1) return;
  highp vec3 p = ro + rd * t0;
  vec2 cell = clamp(floor((p.xy + 0.5 * gWall) / gCell), vec2(0.0), gGrid - 1.0);
  vec2 dir = vec2(rd.x < 0.0 ? -1.0 : 1.0, rd.y < 0.0 ? -1.0 : 1.0);
  highp vec2 delta = abs(gCell * inv.xy);
  highp vec2 next = ((cell + max(dir, 0.0)) * gCell - 0.5 * gWall - ro.xy) * inv.xy;
  for (int i = 0; i < steps; i++) {
    Screen s = screenAt(cell);
    mat3 turned = frameOf(s);
    vec3 normal;
    highp vec3 at;
    highp float t = hitBox(ro, rd, s.centre, turned, s.size, normal, at);
    if (t > 0.0 && t < hit.t) {
      hit.t = t;
      hit.what = 1;
      hit.normal = normal;
      hit.at = at;
      hit.turned = turned;
      hit.cell = cell;
      hit.size = s.size;
      hit.lift = s.lift;
      return;
    }
    if (min(next.x, next.y) > t1) return;
    if (next.x < next.y) {
      cell.x += dir.x;
      next.x += delta.x;
    } else {
      cell.y += dir.y;
      next.y += delta.y;
    }
    if (cell.x < 0.0 || cell.y < 0.0 || cell.x >= gGrid.x || cell.y >= gGrid.y) return;
  }
}

// The two wings, hinged at the wall's sides and swung toward the camera.
const float WING_SWING = 0.62;

Hit traceRoom(highp vec3 ro, highp vec3 rd, int steps) {
  Hit hit;
  hit.t = 1e4;
  hit.what = 0;
  hit.normal = vec3(0.0);
  hit.at = vec3(0.0);
  hit.turned = mat3(1.0);
  hit.cell = vec2(0.0);
  hit.size = vec3(0.0);
  hit.lift = 0.0;
  float tall = gWall.y * 0.82;
  float wide = tall * min(uMontageGrid.w, 1.6);
  vec3 size = vec3(0.5 * wide, 0.5 * tall, 0.06);
  float flip = flipped(gStagger * 0.6);
  for (int i = 0; i < 2; i++) {
    float side = i == 0 ? -1.0 : 1.0;
    float swing = WING_SWING + 0.25 * gWind - 0.2 * gSpread;
    highp vec3 hinge = vec3(side * (0.5 * gWall.x + 0.22), -0.06, 0.0);
    highp vec3 c = hinge + vec3(side * cos(swing), 0.0, -sin(swing)) * 0.5 * wide;
    mat3 turned = turnedBy(vec2(0.0, side * swing + flip));
    vec3 normal;
    highp vec3 at;
    highp float t = hitBox(ro, rd, c, turned, size, normal, at);
    if (t > 0.0 && t < hit.t) {
      hit.t = t;
      hit.what = 2;
      hit.normal = normal;
      hit.at = at;
      hit.turned = turned;
      hit.cell = vec2(side, 0.0);
      hit.size = size;
    }
  }
  traceWall(ro, rd, steps, hit);
  return hit;
}

// The camera's pose for phrase `n`: yaw, pitch, distance. Each swings to
// the other side, further the more `angled`.
vec3 poseFor(highp float n, float angled) {
  float side = mod(n, 2.0) < 1.0 ? -1.0 : 1.0;
  float yaw = side * (0.1 + 0.34 * angled + 0.08 * hash12(vec2(n, 1.3)));
  float pitch = 0.1 + 0.14 * hash12(vec2(n, 2.9));
  float dist = 0.88 + 0.3 * hash12(vec2(n, 4.1));
  return vec3(yaw, pitch, dist);
}

vec3 haze(highp vec3 ro, highp vec3 rd);

// The light of what was hit, at `from`.
vec3 shade(Hit h, highp vec3 rd, highp vec3 from) {
  vec3 normal = h.turned * h.normal;
  vec3 key = normalize(KEY);
  float shine = max(dot(reflect(rd, normal), key), 0.0);
  float facing = max(dot(-rd, normal), 0.0);
  // The new picture on the side flipped to (the back, mirrored back), the
  // old on the front.
  bool front = h.normal.z < -0.5;
  bool back = h.normal.z > 0.5;
  highp vec2 at = h.at.xy;
  bool tumbles = h.what == 1 && gKind > 0.5 && gKind < 1.5;
  if (back) {
    if (tumbles) at.y = -at.y;
    else at.x = -at.x;
  }
  float base = back ? uMontageA.x : uMontageB.x;
  float gain = back ? uMontageTone.x : uMontageTone.y;
  highp vec2 uv;
  float picture = base;
  float light = gExposure;
  if (h.what == 2) {
    vec2 wings = back ? uMontageMix.xy : uMontageMix.zw;
    picture = h.cell.x < 0.0 ? wings.x : wings.y;
    uv = at / (2.0 * h.size.xy) + 0.5;
    gain = uMontageTone.x;
    light *= 0.55 + 0.25 * uIntensity;
  } else {
    highp vec2 xy = (h.cell + 0.5) * gCell - 0.5 * gWall;
    uv = wallUv(xy + at / (1.0 - gGap));
    // A screen whose share of the picture is blank (a white sky, a bare
    // wall: its middle and two corners alike) shows a chosen picture whole.
    float blank = 0.0;
    if (gGrid.y > 1.5) {
      highp vec2 mid = wallUv(xy);
      highp vec2 reach = 0.3 * gCell / gWall;
      float c0 = lightOf(texture(uMontage, atlasUv(base, mid)).rgb);
      float c1 = lightOf(texture(uMontage, atlasUv(base, mid - reach)).rgb);
      float c2 = lightOf(texture(uMontage, atlasUv(base, mid + vec2(reach.x, -reach.y))).rgb);
      float c3 = lightOf(texture(uMontage, atlasUv(base, mid + vec2(-reach.x, reach.y))).rgb);
      float spread = max(max(c0, c1), max(c2, c3)) - min(min(c0, c1), min(c2, c3));
      blank = step(spread, 0.05);
    }
    if (blank > 0.5 || (gMosaic > 0.5 && hash12(h.cell + 0.37 * base) > 0.3)) {
      // One of the cut's three chosen pictures (the wall's and the wings'),
      // never a blank or a graphic the Cutter kept off the wall.
      vec4 chosen = back ? vec4(uMontageMix.xy, base, base) : vec4(uMontageMix.zw, base, base);
      float pick = hash12(h.cell * 3.1 + base);
      picture = blank > 0.5
        ? (pick < 0.5 ? chosen.x : chosen.y)
        : (pick < 0.33 ? chosen.x : (pick < 0.66 ? chosen.y : chosen.z));
      // The whole picture in the screen, cropped to its shape.
      highp vec2 inScreen = at / (2.0 * h.size.xy);
      float aspect = h.size.x / h.size.y;
      inScreen.x *= min(aspect / uMontageGrid.w, 1.0);
      inScreen.y *= min(uMontageGrid.w / aspect, 1.0);
      uv = inScreen + 0.5;
      gain = uMontageTone.x;
    }
    light *= 1.0 + 0.6 * h.lift;
  }

  if (front || back) {
    vec3 color = graded(texture(uMontage, atlasUv(picture, uv)).rgb, gain * light);
    // The screen's bezel, a dark line round it.
    float edge = min(h.size.x - abs(h.at.x), h.size.y - abs(h.at.y));
    float bezel = h.what == 2 || gGrid.y < 1.5 ? 0.045 : 0.014;
    float inside = smoothstep(bezel * 0.6, bezel, edge);
    vec3 metal = uColorDeep * 0.25 + uColorHot * 0.25 * pow(shine, 12.0);
    color = mix(metal, color, inside);
    // Glass: dimmer seen edge-on, the key light glancing off it.
    color *= 0.4 + 0.6 * smoothstep(0.0, 0.55, facing);
    color += uColorHot * (0.06 + 0.25 * gWind) * pow(shine, 40.0);
    return color;
  }
  // The edges: brushed dark steel, the room (the cover's wall) glancing
  // off it, the screen's light glowing round them (more as a build winds
  // up), the hats glinting on them.
  float diffuse = max(dot(normal, key), 0.0);
  highp vec2 grain = abs(h.normal.x) > 0.5 ? h.at.yz : h.at.xz;
  float brushed = 0.7 + 0.3 * noise(vec2(grain.x * 3.0, grain.y * 160.0));
  float fresnel = 0.3 + 0.7 * pow(1.0 - facing, 4.0);
#ifdef FILM
  vec3 room = haze(from, reflect(rd, normal));
#else
  vec3 room = gRoom * 0.5;
#endif
  vec3 color = (vec3(0.03 + 0.05 * diffuse) + gRoom * 0.07 + room * fresnel * 0.6) * brushed;
  color += gGlow * (0.04 + 0.3 * gWind + 0.2 * gBoom);
  float glint = uHat * step(0.72, hash12(h.cell * 5.3 + floor(uBeats * 4.0)));
  color += uColorHot * (0.25 * pow(shine, 12.0) + 1.2 * glint * pow(shine, 3.0));
  return color;
}

// Far back, the album's cover on a wall of screens as tall as the room:
// the room's light. Each column glows with a band of the spectrum, from
// the middle out, and a ring runs out across them each beat; past the
// cover it repeats, mirrored and dimmer. Near the wall, its own light.
const float BACK = 4.2;
const float COVER_SIZE = 6.4;
vec3 haze(highp vec3 ro, highp vec3 rd) {
  vec3 color = gBounce;
  if (rd.z < 0.05) return color;
  highp float t = (BACK - ro.z) / rd.z;
  highp vec3 q = ro + rd * t;
  highp vec2 c = vec2(q.x / COVER_SIZE + 0.5, (q.y - gFloor) / COVER_SIZE);
  const float TILES = 8.0;
  highp vec2 g = c * TILES;
  vec2 cell = floor(g);
  highp vec2 f = fract(g);
  vec2 edge = min(f, 1.0 - f) * (COVER_SIZE / TILES);
  float inside = smoothstep(0.025 - gSeam, 0.05 + gSeam, min(edge.x, edge.y));
  float past = step(1.0, max(abs(c.x - 0.5) * 2.0, c.y));
  float band = clamp(abs(cell.x + 0.5 - 0.5 * TILES) / (0.5 * TILES + 4.0), 0.0, 1.0);
  float level = spectrum(0.04 + 0.85 * band);
  float beat = fract(uBeats);
  float ring = exp(-sq((length(cell + 0.5 - vec2(0.5 * TILES, 2.0)) * 0.16 - beat * 1.5) * 4.0)) *
    exp(-beat * 2.0);
  float light = (0.26 + 0.5 * level * level + 0.35 * ring * gKick) * (0.75 + 0.25 * uIntensity) *
    (1.0 - 0.55 * past) * (1.0 + 0.9 * gBoom);
  vec3 frame = gRoom * 0.12;
  color = mix(color, mix(frame, cover(c) * light, inside), step(gFloor, q.y));
  float off = length(max(abs(q.xy) - 0.5 * gWall, 0.0));
  color += gGlow * (0.12 + 0.2 * uEnergy + 0.6 * gWind) * exp(-off * 0.9);
  return color;
}

// The black glass floor, flat as a mirror: any ripple bends the cover's
// seams into a wavy grid. Seen in it, those seams are soft, so they don't
// shimmer as the floor squeezes them thin.
vec3 floorAt(highp vec3 p, highp vec3 rd) {
  vec3 normal = vec3(0.0, 1.0, 0.0);
  gSeam = 0.03;
  highp vec3 r = reflect(rd, normal);
  float cosine = max(dot(-rd, normal), 0.0);
  float fresnel = 0.32 + 0.68 * pow(1.0 - cosine, 5.0);
#ifdef FILM
  Hit m = traceRoom(p + normal * 0.002, r, MIRROR_STEPS);
  vec3 seen = m.what > 0 ? shade(m, r, p + r * m.t) : haze(p, r);
#else
  // Live: no second trace. The wall seen in it is the picture where the
  // reflected ray crosses the wall's plane, dimmed at its edges, over the
  // cover's wall behind.
  vec3 seen = haze(p, r);
  if (r.z > 0.05) {
    highp vec2 q = p.xy + r.xy * (-p.z / r.z);
    highp vec2 uv = wallUv(q);
    if (min(uv.x, uv.y) > 0.0 && max(uv.x, uv.y) < 1.0) {
      float edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
      vec3 picture = graded(texture(uMontage, atlasUv(uMontageA.x, uv)).rgb, uMontageTone.x * gExposure);
      seen = mix(seen, picture, smoothstep(0.0, 0.03, edge));
    }
  }
#endif
  gSeam = 0.0;
  vec3 color = gBounce * 1.2 + seen * fresnel * 0.9;
  // The wall's light spilled on it.
  float ahead = max(-p.z, 0.0);
  float aside = max(abs(p.x) - 0.5 * gWall.x, 0.0);
  color += gGlow * 0.35 / (1.0 + 2.5 * (ahead * ahead + aside * aside));
  // The kicks and snares to come, running to the wall's foot as they play.
  if (hasScore() > 0.5 && p.z < 0.0) {
    float when = ahead / 2.2;
    float lane = 1.0 - smoothstep(0.46, 0.5, abs(p.x) / gWall.x);
    float kick = score(SCORE_KICK, when);
    float snare = score(SCORE_SNARE, when);
    float fade = exp(-when * 0.6);
    color += uColorA * (1.3 * kick * kick * lane) * fade;
    color += uColorD * (0.9 * snare * snare * (1.0 - lane) * step(abs(p.x), gWall.x)) * fade;
  }
  return color;
}

void main() {
  highp vec2 p = centered();
  float age = uMontageCut.x;
  float strength = uMontageCut.y;
  float look = uMontageCut.z;
  float grid = clamp(uMontageCut.w, 1.0, 3.0);
  float aspect = max(uMontageGrid.w, 0.5);

  // The wall: as wide as the pictures, one screen to 6 rows of them.
  gWall = vec2(2.0 * aspect, 2.0);
  float rows = grid < 1.5 ? 1.0 : (grid < 2.5 ? 3.0 : 4.0);
  gGrid = vec2(rows < 1.5 ? 1.0 : max(1.0, floor(rows * aspect + 0.5)), rows);
  gCell = gWall / gGrid;

  // A build winds up to its landing; a landing blows out.
  float since = uCueSince;
  float landed = since < 50.0
    ? (0.8 + 0.2 * uCueLanded) * min(1.0, 0.6 + since * 30.0) * exp(-since * 1.6)
    : 0.0;
  gBoom = clamp(max(landed, 0.8 * smoothstep(0.55, 1.0, uDrop)), 0.0, 1.0);
  // Whole on the landing's frame, apart a quarter second on.
  gSpread = gBoom * (since < 50.0 ? smoothstep(0.03, 0.3, since) : 1.0);
  float building = uCueIn < 30.0 ? uCueBuild : 0.0;
  gWind = clamp(max(uTension, building), 0.0, 1.0) * (1.0 - gBoom);
  gClose = uCueIn < 30.0
    ? max(building, 0.5) * smoothstep(2.0 * uBeatSeconds, 0.1 * uBeatSeconds, uCueIn) * (1.0 - gBoom)
    : 0.0;
  gGap = mix(0.04, 0.02, gWind) + 0.28 * gSpread;
  if (rows < 1.5) gGap = 0.0;
  gDepth = rows < 1.5 ? 0.07 : min(0.05, 0.12 * gCell.y);
  gRelief = 0.2 + 0.6 * uIntensity;
#ifdef FILM
  gPins = rows > 1.5 ? (look > 1.5 && look < 2.5 ? 0.9 : 0.0) : 0.0;
#else
  // A texture read in every cell the trace visits: film only.
  gPins = 0.0;
#endif
  gKick = (0.5 + 0.4 * uEnergy) * (hasScore() > 0.5 ? max(uDrums, 0.4) : 1.0);
  gMosaic = look > 2.5 && rows > 1.5 ? 1.0 : 0.0;
  // Every cut in a bar flips the same way, so the bar has one rhythm.
  gKind = floor(hash12(vec2(floor(uBeats / 4.0), 0.31)) * 3.999);
  float flipAll = clamp(0.34 * uBeatSeconds, 0.1, 0.3);
  gFlipAge = age;
  gStagger = rows < 1.5 ? 0.0 : flipAll * 0.45;
  gFlipTime = rows < 1.5 ? flipAll : flipAll * 0.55;
  gExposure = (0.86 + 0.14 * uIntensity) * (1.0 + 0.35 * strength * exp(-age * 7.0)) *
    (1.0 + 0.5 * gBoom);
  gFloor = -0.5 * gWall.y - 0.32;
  float reach = max(gCell.x, gCell.y) * 0.5 + gDepth;
  float pushes = gRelief + gKick + 0.14 + 0.7 * uBass + 0.6 + 0.25 * uHat + gPins * 1.6 + 0.35 * gWind +
    2.3 * gBoom;
  gSlab = vec2(-pushes - reach, 0.4 * gWind + reach + 0.05);

#ifdef FILM
  gRoom = 0.5 * (cover(vec2(0.3, 0.35)) + cover(vec2(0.7, 0.68)));
#else
  gRoom = cover(vec2(0.5, 0.5));
#endif
  gSeam = 0.0;
  gBounce = uColorDeep * 0.04 + gRoom * 0.1 + uColorA * (0.01 + 0.03 * uIntensity);
  gTop = 0.68 / (1.0 + 0.12 * uHit + 0.9 * gBoom + 0.3 * gWind);
  // The cover's average hue, or its accent when it is mostly grey, a breath
  // of the way from grey, at grey's light.
  vec3 tint = gRoom;
  float tintSat = length(tint - lightOf(tint)) / max(lightOf(tint), 0.05);
  float accentSat = length(uColorA - lightOf(uColorA)) / max(lightOf(uColorA), 0.05);
  if (tintSat < 0.15) {
    tint = uColorA;
    tintSat = accentSat;
  }
  gWarm = 1.0 + (tint - lightOf(tint)) / max(lightOf(tint), 0.05) * (0.04 / max(tintSat, 0.04));
  // The light the picture showing gives the room: two of its points (live, its middle).
#ifdef FILM
  gGlow = 0.5 * (
    graded(texture(uMontage, atlasUv(uMontageA.x, vec2(0.35, 0.55))).rgb, uMontageTone.x * gExposure) +
    graded(texture(uMontage, atlasUv(uMontageA.x, vec2(0.65, 0.45))).rgb, uMontageTone.x * gExposure)
  );
#else
  gGlow = graded(texture(uMontage, atlasUv(uMontageA.x, vec2(0.5, 0.5))).rgb, uMontageTone.x * gExposure);
#endif

  // THE CAMERA: each cut's pose (montage.rs moves it across the cut, Ken
  // Burns), whipped to from the last one's; square on or at an angle by
  // the look; in on the kick, drawn in through a build, the view punched
  // wide on a landing.
  float angled = look > 0.5 && look < 1.5 ? 1.0 : (look > 1.5 && look < 2.5 ? 0.8 : 0.45);
  float barBeats = uIntensity > 0.55 ? 4.0 : 8.0;
  highp float bars = uBeats / barBeats;
  highp float phrase = floor(bars);
  float whip = clamp(fract(bars) * barBeats / 0.5, 0.0, 1.0);
  whip = 1.0 - (1.0 - whip) * (1.0 - whip) * (1.0 - whip);
  vec3 pose = mix(poseFor(phrase - 1.0, angled), poseFor(phrase, angled), whip);
  pose.z *= (1.0 - 0.06 * fract(bars)) * (1.0 - 0.04 * exp(-age * 9.0));
  float yaw = pose.x + 0.04 * sin(uTime * 0.23) + 0.1 * gWind * sin(uBeats * PI * 0.5);
  float pitch = pose.y + 0.02 * uHit - 0.05 * gWind;
  float dist = 3.05 * max(pose.z, 0.8) * (1.0 - 0.12 * uIntensity) * (1.0 - 0.06 * uHit) * (1.0 - 0.14 * gWind) *
    (1.0 - 0.08 * (gBoom - gSpread) + 0.1 * gSpread);
  highp vec3 target = vec3(0.0, -0.22, 0.0);
  highp vec3 ro = target + dist * vec3(sin(yaw) * cos(pitch), sin(pitch), -cos(yaw) * cos(pitch));
  highp vec3 forward = normalize(target - ro);
  highp vec3 right = normalize(cross(vec3(0.0, 1.0, 0.0), forward));
  highp vec3 up = cross(forward, right);
  float punch = since < 50.0 ? (0.5 + 0.5 * uCueLanded) * exp(-since * 5.0) : 0.0;
  float fov = 0.87 * (1.0 + 0.2 * punch + 0.12 * gSpread - 0.08 * gWind);
  float roll = 0.06 * gWind * sin(uBeats * PI) + 0.03 * uSnare * (mod(floor(uBeats), 2.0) * 2.0 - 1.0);
  p = rot(roll) * p;
  highp vec3 rd = normalize(forward * (0.5 / tan(0.5 * fov)) + right * p.x + up * p.y);

  Hit h = traceRoom(ro, rd, WALL_STEPS);
  highp float toFloor = rd.y < 0.0 ? (gFloor - ro.y) / rd.y : 1e4;
  vec3 color;
  highp float t = h.t;
  // The floor ends at the cover's wall.
  if (ro.z + rd.z * toFloor > BACK) toFloor = 1e4;
  if (toFloor < h.t) {
    color = floorAt(ro + rd * toFloor, rd);
    t = toFloor;
  } else if (h.what > 0) {
    color = shade(h, rd, ro + rd * h.t);
  } else {
    color = haze(ro, rd);
    t = 12.0;
  }
  // Far things fade into the dark.
  color = mix(color, uColorDeep * 0.05, 1.0 - exp(-max(t - 5.0, 0.0) * 0.08));
  // A build's last two beats: the dark closes in on the wall's middle as
  // the blinds shut, so the landing bursts open from there.
  if (gClose > 0.0) {
    float open = mix(1.25, 0.22, gClose);
    color *= (1.0 - smoothstep(open - 0.18, open, length(centered()))) * (1.0 + 0.35 * gClose);
  }
  fragColor = vec4(color, 1.0);
}
