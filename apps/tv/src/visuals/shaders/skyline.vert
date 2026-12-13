// SKYLINE (towers): the city's towers as solid boxes, depth-tested, drawn
// after skyline.glsl (`with_scene`: the camera and the city's plan come
// from there). `ROWS` rows of `2 * SIDE` lots, the nearest row first,
// `BOXES` boxes a lot, all in one draw. Each box is only the three faces that can face the
// camera (the end toward it, the side toward it, the roof if it is above),
// six vertices a face. On the TV a lot is one box; a film draws two towers
// a lot, each with a setback and a spire (`uVertices` / 18 boxes).

flat out vec4 vBox;   // the face's width, its top (a roof: its depth), kind (0 end, 1 side, 2 roof), hash
flat out vec3 vRim;
flat out vec4 vLight; // windows lit, hot, 1 for a billboard of the cover, its full height
flat out vec3 vRim2;  // the second hue, which the snare flips windows to
flat out vec3 vFogColor;
flat out float vLand; // how hard a landing is hitting
flat out float vDz;   // how far ahead of the camera the tower stands
out vec2 vFace;       // across the face and up it (a roof: across and along), world units
out float vFog;

void hide() {
  gl_Position = NOWHERE;
  vBox = vec4(0.0);
  vRim = vec3(0.0);
  vRim2 = vec3(0.0);
  vLight = vec4(0.0);
  vFogColor = vec3(0.0);
  vLand = 0.0;
  vDz = 0.0;
  vFace = vec2(0.0);
  vFog = 0.0;
}

