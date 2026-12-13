// SKYLINE (lights): added over the towers, behind them where they stand in
// front (depth-tested, not written). First `BEAMS` searchlights from the
// roofs of towers ahead, swinging across the sky, swung over and lit up by
// the snare; then a glow on every tower's roof, a lot each, in the order
// the towers are drawn: a red beacon where a kick is due on its row,
// lighting as the kick plays, and a slow blinking light on the tall ones.
// Then the street lamps' heads down both sides of the avenue, strobing
// with the hats; last, the melody to come as a thick ribbon at eye level.
// A beam is a quad from the roof up into the sky, wider as it goes; a
// beacon or a lamp a square facing the camera.

const int BEAMS = 10;

out vec2 vQuad;
flat out vec3 vColor;
flat out float vKind;

void hide() {
  gl_Position = NOWHERE;
  vQuad = vec2(0.0);
  vColor = vec3(0.0);
  vKind = 0.0;
}

// Clip coordinates of `centre` (clip, as `project`) moved `off` across
// the screen in centred units.
highp vec4 offsetClip(highp vec4 centre, highp vec2 off) {
  highp float aspect = uRes.x / uRes.y;
  return centre + vec4(off.x * 2.0 / aspect, off.y * 2.0, 0.0, 0.0) * centre.w;
}

