// MANDALA (sparks): motes hanging in the dome's air, most in the shaft of
// light under the oculus, seen through the scene's own camera, so the near
// ones are big and slide past the far ones. The hats light a new scatter of
// them; the landing throws them all outward with the tiers. A film throws
// tens of thousands, the TV a few hundred.

out vec3 vColor;

void main() {
  float k = float(gl_VertexID);
  float sparks = float(uVertices);
  highp float sixteenth = floor(uBeats * 4.0);
  float h1 = hash12(vec2(k * 1.37, 3.0 + uSeed * 17.0));
  float h2 = hash12(vec2(k * 2.91 + 5.0, 1.0));
  float h3 = hash12(vec2(k * 0.73 + 9.0, 4.0));
  float flick = hash12(vec2(k * 0.31 + 2.0, sixteenth));
  mandalaSetup();
  vec2 land = mdLand;
  float lit = 0.2 + 0.8 * max(uHat, 0.5 * uAccent) + 0.6 * land.y;
  // A few thousand at most, so they read as motes, not grain.
  float few = step(hash12(vec2(k * 0.17, 7.0)), 1500.0 / sparks);
  float shown = step(flick, 0.2 + 0.8 * lit) * few * (1.0 - uStop);

  // In the shaft mostly, drifting slowly up; the landing throws them out.
  float rr = 0.42 * sqrt(h1) * (1.0 + 1.8 * land.y) + step(0.8, h3) * 0.4;
  float a = h2 * TAU + uSceneTime * 0.08 * (h3 - 0.5);
  float y = mix(-0.7, 0.95, fract(h3 + uSceneTime * 0.015 * (0.5 + h1)));
  vec3 at = vec3(rr * cos(a), y, rr * sin(a));

  vec3 ro, fw, rt, up;
  float focal;
  mandalaCamera(ro, fw, rt, up, focal);
  vec3 dv = at - ro;
  float z = dot(dv, fw);
  if (shown < 0.5 || z < 0.05) {
    gl_Position = NOWHERE;
    gl_PointSize = 1.0;
    vColor = vec3(0.0);
    return;
  }
  vec2 screen = vec2(dot(dv, rt), dot(dv, up)) * focal / z + MANDALA_CENTRE;
  gl_Position = placed(screen);

  float scale = uRes.y / 1080.0;
  gl_PointSize = clamp((1.5 + 2.5 * h1 + 2.0 * uHat) * scale * 0.9 / z, 1.0, 14.0 * max(scale, 0.5));
  vec3 hue = uPalette[int(mod(k, 4.0))];
  vec3 uColorHotN = mix(vec3(max(uColorHot.r, max(uColorHot.g, uColorHot.b))), uColorHot, 0.35);
  float level = (0.2 + 0.5 * lit) * (0.4 + 0.6 * h1) * 0.6;
  vColor = mix(hue, uColorHotN, 0.5) * level;
}