void main() {
  int perLot = 18 * BOXES;
  int lotId = gl_VertexID / perLot;
  int perRow = 2 * SIDE;
  int r = lotId / perRow;
  int col = lotId - r * perRow;
  float side = (col & 1) == 0 ? -1.0 : 1.0;
  float k = float(col >> 1);
  Cam c = camera();
  highp float row = floor(c.pos.z / LOT) - 2.0 + float(r);

  int boxes = BOXES;
  int box = (gl_VertexID - lotId * perLot) / 18;
  int v = gl_VertexID - lotId * perLot - box * 18;
  int face = v / 6;
  int corner = v - face * 6;
  int subs = boxes >= 6 ? 2 : 1;
  int sub = box / 3;
  int tier = box - sub * 3;

  Tower t = lotAt(row, k, side, sub, subs);
  // An empty lot, or an end or side facing away: nothing to read.
  bool away = face == 0 ? (c.pos.z >= t.lo.z && c.pos.z <= t.hi.z)
    : (face == 1 && c.pos.x >= t.lo.x && c.pos.x <= t.hi.x);
  if (t.built < 0.5 || away) {
    hide();
    return;
  }
  raise(t, row, k, side, sub);
  highp vec3 lo = t.lo;
  highp vec3 hi = t.hi;
  float full = float(hi.y);
  // A film's setbacks: a narrower tier on a tall tower, a spire on some.
  if (tier >= 1) {
    float tall = float(hi.y);
    // Only the tall bars, so the setbacks don't scramble the chart.
    if (tall < 0.7 || k < 0.5) {
      hide();
      return;
    }
    // Insets by share of the box, so a film's half-depth towers keep theirs.
    highp vec2 inset = (hi.xz - lo.xz) * 0.2;
    lo.xz += inset;
    hi.xz -= inset;
    lo.y = hi.y;
    hi.y = hi.y + tall * 0.15;
    full = float(hi.y);
    if (tier == 2) {
      if (t.hash < 0.96) {
        hide();
        return;
      }
      highp vec2 spire = (hi.xz - lo.xz) * 0.36;
      lo.xz += spire;
      hi.xz -= spire;
      lo.y = hi.y;
      hi.y = hi.y + tall * 0.35;
      full = float(hi.y);
    }
  }

  vec2 q = quadCorner(corner);
  float a = q.x;
  float b = q.y * 0.5 + 0.5;
  highp vec3 w;
  float kind = float(face);
  float width;
  float top;
  if (face == 0) {
    // The end toward the camera.
    highp float z;
    if (c.pos.z < lo.z) z = lo.z;
    else if (c.pos.z > hi.z) z = hi.z;
    else {
      hide();
      return;
    }
    w = vec3(mix(lo.x, hi.x, a), mix(lo.y, hi.y, b), z);
    vFace = vec2(w.x - lo.x, w.y);
    width = float(hi.x - lo.x);
    top = float(hi.y);
  } else if (face == 1) {
    // The side toward the camera.
    highp float x;
    if (c.pos.x < lo.x) x = lo.x;
    else if (c.pos.x > hi.x) x = hi.x;
    else {
      hide();
      return;
    }
    w = vec3(x, mix(lo.y, hi.y, b), mix(lo.z, hi.z, a));
    vFace = vec2(w.z - lo.z, w.y);
    width = float(hi.z - lo.z);
    top = float(hi.y);
  } else {
    // The roof, seen from above.
    if (c.pos.y < hi.y) {
      hide();
      return;
    }
    w = vec3(mix(lo.x, hi.x, a), hi.y, mix(lo.z, hi.z, b));
    vFace = vec2(w.x - lo.x, w.z - lo.z);
    width = float(hi.x - lo.x);
    top = float(hi.z - lo.z);
  }

  gl_Position = project(c, w);
  vBox = vec4(width, top, kind, t.hash);
  vRim = districtHue(row, k, side);
  // The row the music is reaching now: its roofs and corners flare, a
  // crest rolling toward the camera.
  float beatS = clamp(uBeatSeconds, 0.25, 1.2);
  float crest = t.music.ahead / (0.5 * beatS);
  vRim *= 1.0 + 3.0 * exp(-crest * crest);
  // Windows lit with the spectrum heard now, all of them on a landing;
  // the lights go out when the music stops.
  float now = spectrum(t.music.band);
  float lit = (0.18 + 0.35 * now + 0.12 * uEnergy + 0.15 * t.music.level) * (1.0 - 0.85 * uStop);
  // A verse's slow programme: each four-bar phrase one district in four
  // lights up and its edges burn, in turn, so bar 20 differs from bar 4.
  float district = floor(row / 8.0) + floor(k / 3.0) * 2.0 + (side > 0.0 ? 1.0 : 0.0);
  float turn = step(abs(mod(district - phrase(), 4.0)), 0.5) * step(0.5, k);
  lit += 0.35 * turn;
  vRim *= 1.0 + 0.6 * turn;
  // The city behind dimmer than the avenue's chart, whose roofs carry a
  // bright cap so its outline reads as a graph.
  if (k > 0.5) {
    lit *= 0.75;
    vRim *= 0.75;
  } else {
    vRim *= 1.6;
  }
  float hot = landing();
  hot *= hot;
  hot *= hot * 0.8;
  // A build lights the city row by row out toward the horizon, counting
  // down to the landing.
  float front = building() * float(ROWS) * float(LOT);
  float dz = float(row * LOT - c.pos.z);
  hot = max(hot, 0.75 * building() * step(dz, front) * step(-1.0, dz));
  // Some tall towers carry the cover on a billboard.
  float board = step(0.9, t.hash2) * step(0.6, full) * float(tier == 0 && face < 2);
  vLight = vec4(max(lit, hot), hot, board, full);
  // The palette's hue farthest from the rim's.
  vec3 second = uPalette[0];
  float apart = 0.0;
  for (int i = 0; i < 4; i++) {
    float d = distance(normalize(uPalette[i] + 1e-3), normalize(vRim + 1e-3));
    if (d > apart) {
      apart = d;
      second = uPalette[i];
    }
  }
  vRim2 = second;
  vFogColor = fogColor();
  vLand = landing();
  vDz = float(0.5 * (t.lo.z + t.hi.z) - c.pos.z);
  vFog = fogAt(length(w - c.pos), c.pos.y);
}
