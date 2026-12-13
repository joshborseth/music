// ORRERY (bodies): every hit to come as a point sprite in the orrery's 3D
// world (comes after orrery.glsl, `with_scene`), round its part's orbit,
// seen through the same camera: nearer is bigger. `SUBS` points for each
// row of the score and part. On its way to the gate: a kick is a planet
// lit from the sun, a snare a comet with its tail back along its orbit, a
// hat a glint, the lead a ribbon of light floating as high over its orbit
// as its pitch. Crossing the gate it fires: a kick flares and throws its
// points out as debris in every direction, a snare flashes as its tail
// sweeps in after it, a hat sprays sparks, the lead's note flashes.

#ifdef FILM
const int SUBS = 20;
#else
const int SUBS = 4;
#endif
const int INSTRUMENTS = 4;
// The most a sprite may grow, in heights of the picture.
#ifdef FILM
float capPx = 0.45;
#else
// On the TV a big sprite's every pixel costs, even where it is clear.
float capPx = 0.22;
#endif

out vec3 vColor;
out vec3 vColor2;
out float vShape;
out vec3 vDir;
out float vSize;

void hide() {
  gl_Position = NOWHERE;
  gl_PointSize = 1.0;
  vColor = vec3(0.0);
  vColor2 = vec3(0.0);
  vShape = 0.0;
  vDir = vec3(0.0, 0.0, 1.0);
  vSize = 1.0;
}

// How much of a point the sun hides (1 seen, 0 behind it).
float seen(vec3 p) {
  vec3 v = p - gPos;
  float len = length(v);
  vec3 rd = v / len;
  float b = dot(gPos, rd);
  float h = b * b - (dot(gPos, gPos) - uOrreryMore.y * uOrreryMore.y);
  if (h <= 0.0) return 1.0;
  return -b - sqrt(h) < len ? 0.0 : 1.0;
}

// A sprite `size` across in the world (at least `least` pixels) at `p`;
// `light` toward the sun, in the camera's terms.
void place(vec3 p, float size, float least, vec3 color, vec3 color2, float shape) {
  vec3 v = p - gPos;
  float z = dot(v, gFw);
  if (z < 0.1) {
    hide();
    return;
  }
  vec2 s = vec2(dot(v, gRt), dot(v, gUp)) * gF / z;
  float px = clamp(size * gF / z * uRes.y, least * uRes.y / 1080.0, capPx * uRes.y);
  vec3 toSun = normalize(-p);
  gl_Position = placed(s);
  gl_PointSize = max(px, 1.0);
  vColor = color;
  vColor2 = color2;
  vShape = shape;
  vDir = vec3(dot(toSun, gRt), dot(toSun, gUp), -dot(toSun, gFw));
  vSize = max(px, 1.0);
}

