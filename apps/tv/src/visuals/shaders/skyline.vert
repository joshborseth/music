// SKYLINE (towers): solid depth-tested 3D towers drawn after skyline.glsl.
// Separated widths and alleys give genuine 3D skyline gaps against the sky;
// tall towers on FILM sprout architectural setbacks and spires.

flat out vec4 vBox;   // width, top (roof: depth), kind (0 front/back, 1 side, 2 roof), hash
flat out vec3 vRim;
flat out vec3 vRim2;
flat out vec4 vLight; // windows lit, hot, billboard flag, full height
flat out vec3 vFogColor;
flat out float vLand;
flat out float vDz;
flat out float vSideSign;
out vec2 vFace;
out float vWz;  // how far across the ground from the camera
out float vWy;  // how high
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
  vSideSign = 1.0;
  vFace = vec2(0.0);
  vWz = 0.0;
  vWy = 0.0;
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

  // Architectural setbacks & spires on tall towers (FILM).
  if (tier >= 1) {
    float tall = float(hi.y);
    if (tall < 0.55 || (k < 0.5 && tall < 0.9)) {
      hide();
      return;
    }
    highp vec2 inset = (hi.xz - lo.xz) * 0.22;
    lo.xz += inset;
    hi.xz -= inset;
    lo.y = hi.y;
    hi.y = hi.y + tall * 0.16;
    full = float(hi.y);
    if (tier == 2) {
      if (t.hash < 0.72) {
        hide();
        return;
      }
      highp vec2 spire = (hi.xz - lo.xz) * 0.40;
      lo.xz += spire;
      hi.xz -= spire;
      lo.y = hi.y;
      hi.y = hi.y + tall * 0.30;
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
  float sideSign = side;
  if (face == 0) {
    highp float z;
    if (c.pos.z < lo.z) z = lo.z;
    else if (c.pos.z > hi.z) z = hi.z;
    else {
      hide();
      return;
    }
    w = vec3(mix(lo.x, hi.x, a), mix(lo.y, hi.y, b), z);
    vFace = vec2(w.x - lo.x, w.y - lo.y);
    width = float(hi.x - lo.x);
    top = float(hi.y - lo.y);
  } else if (face == 1) {
    highp float x;
    if (c.pos.x < lo.x) { x = lo.x; sideSign = -1.0; }
    else if (c.pos.x > hi.x) { x = hi.x; sideSign = 1.0; }
    else {
      hide();
      return;
    }
    w = vec3(x, mix(lo.y, hi.y, b), mix(lo.z, hi.z, a));
    vFace = vec2(w.z - lo.z, w.y - lo.y);
    width = float(hi.z - lo.z);
    top = float(hi.y - lo.y);
  } else {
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
  vWz = float(length(w.xz - c.pos.xz));
  vWy = float(w.y);
  vBox = vec4(width, top, kind, t.hash);
  // The avenue's chart rows marked by the size: windows there keep the
  // cover's accent while the city behind takes its other colours.
  vSideSign = sideSign * (k < 0.5 ? 2.0 : 1.0);

  // Bounded architectural rim hue (strictly from cover palette, never blown to 6x).
  vec3 rim = districtHue(row, k, side);
  float beatS = clamp(uBeatSeconds, 0.25, 1.2);
  float crest = t.music.ahead / (0.5 * beatS);
  rim *= 1.0 + 0.85 * exp(-crest * crest);

  float now = spectrum(t.music.band);
  float lit = (0.20 + 0.34 * now + 0.14 * uEnergy + 0.16 * t.music.level) * (1.0 - 0.85 * uStop);

  // 4-bar district activation shift.
  float district = floor(row / 6.0) + floor(k / 3.0) * 2.0 + (side > 0.0 ? 1.0 : 0.0);
  float turn = step(abs(mod(district - phrase(), 4.0)), 0.5) * step(0.5, k);
  lit += 0.25 * turn;
  rim *= 1.0 + 0.3 * turn;

  if (k < 0.5) {
    // Toward white only on a monochrome cover; a coloured one keeps its
    // hue (white turns crimson pink).
    rim = mix(rim, uColorHot, 0.2 * coverNeutrality()) * 1.15;
  } else {
    lit *= 0.82;
    rim *= 0.88;
  }

  float land = landing();
  float hot = land * land * land * 0.65;
  // The countdown: a wall of hot windows rolls in from the horizon over
  // the build's last bars, a row a half beat, and reaches the camera as
  // it lands.
  float beatS0 = clamp(uBeatSeconds, 0.25, 1.2);
  float front = uCueIn / beatS0 * 2.0 * float(LOT) + 1.0;
  float dz = float(row * LOT - c.pos.z);
  float rolling = building() * step(uCueIn, 8.0 * beatS0);
  hot = max(hot, 0.85 * rolling * step(front, dz) * step(dz, front + 3.0 * float(LOT)));
  hot = max(hot, 0.3 * building() * step(dz, float(ROWS) * float(LOT) * building()));
  // The landing lights every window, and a ring of hot rows spreads out
  // from the camera over the beat after it.
  float sl = slam();
  hot = max(hot, 0.9 * sl);
  float ringAt = uCueSince / beatS0 * 10.0;
  hot = max(hot, step(uCueSince, 3.0 * beatS0) * step(0.05, max(uCueLanded, uDrop))
    * exp(-pow((dz - ringAt) * 0.7, 2.0)));

  // Crisp cover billboards on select tall tower shafts.
  float board = step(0.89, t.hash2) * step(0.65, full) * float(tier == 0 && face < 2);
  vLight = vec4(max(lit, hot * 0.85), hot, board, full);
  vRim = rim;

  // Second cover swatch for snare window alternates.
  vec3 second = uColorD;
  float apart = 0.0;
  for (int i = 0; i < 4; i++) {
    float d = distance(normalize(uPalette[i] + 1e-3), normalize(rim + 1e-3));
    if (d > apart) {
      apart = d;
      second = uPalette[i];
    }
  }
  vRim2 = second;
  vFogColor = fogColor();
  vLand = land;
  vDz = float(0.5 * (t.lo.z + t.hi.z) - c.pos.z);
  vFog = fogAt(length(w - c.pos), c.pos.y);
}
