// ORRERY (bodies): every hit to come as a hard-edged point sprite on its
// part's orbit (comes after orrery.glsl, `with_scene`), `SUBS` points for
// each row of the score and part. On its way to the now line: a kick is a
// ringed planet, a snare a comet's head with its tail (the other points,
// back along the orbit), a hat a spark, a lead note a gem. Crossing the
// line it fires: a kick bursts in a ring and throws its points out as
// debris, a snare in a wide cross flare as its tail sweeps in after it, a
// hat sprays its points as sparks along the orbit, a gem flashes.

#ifdef FILM
const int SUBS = 20;
#else
const int SUBS = 4;
#endif
const int INSTRUMENTS = 4;

out vec3 vColor;
out vec3 vColor2;
out float vShape;
out vec2 vDir;
out float vSize;

void hide() {
  gl_Position = NOWHERE;
  gl_PointSize = 1.0;
  vColor = vec3(0.0);
  vColor2 = vec3(0.0);
  vShape = 0.0;
  vDir = vec2(1.0, 0.0);
  vSize = 1.0;
}

// Nearer the viewer (lower in the tilted plane) is a little larger.
float nearness(vec2 q) {
  return clamp(1.0 - 0.45 * q.y, 0.7, 1.4);
}

// Hidden behind the sun's disc.
float behindSun(vec2 q, vec2 p) {
  float covered = smoothstep(sunRadius(), sunRadius() * 0.9, length(p - sunAt()));
  return 1.0 - covered * step(0.0, q.y);
}

void place(vec2 p, float size, vec3 color, vec3 color2, float shape, vec2 dir) {
  float px = max(size * uRes.y / 1080.0, 1.0);
  gl_Position = placed(p);
  gl_PointSize = px;
  vColor = color;
  vColor2 = color2;
  vShape = shape;
  vDir = dir;
  vSize = px;
}

