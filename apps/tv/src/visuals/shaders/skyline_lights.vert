// SKYLINE (lights): additive 3D lights drawn over the depth-buffered city:
// 1. BEAMS (10): volumetric sky searchlights sweeping on hats & crossing on snares.
// 2. BEACONS (ROWS * 2 * SIDE): kick-triggered cover-colored roof beacons & spire strobes.
// 3. LAMPS (2 * ROWS): avenue streetlamps strobing sequentially down the boulevard on hats.
// 4. MELODY (48): thick, mitered, banking 3D sky-ribbon floating down the center
//    canyon at 1/3 frame height, rising & curving cleanly with uMelody / uLead.

const int BEAMS = 10;

out vec2 vQuad;
flat out vec3 vColor;
flat out vec3 vAltColor;
flat out float vKind;
out float vRibZ;

void hide() {
  gl_Position = NOWHERE;
  vQuad = vec2(0.0);
  vColor = vec3(0.0);
  vAltColor = vec3(0.0);
  vKind = 0.0;
  vRibZ = 0.0;
}

highp vec4 offsetClip(highp vec4 centre, highp vec2 off) {
  highp float aspect = uRes.x / uRes.y;
  return centre + vec4(off.x * 2.0 / aspect, off.y * 2.0, 0.0, 0.0) * centre.w;
}

// Smooth 3D melody curve down the center canyon in front of the camera.
// Returns world position and outputs smoothed note height [0..1] and lead [0..1].
highp vec3 melodyCurve(float s, Cam c, out float noteOut, out float leadOut) {
  highp float beat = clamp(uBeatSeconds, 0.25, 1.2);
  highp float maxAhead = 10.5;
  highp float aheadBeats = 0.45 + s * maxAhead;
  highp float ahead = aheadBeats * beat;

  if (hasScore() > 0.5) {
    float n0 = score(SCORE_MELODY, max(ahead - 0.16 * beat, -0.1));
    float n1 = score(SCORE_MELODY, ahead);
    float n2 = score(SCORE_MELODY, ahead + 0.16 * beat);
    noteOut = (n0 + 2.0 * n1 + n2) * 0.25;
    leadOut = score(SCORE_LEAD, ahead);
  } else {
    noteOut = uMelody;
    leadOut = smoothstep(0.1, 0.5, uLead);
  }
  // Anchor the nearest segment smoothly to live uMelody/uLead so it breathes with now.
  noteOut = mix(uMelody, noteOut, smoothstep(0.0, 0.14, s));
  leadOut = mix(smoothstep(0.1, 0.5, uLead), leadOut, smoothstep(0.0, 0.14, s));

  // Close in front of the camera, so the notes swing it up and down a
  // good part of the screen: the line coming is drawn toward you.
  // Down the whole avenue toward the camera, below its eye, at a height
  // above the road that follows the pitch: the line coming in rides in.
  highp float dz = 1.6 + s * 12.0;
  highp float sway = (0.1 + 0.08 * leadOut) * sin(s * PI * 2.2 + float(uBeats) * 0.38 + uSeed * 6.0) * smoothstep(0.0, 0.25, s);
  highp float y = 0.3 + (0.15 + 0.85 * noteOut) * min(c.pos.y, 1.3) * (0.6 + 0.3 * leadOut);
  // Always below the camera's eye, so a low camera never flies into it.
  y = max(min(y + 0.25, c.pos.y * 0.88), 0.4);
  // Off to one side of the avenue, so it is seen across, not end on,
  // and its rise and fall reads against the towers.
  return vec3(c.pos.x * 0.3 + 0.36 + sway * 0.6, y, c.pos.z + dz);
}

