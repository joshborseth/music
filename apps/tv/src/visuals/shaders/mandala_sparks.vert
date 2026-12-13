// MANDALA (sparks): points riding the seed ring and the petals' outer
// tips, mirrored into every petal like the lace, so the feedback carries
// each one out as a thread of filigree. The hats strike them: on each
// hat a new scatter, hot and a pixel or two across, most of it out on the
// tips. A film throws tens of thousands, the TV a few hundred.

out vec3 vColor;

void main() {
  float n = mandalaFolds();
  int copies = int(2.0 * n + 0.5);
  int id = gl_VertexID / copies;
  int copy = gl_VertexID - id * copies;
  float sparks = float(uVertices / copies);
  float k = float(id);

  // A new scatter every sixteenth; the hats light it.
  highp float sixteenth = floor(uBeats * 4.0);
  float h1 = hash12(vec2(k * 1.37, sixteenth + uSeed * 17.0));
  float h2 = hash12(vec2(k * 2.91 + 5.0, sixteenth * 1.3 + 2.0));
  float h3 = hash12(vec2(k * 0.73 + 9.0, sixteenth * 0.7 + 4.0));
  float lit = 0.15 + 0.85 * max(uHat, 0.5 * uAccent) + 0.5 * uDrop;
  // The share of sparks shown: more on the hats, all on a landing.
  float shown = step(h3, 0.25 + 0.75 * lit) * (1.0 - uStop);
  if (shown < 0.5 || copy >= copies) {
    gl_Position = NOWHERE;
    gl_PointSize = 1.0;
    vColor = vec3(0.0);
    return;
  }

  // Across the half-petal, and out from the ring: most on it, the rest
  // a dust between it and the middle (and, in a film, out past it).
  float across = h1;
  float ring = mandalaRing();
  float w = wave(across * 0.5 + 0.25);
  float out_ = h2 * h2;
#ifdef FILM
  float radius = mix(ring + 0.03 * w * (0.5 + uEnergy), mix(0.01, ring * 2.6, h2), step(0.35, h3));
#else
  float radius = mix(ring + 0.03 * w * (0.5 + uEnergy), ring * (0.3 + 0.7 * out_), step(0.6, h3));
#endif
  // On a hat, half of them go out to the petal tips: near the mirror
  // lines, anywhere out to the frame's edge.
  float tip = step(0.5, h1) * smoothstep(0.15, 0.5, uHat);
  radius = mix(radius, 0.35 + 0.7 * h2, tip);
  across = mix(across, across * 0.12, tip);
  float wedge = TAU / n;
  float turn = mandalaTurn(n, mandalaSnares());
  float half_ = float(copy / 2);
  float side = float(copy - (copy / 2) * 2) * 2.0 - 1.0;
  float angle = -turn + half_ * wedge + side * across * 0.5 * wedge;
  vec2 at = MANDALA_CENTRE + radius * vec2(cos(angle), sin(angle));
  gl_Position = placed(at);

  float scale = uRes.y / 1080.0;
  gl_PointSize = max(1.0, (1.0 + 2.0 * h1 * h2 + 1.5 * uHat) * max(scale, 0.5) * 2.0);
  // Hot white cores tinted by the accents, fewer and brighter on the TV.
  vec3 hue = mix(uColorE, uColorF, step(0.5, h2));
  float level = (0.12 + 0.3 * lit + 0.6 * tip) * (0.4 + 0.6 * h1) * (40.0 / (40.0 + sqrt(sparks)));
  vColor = mix(hue, uColorHot, 0.45) * level;
}