void main() {
  int id = gl_VertexID;
  int sub = id % SUBS;
  int rest = id / SUBS;
  int row = rest % SCORE_TEXELS;
  int instrument = rest / SCORE_TEXELS;
  if (instrument >= INSTRUMENTS) {
    hide();
    return;
  }
  Body b = bodyAt(instrument, row);
  if (!b.on) {
    hide();
    return;
  }
  // Coming in over the stretch behind the now line.
  float sweep = lookBeats() * beatSec() / SWEEP;
  float fadeIn = smoothstep(min(AHEAD + 0.3, sweep), min(AHEAD, sweep) - 0.6 * beatSec(), b.ahead);
  vec3 hue = partColor(instrument == 3 ? 4 : instrument);
  if (instrument == 3) hue = vivid(max(hueTurn(pal(b.pitch * 0.8 + 0.2), 0.5 * narrowPalette()), 0.0));
  // Where the now line crosses this part's orbit.
  vec2 qNow = bodyPlane(instrument, b.pitch, 0.0);
  vec2 pNow = toScreen(qNow);
  vec2 outNow = normalize(pNow - sunAt() + 1e-5);

  if (instrument == 1 && sub > 0) {
    // The snare's tail: back along the orbit, tapering, and once the head
    // has fired, sweeping in after it.
    float f = float(sub) / float(SUBS - 1);
    float at = b.ahead + f * 1.1 * beatSec();
    if (at < 0.0) {
      hide();
      return;
    }
    vec2 q = bodyPlane(1, 0.0, at);
    vec2 p = toScreen(q);
    float level = (1.0 - f) * (0.35 + 0.65 * (1.0 - f)) * fadeIn * behindSun(q, p);
    vec3 tint = mix(vec3(1.0), hue, 0.35 + 0.65 * f);
    place(p, mix(30.0, 7.0, f) * nearness(q), tint * level, hue, 6.0, vec2(1.0, 0.0));
    return;
  }

  if (b.ahead >= 0.0) {
    if (sub > 0) {
      hide();
      return;
    }
    vec2 q = bodyPlane(instrument, b.pitch, b.ahead);
    vec2 p = toScreen(q);
    float near = nearness(q);
    float level = fadeIn * behindSun(q, p);
    if (instrument == 0) {
      // A planet lit from the sun.
      vec2 toSun = normalize(sunAt() - p + 1e-5);
      place(p, (100.0 + 35.0 * b.strength) * near, hue * level, partColor(2) * level, 0.0, toSun);
    } else if (instrument == 1) {
      vec2 next = toScreen(bodyPlane(1, 0.0, max(b.ahead - 0.05, 0.0)));
      place(p, 40.0 * near, hue * level, hue, 1.0, normalize(next - p + 1e-5));
    } else if (instrument == 2) {
      place(p, 30.0 * near, hue * level, hue, 2.0, vec2(1.0, 0.0));
    } else {
      place(p, (24.0 + 30.0 * b.accent) * near, hue * level * (0.6 + 0.4 * b.strength), partColor(4), 3.0, vec2(1.0, 0.0));
    }
    return;
  }

  // It has crossed the now line: it fires there.
  float age = -b.ahead;
  if (instrument == 2) {
    // A spray of sparks off the hat's orbit.
    float h1 = hash12(vec2(float(sub) * 7.3, b.seed * 91.0));
    float h2 = hash12(vec2(float(sub) * 3.1 + 5.0, b.seed * 53.0));
    // Fanned along the orbit both ways and out, flying fast.
    vec2 along = vec2(-outNow.y, outNow.x) * (h1 < 0.5 ? 1.0 : -1.0);
    vec2 dir = normalize(mix(along, outNow, 0.25 + 0.6 * fract(h1 * 7.0)));
    vec2 p = pNow + dir * age * (0.8 + 1.4 * h2) * orbitScale();
    float level = smoothstep(0.45, 0.15, age) * 1.4;
    place(p, 26.0 * (1.0 - 1.2 * age), mix(vec3(1.0), hue, 0.6) * level, hue, 2.0, dir);
    return;
  }
  if (instrument == 0 && sub > 1) {
    // The kick's debris: a ring of the kick's color thrown out round the
    // now line, across the front of the plane.
    float h1 = hash12(vec2(float(sub) * 5.7, b.seed * 71.0));
    float h2 = hash12(vec2(float(sub) * 2.3 + 9.0, b.seed * 37.0));
    float angle = (float(sub - 2) + h1 * 0.6) / float(SUBS - 2) * TAU;
    vec2 qd = qNow + vec2(cos(angle), sin(angle)) * age * (1.1 + 0.6 * h2) * orbitScale();
    vec2 p = toScreen(qd);
    float level = smoothstep(0.5, 0.1, age) * 1.5;
    place(p, 46.0 * (1.0 - age), mix(hue, vec3(1.0), 0.25) * level, hue, 2.0, normalize(p - pNow + 1e-5));
    return;
  }
  if (sub > 1) {
    hide();
    return;
  }
  if (instrument == 0) {
    if (sub == 0) {
      float level = smoothstep(0.45, 0.0, age);
      place(pNow, 120.0 + age * 1600.0, hue * level, hue, 4.0, outNow);
    } else {
      // The planet itself, flaring as it goes into the line.
      float level = smoothstep(0.12, 0.0, age);
      place(pNow, (100.0 + 35.0 * b.strength) * (1.0 - age * 3.0) * nearness(qNow), mix(hue, vec3(1.0), 0.4) * level, partColor(2) * level, 0.0, normalize(sunAt() - pNow));
    }
  } else if (instrument == 1) {
    if (sub == 1) {
      hide();
      return;
    }
    float level = smoothstep(0.35, 0.0, age) * 1.3;
    place(pNow, 340.0 + age * 900.0, mix(hue, vec3(1.0, 0.95, 0.7), 0.6) * level, hue, 5.0, outNow);
  } else {
    if (sub == 1) {
      hide();
      return;
    }
    float level = smoothstep(0.3, 0.0, age) * b.accent;
    place(pNow, (24.0 + 30.0 * b.accent) * (1.0 + age * 4.0) * nearness(qNow), hue * level, partColor(4), 3.0, outNow);
  }
}