void main() {
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  vec2 q = quadCorner(corner);
  Cam c = camera();
  highp float camRow = floor(c.pos.z / LOT);

  if (id < BEAMS) {
    float i = float(id);
    highp float base = camRow + 5.0;
    highp float row = base + mod(i * 2.3 + floor(i * 0.5) - base, 24.0);
    row = floor(row);
    float side = mod(i, 2.0) < 0.5 ? -1.0 : 1.0;
    float k = floor(hash12(vec2(row, i + 3.0)) * 5.0);
    Tower t = towerAt(row, k, side, 0, 1);
    highp vec3 a = vec3(0.5 * (t.lo.x + t.hi.x), t.hi.y + 0.02, 0.5 * (t.lo.z + t.hi.z));

    float sweep = sin(float(uTime) * (0.38 + 0.11 * i) + i * 1.7 + uSeed * 9.0);
    float step16 = hash12(vec2(floor(float(uBeats) * 4.0), i)) - 0.5;
    float land = landing();
    // Snare swings beams into an X across the avenue; landing blasts them wide!
    float lean = 0.24 + 0.18 * sweep - 0.62 * uSnare + 0.32 * land * land + 0.45 * step16 * smoothstep(0.1, 0.4, uHat);
    float turn = 0.55 * cos(float(uTime) * 0.28 + i * 2.1);
    highp vec3 dir = normalize(vec3(side * sin(lean), cos(lean), 0.35 + 0.4 * sin(turn)));
    highp vec3 meet = vec3(0.0, 0.25, c.pos.z + 24.0);
    dir = normalize(mix(dir, normalize(meet - a), building() * building()));

    highp float len = 30.0;
    highp vec3 b = a + dir * len;
    highp vec4 ca = project(c, a);
    highp vec4 cb = project(c, b);
    float level = (0.18 + 0.24 * uEnergy + 1.45 * uSnare + 0.65 * land + 0.55 * uTension) * (1.0 - uStop);
    if (ca.w < NEAR_PLANE || level < 0.02) {
      hide();
      return;
    }
    if (cb.w < 1.0) {
      highp float keep = (ca.w - 1.0) / max(ca.w - cb.w, 1e-4);
      if (keep < 0.05) {
        hide();
        return;
      }
      len *= keep;
      b = mix(a, b, keep);
      cb = project(c, b);
    }
    highp float aspect = uRes.x / uRes.y;
    highp vec2 sa = ca.xy / ca.w * vec2(aspect, 1.0) * 0.5;
    highp vec2 sb = cb.xy / cb.w * vec2(aspect, 1.0) * 0.5;
    highp vec2 along = sb - sa;
    highp vec2 n = normalize(vec2(-along.y, along.x) + 1e-6);
    highp float wa = max(0.07 * focal() / ca.w, pixels(4.0));
    highp float wb = clamp((0.07 + 0.14 * float(len)) * focal() / cb.w, pixels(4.0), 0.12);
    highp vec4 end = q.x < 0.5 ? ca : cb;
    highp float half_ = q.x < 0.5 ? wa : wb;
    gl_Position = offsetClip(end, n * q.y * half_);
    vQuad = q;
    vColor = (mod(i, 2.0) < 0.5 ? uColorA : uColorD) * 1.4 * level;
    vAltColor = uColorHot;
    vKind = 0.0;
    vRibZ = 0.0;
    return;
  }

  int towers = ROWS * 2 * SIDE;
  if (id >= BEAMS + towers + LAMPS) {
    // BOLD 3D MITERED MELODY SKY-RIBBON floating down the avenue!
    // The last few of the ribbon's quads are posts holding the tube up off
    // the road, so its height reads.
    int j = id - BEAMS - towers - LAMPS;
    const int POSTS = 8;
    const int TUBE = MELODY - POSTS;
    if (j >= TUBE) {
      float sp = (float(j - TUBE) + fract(-float(uBeats) * 0.25)) / float(POSTS) * 0.8;
      float pn, pl;
      highp vec3 top = melodyCurve(sp, c, pn, pl);
      highp vec3 foot = vec3(top.x, 0.0, top.z);
      highp vec4 pt = project(c, top);
      highp vec4 pf = project(c, foot);
      if (pt.w < NEAR_PLANE || pf.w < NEAR_PLANE) {
        hide();
        return;
      }
      highp float aspect = uRes.x / uRes.y;
      highp vec2 along = (pt.xy / pt.w - pf.xy / pf.w) * vec2(aspect, 1.0);
      highp vec2 n = normalize(vec2(-along.y, along.x) + 1e-6);
      highp float halfW = max(0.012 * focal() / pt.w, pixels(2.0));
      gl_Position = offsetClip(q.x < 0.5 ? pf : pt, n * q.y * halfW);
      vQuad = q;
      float fadeP = (1.0 - fogAt(pt.w, c.pos.y)) * (1.0 - 0.6 * sp) * (1.0 - uStop);
      vColor = uColorA * 0.9 * fadeP;
      vAltColor = uColorA * 1.3 * fadeP;
      vKind = 2.0;
      vRibZ = 0.0;
      return;
    }
    float s0 = float(j) / float(TUBE);
    float s1 = float(j + 1) / float(TUBE);
    float ds = 0.5 / float(TUBE);

    float note0, lead0, note1, lead1, tmpN, tmpL;
    highp vec3 p0 = melodyCurve(s0, c, note0, lead0);
    highp vec3 p1 = melodyCurve(s1, c, note1, lead1);
    highp vec3 p0Prev = melodyCurve(max(s0 - ds, 0.0), c, tmpN, tmpL);
    highp vec3 p0Next = melodyCurve(min(s0 + ds, 1.0), c, tmpN, tmpL);
    highp vec3 p1Prev = melodyCurve(max(s1 - ds, 0.0), c, tmpN, tmpL);
    highp vec3 p1Next = melodyCurve(min(s1 + ds, 1.0), c, tmpN, tmpL);

    // A tube facing the screen: each end widened across the line's own
    // direction there on screen, so neighbouring segments meet, thick in
    // front of the camera and never thinner than a few pixels far off.
    highp vec3 centerW = q.x < 0.5 ? p0 : p1;
    highp vec4 centerP = project(c, centerW);
    highp vec4 aP = project(c, q.x < 0.5 ? p0Prev : p1Prev);
    highp vec4 bP = project(c, q.x < 0.5 ? p0Next : p1Next);
    if (centerP.w < NEAR_PLANE || aP.w < NEAR_PLANE * 0.5) {
      hide();
      return;
    }
    highp float aspect = uRes.x / uRes.y;
    highp vec2 along = (bP.xy / bP.w - aP.xy / aP.w) * vec2(aspect, 1.0);
    highp vec2 n = normalize(vec2(-along.y, along.x) + 1e-6);
    float sCur = q.x < 0.5 ? s0 : s1;
    float note = q.x < 0.5 ? note0 : note1;
    float lead = q.x < 0.5 ? lead0 : lead1;
    highp float half_ = max((0.04 + 0.02 * lead) * focal() / centerP.w, pixels(4.0));

    gl_Position = offsetClip(centerP, n * q.y * half_);
    vQuad = q;
    vRibZ = float(centerW.z - c.pos.z);

    // Contrasting cover swatches: bright `uColorD` / `uColorHot` rails + spine
    // framing a vivid `uColorA` / `uColorC` translucent deck!
    float fade = (1.0 - smoothstep(0.82, 1.0, sCur)) * (1.0 - fogAt(centerP.w, c.pos.y)) * (1.0 - 0.8 * uStop);
    // Dimmer with distance, so the far end never piles up at the
    // vanishing point.
    fade *= 1.0 - 0.75 * smoothstep(0.1, 0.8, sCur);
    float energy = (0.5 + 0.4 * lead + 0.3 * note) * fade;
    vColor = uColorA * energy;
    vAltColor = uColorA * (energy * 1.6);
    vKind = 2.0;
    return;
  }

  // Avenue streetlamps strobing down the boulevard with hi-hats.
  if (id >= BEAMS + towers) {
    int l = id - BEAMS - towers;
    float lampSide = (l & 1) == 0 ? -1.0 : 1.0;
    highp float li = floor(c.pos.z / LOT) - 1.0 + float(l >> 1);
    highp vec3 at = vec3(lampSide * (AVENUE - 0.05), 0.18, li * LOT);
    highp vec4 ca = project(c, at);
    float lit = lampLight(li) * (1.0 - uStop);
    if (ca.w < NEAR_PLANE) {
      hide();
      return;
    }
    highp float size = max(0.055 * (1.0 + 0.75 * min(lit, 2.0)) * focal() / ca.w, pixels(4.0));
    gl_Position = offsetClip(ca, vec2(q.x * 2.0 - 1.0, q.y) * size);
    vQuad = vec2(q.x * 2.0 - 1.0, q.y);
    vColor = uColorA * 1.3 * lit * (1.0 - fogAt(ca.w, c.pos.y));
    vAltColor = uColorHot;
    vKind = 1.0;
    vRibZ = 0.0;
    return;
  }

  // Roof beacons: 100% cover-colored (NO hardcoded red!), sitting cleanly atop
  // kick-row towers and tall skyscraper spires.
  int tid = id - BEAMS;
  int perRow = 2 * SIDE;
  int r = tid / perRow;
  int col = tid - r * perRow;
  float side = (col & 1) == 0 ? -1.0 : 1.0;
  float k = float(col >> 1);
  highp float row = camRow - 2.0 + float(r);
  Tower t = lotAt(row, k, side, 0, 1);
  float kick = t.built > 0.5 && t.hash < 0.65 ? kickAt(row) : 0.0;
  kick *= step(0.32, kick);
  float tall = step(0.84, t.hash);
  if (t.built < 0.5 || (kick < 0.01 && tall < 0.5)) {
    hide();
    return;
  }
  raise(t, row, k, side, 0);
  highp float topY = t.hi.y;
#ifdef FILM
  if (topY >= 0.55 && !(k < 0.5 && topY < 0.9)) {
    topY += float(t.hi.y) * 0.16;
    if (t.hash >= 0.72) topY += float(t.hi.y) * 0.30;
  }
#endif
  highp vec3 at = vec3(0.5 * (t.lo.x + t.hi.x), topY + 0.05, 0.5 * (t.lo.z + t.hi.z));
  highp vec4 ca = project(c, at);
  if (ca.w < NEAR_PLANE) {
    hide();
    return;
  }
  float fire = exp(-abs(t.music.ahead) * 9.0);
  float blink = step(0.7, fract(float(uTime) * 0.6 + t.hash * 5.0));
  vec3 kickTint = uColorA * 1.3;
  vec3 color = kick > 0.01
    ? kickTint * (0.65 + 0.35 * kick) * (0.85 + 2.6 * fire)
    : (t.hash2 < 0.5 ? uColorD : uColorE) * (0.22 + 0.78 * blink);
  highp float size = max((kick > 0.01 ? 0.05 + 0.18 * fire : 0.035) * focal() / ca.w, pixels(3.0));
  gl_Position = offsetClip(ca, vec2(q.x * 2.0 - 1.0, q.y) * size);
  vQuad = vec2(q.x * 2.0 - 1.0, q.y);
  vColor = color * (1.0 - fogAt(ca.w, c.pos.y)) * (1.0 - uStop);
  vAltColor = uColorHot;
  vKind = 1.0;
  vRibZ = 0.0;
}