void main() {
  setup();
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
  int part = instrument == 3 ? 4 : instrument;
  vec3 hue = partHue(part);
  // The lead's gems in the cover's strong colour on a chrome ribbon.
  vec3 gem = swatch(uColorA);
  // Coming in over the last beat of the reach.
  float fadeIn = smoothstep(reach(), reach() - beatSec(), b.ahead);
  vec3 gate = orbitPoint(part, NOW, 0.0);

  if (instrument == 3) {
    // The lead: a ribbon over its orbit, as high as the pitch, `SUBS`
    // points from this row to the next.
        float f = float(sub) / float(SUBS);
    float nextPitch = scoreTexel(SCORE_MELODY, row + 1);
    bool joined = nextPitch > 0.0 && scoreTexel(SCORE_LEAD, row + 1) > 0.2;
    if (sub > 0 && !joined) {
      hide();
      return;
    }
    float pitch = mix(b.pitch, joined ? nextPitch : b.pitch, f);
    float ahead = b.ahead + f / max(uScoreRate, 1.0);
    float liftAt = (0.04 + 0.32 * pitch) * gScale;
    capPx = 0.035;
    if (ahead < 0.0) {
      // Through the gate: the note flashes and rises away.
      float age = -ahead;
      float level = smoothstep(0.45, 0.0, age) * (0.6 + 0.4 * b.accent);
      vec3 p = orbitPoint(part, NOW, liftAt + age * 0.8);
      if (sub > 0) {
        hide();
        return;
      }
      place(p, 0.09 * (1.0 + 2.0 * age) * (0.5 + 0.5 * b.accent), 4.0, gem * level, gem, 3.0);
      return;
    }
    vec3 p = orbitPoint(part, angleAt(ahead), liftAt);
    float level = fadeIn * seen(p) * min(0.55 + 0.6 * b.strength, 1.0);
    if (sub == 0 && b.accent > 0.5) {
      capPx = 0.04;
      place(p, 0.07, 6.0, gem * level, gem, 3.0);
    } else {
      place(p, 0.05, 6.0, gem * level, gem, 6.0);
    }
    return;
  }

  if (instrument == 1 && sub > 0) {
    // The snare's tail: back along its orbit, tapering, and once the head
    // has fired, sweeping in after it.
    float f = float(sub) / float(SUBS - 1);
    float at = b.ahead + f * 1.1 * beatSec();
    if (at < 0.0) {
      hide();
      return;
    }
    vec3 p = orbitPoint(1, angleAt(at), 0.0);
    float level = (1.0 - f) * fadeIn * seen(p);
    place(p, mix(0.05, 0.012, f), 2.0, hue * level, hue, 6.0);
    return;
  }

  if (b.ahead >= 0.0) {
    if (sub > 0) {
      hide();
      return;
    }
    vec3 p = orbitPoint(part, angleAt(b.ahead), 0.0);
    float level = fadeIn * seen(p);
    if (instrument == 0) {
      place(p, (0.17 + 0.07 * b.strength) * gScale, 12.0, hue * level, hue * 0.55 * level, 0.0);
    } else if (instrument == 1) {
      place(p, 0.07 * gScale, 6.0, hue * level, hue, 1.0);
    } else {
      place(p, 0.05 * gScale, 5.0, hue * level, hue, 2.0);
    }
    return;
  }

  // It has crossed the gate: it fires there.
  float age = -b.ahead;
  if (instrument == 2) {
    // A spray of sparks off the hat's orbit, out into the air.
    float h1 = hash12(vec2(float(sub) * 7.3, b.seed * 91.0));
    float h2 = hash12(vec2(float(sub) * 3.1 + 5.0, b.seed * 53.0));
    float h3 = hash12(vec2(float(sub) * 1.7 + 2.0, b.seed * 17.0));
    vec3 dir = normalize(vec3(h1 - 0.5, 0.35 + h3, h2 - 0.5 - 0.6));
    vec3 p = gate + dir * age * (0.9 + 1.2 * h2) * gScale;
    float level = smoothstep(0.45, 0.1, age);
    place(p, 0.03 * (1.0 - age), 3.0, hue * level, hue, 2.0);
    return;
  }
  if (instrument == 0 && sub > 1) {
    // The kick's debris, thrown out in every direction.
    float h1 = hash12(vec2(float(sub) * 5.7, b.seed * 71.0));
    float h2 = hash12(vec2(float(sub) * 2.3 + 9.0, b.seed * 37.0));
    float h3 = hash12(vec2(float(sub) * 4.1 + 1.0, b.seed * 13.0));
    float a = h1 * TAU;
    float y = h3 * 2.0 - 1.0;
    vec3 dir = vec3(cos(a) * sqrt(1.0 - y * y), y, sin(a) * sqrt(1.0 - y * y));
    vec3 p = gate + dir * age * (1.2 + 1.0 * h2) * gScale;
    float level = smoothstep(0.5, 0.05, age);
    place(p, 0.045 * (1.0 - age), 3.0, hue * level, hue * 0.55, 0.0);
    return;
  }
  if (sub > 1 || (sub == 1 && instrument != 0)) {
    hide();
    return;
  }
  if (instrument == 0) {
    if (sub == 0) {
      // A ring of light thrown out from the gate, flat in the orbit.
      float level = smoothstep(0.4, 0.0, age);
      place(gate, (0.2 + age * 2.4) * gScale, 20.0, hue * level, hue, 4.0);
    } else {
      // The planet itself, swelling as it goes into the gate.
      float level = smoothstep(0.15, 0.0, age);
      place(gate, (0.13 + 0.06 * b.strength) * gScale * (1.0 + age * 3.0), 10.0, hue * level, hue * 0.55 * level, 0.0);
    }
  } else if (instrument == 1) {
    float level = smoothstep(0.35, 0.0, age);
    place(gate, (0.45 + age * 1.6) * gScale, 40.0, hue * level, hue, 5.0);
  }
}