void main() {
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  vec2 q = quadCorner(corner);
  Cam c = camera();
  highp float camRow = floor(c.pos.z / LOT);

  if (id < BEAMS) {
    // A searchlight: from the roof of a tower on a row that comes round
    // every 24, so it holds still in the city until it is passed.
    float i = float(id);
    highp float base = camRow + 5.0;
    highp float row = base + mod(i * 2.3 + floor(i * 0.5) - base, 24.0);
    row = floor(row);
    float side = mod(i, 2.0) < 0.5 ? -1.0 : 1.0;
    float k = floor(hash12(vec2(row, i + 3.0)) * 6.0);
    Tower t = towerAt(row, k, side, 0, 1);
    highp vec3 a = vec3(0.5 * (t.lo.x + t.hi.x), t.hi.y + 0.02, 0.5 * (t.lo.z + t.hi.z));
    // Each sweeps slowly and steps to a new aim on every hat; the snare
    // throws it over toward the avenue, so the beams of the two sides
    // cross.
    float sweep = sin(float(uTime) * (0.35 + 0.1 * i) + i * 1.7 + uSeed * 9.0);
    float step16 = hash12(vec2(floor(float(uBeats) * 4.0), i)) - 0.5;
    float lean = 0.25 + 0.2 * sweep - 0.55 * uSnare + 0.5 * step16 * smoothstep(0.1, 0.4, uHat);
    float turn = 0.6 * cos(float(uTime) * 0.27 + i * 2.1);
    highp vec3 dir = normalize(vec3(side * sin(lean), cos(lean), 0.35 + 0.4 * sin(turn)));
    // Through a build they swing down to meet at the far end of the avenue.
    highp vec3 meet = vec3(0.0, 0.0, c.pos.z + 26.0);
    dir = normalize(mix(dir, normalize(meet - a), building() * building()));
    highp float len = 30.0;
    highp vec3 b = a + dir * len;
    highp vec4 ca = project(c, a);
    highp vec4 cb = project(c, b);
    float level = (0.2 + 0.25 * uEnergy + 1.6 * uSnare + 0.6 * landing() + 0.6 * uTension) * (1.0 - uStop);
    if (ca.w < NEAR_PLANE || level < 0.02) {
      hide();
      return;
    }
    if (cb.w < 1.0) {
      // Cut it well before it passes over the camera.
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
    highp float wa = max(0.08 * focal() / ca.w, pixels(5.0));
    highp float wb = clamp((0.08 + 0.16 * float(len)) * focal() / cb.w, pixels(5.0), 0.14);
    highp vec4 end = q.x < 0.5 ? ca : cb;
    highp float half_ = q.x < 0.5 ? wa : wb;
    gl_Position = offsetClip(end, n * q.y * half_);
    vQuad = q;
    vColor = mixVivid(uColorHot, mix(uColorD, uColorF, mod(i, 2.0)), 0.55) * level;
    vKind = 0.0;
    return;
  }

  // The melody to come, as a thick ribbon of light down the avenue at the
  // camera's eye level, rising and falling with each note ahead: one
  // piece a quarter beat long, in the palette's colour farthest from the
  // haze, brightest while a lead plays.
  int towers = ROWS * 2 * SIDE;
  if (id >= BEAMS + towers + LAMPS) {
    float j = float(id - BEAMS - towers - LAMPS);
    highp float beat = clamp(uBeatSeconds, 0.25, 1.2);
    float lead = hasScore() > 0.5 ? score(SCORE_LEAD, (0.75 + j * 0.25) * beat) : smoothstep(0.1, 0.5, uLead);
    highp vec4 ends[2];
    float notes[2];
    for (int e = 0; e < 2; e++) {
      highp float aheadBeats = 0.9 + (j + float(e)) * 0.25;
      highp float ahead = aheadBeats * beat;
      float note = hasScore() > 0.5
        ? (score(SCORE_MELODY, ahead - 0.12 * beat) + score(SCORE_MELODY, ahead)
          + score(SCORE_MELODY, ahead + 0.12 * beat)) / 3.0
        : uMelody;
      // A lane in the air right of the avenue, rising and falling with its
      // note, running to the vanishing point.
      highp float sway = 0.15 * sin(PI * float(uBeats + aheadBeats) / 8.0 + uSeed * 6.0);
      // Its height follows the camera's view, so it stays in frame as the
      // camera climbs and dives.
      highp float dz = aheadBeats * 0.9;
      highp float viewY = c.pos.y + c.fwd.y / max(length(c.fwd.xz), 0.25) * dz;
      highp vec3 at = vec3(
        c.pos.x + 0.1 + 0.02 * dz + sway,
        max(viewY - 0.07 * dz + 0.45 * (note - 0.5), 0.35),
        c.pos.z + dz);
      ends[e] = project(c, at);
      notes[e] = note;
    }
    if (ends[0].w < 0.3 || ends[1].w < 0.3) {
      hide();
      return;
    }
    highp float aspect = uRes.x / uRes.y;
    highp vec2 sa = ends[0].xy / ends[0].w * vec2(aspect, 1.0) * 0.5;
    highp vec2 sb = ends[1].xy / ends[1].w * vec2(aspect, 1.0) * 0.5;
    highp vec2 n = normalize(vec2(sa.y - sb.y, sb.x - sa.x) + 1e-6);
    highp vec4 end = q.x < 0.5 ? ends[0] : ends[1];
    // A tube of even width on screen, so it never flares into a cone.
    highp float half_ = pixels(20.0);
    gl_Position = offsetClip(end, n * q.y * half_);
    vQuad = q;
    // The colour farthest from both the haze and the bass towers by the
    // avenue, so the line stands out.
    vec3 haze = normalize(fogColor() + 1e-3);
    vec3 bassHue = normalize(districtHue(0.0, 0.0, 1.0) + 1e-3);
    vec3 best = uColorA;
    float apart = 0.0;
    for (int i = 0; i < 4; i++) {
      vec3 n = normalize(uPalette[i] + 1e-3);
      float d = min(distance(n, haze), distance(n, bassHue));
      if (d > apart) {
        apart = d;
        best = uPalette[i];
      }
    }
    float note = q.x < 0.5 ? notes[0] : notes[1];
    vColor = mix(saturate3(best, 1.5) / max(peakOf3(best), 0.1), vec3(1.0), 0.25) * (0.9 + 0.6 * note)
      * (0.55 + 0.9 * lead) * (1.0 - fogAt(end.w, c.pos.y)) * (1.0 - 0.8 * uStop);
    vKind = 2.0;
    return;
  }

  // A street lamp's head: `ROWS` down each side of the avenue, from
  // just behind the camera, strobing with the hats (`lampLight`).
  if (id >= BEAMS + towers) {
    int l = id - BEAMS - towers;
    float lampSide = (l & 1) == 0 ? -1.0 : 1.0;
    highp float li = floor(c.pos.z / LOT) - 1.0 + float(l >> 1);
    highp vec3 at = vec3(lampSide * (AVENUE - 0.04), 0.16, li * LOT);
    highp vec4 ca = project(c, at);
    float lit = lampLight(li) * (1.0 - uStop);
    if (ca.w < NEAR_PLANE) {
      hide();
      return;
    }
    highp float size = max(0.05 * (1.0 + 0.8 * min(lit, 2.0)) * focal() / ca.w, pixels(4.0));
    gl_Position = offsetClip(ca, vec2(q.x * 2.0 - 1.0, q.y) * size);
    vQuad = vec2(q.x * 2.0 - 1.0, q.y);
    vColor = mixVivid(uColorHot, uColorF, 0.45) * lit * (1.0 - fogAt(ca.w, c.pos.y));
    vKind = 1.0;
    return;
  }

  // A beacon on tower `id - BEAMS`, numbered as the towers are.
  int tid = id - BEAMS;
  int perRow = 2 * SIDE;
  int r = tid / perRow;
  int col = tid - r * perRow;
  float side = (col & 1) == 0 ? -1.0 : 1.0;
  float k = float(col >> 1);
  highp float row = camRow - 2.0 + float(r);
  Tower t = lotAt(row, k, side, 0, 1);
  // Only a kick's row, or a skyscraper (`raise`), gets a light: decided
  // before the music is read for its height.
  float kick = t.built > 0.5 && t.hash < 0.6 ? kickAt(row) : 0.0;
  kick *= step(0.35, kick);
  float tall = step(0.86, t.hash);
  if (t.built < 0.5 || (kick < 0.01 && tall < 0.5)) {
    hide();
    return;
  }
  raise(t, row, k, side, 0);
  highp vec3 at = vec3(0.5 * (t.lo.x + t.hi.x), t.hi.y + 0.06, 0.5 * (t.lo.z + t.hi.z));
  highp vec4 ca = project(c, at);
  if (ca.w < NEAR_PLANE) {
    hide();
    return;
  }
  // The kick's beacon fires as its kick plays.
  float fire = exp(-abs(t.music.ahead) * 9.0);
  float blink = step(0.7, fract(float(uTime) * 0.6 + t.hash * 5.0));
  vec3 red = mixVivid(vec3(1.0, 0.08, 0.04), uColorE, 0.25);
  vec3 color = kick > 0.01
    ? mix(red * (0.6 + 0.4 * kick), uColorHot * 1.5, fire * 0.6) * (1.0 + 4.0 * fire)
    : mixVivid(uColorE, uColorF, t.hash2) * (0.2 + 0.8 * blink);
  highp float size = max((kick > 0.01 ? 0.05 + 0.22 * fire : 0.035) * focal() / ca.w, pixels(3.0));
  gl_Position = offsetClip(ca, vec2(q.x * 2.0 - 1.0, q.y) * size);
  vQuad = vec2(q.x * 2.0 - 1.0, q.y);
  vColor = color * (1.0 - fogAt(ca.w, c.pos.y)) * (1.0 - uStop);
  vKind = 1.0;
}
