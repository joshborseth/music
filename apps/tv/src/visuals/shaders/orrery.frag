// ORRERY (bodies): each point sprite's pixels, by its shape, all with hard
// edges a pixel wide: 0 a planet (a banded sphere lit from the sun, `vDir`
// toward it, a dark night side, a lit limb, and a ring in the second
// color), 1 a comet's head (a white core in a rim of its color), 2 a
// four-point spark, 3 a faceted gem, 4 a kick's burst ring, 5 a snare's
// cross flare, 6 a disc of a comet's tail. No reads.

in vec3 vColor;
in vec3 vColor2;
in float vShape;
in vec2 vDir;
in float vSize;

void main() {
  vec2 c = gl_PointCoord * 2.0 - 1.0;
  c.y = -c.y;
  float d2 = dot(c, c);
  if (d2 > 1.0) discard;
  float d = sqrt(d2);
  // A pixel, in sprite units.
  float aa = 2.0 / max(vSize, 1.0);
  float s = vShape;
  float level = max(vColor.r, max(vColor.g, vColor.b));
  vec3 color;
  if (s < 0.5) {
    // The sphere fills most of the sprite; the ring runs round it, tilted.
    float R = 0.58;
    vec2 b = c / R;
    float bd = length(b);
    float inside = smoothstep(1.0, 1.0 - aa / R, bd);
    vec3 n = vec3(b, sqrt(max(1.0 - bd * bd, 0.0)));
    vec3 light = normalize(vec3(vDir, 0.35));
    float lambert = dot(n, light);
    // A crisp terminator, a dark night side, and the limb lit where the
    // sun's light grazes it.
    float day = smoothstep(-0.05, 0.12, lambert);
    float bands = step(0.5, fract(b.y * 2.6 + 0.25 * b.x + 0.5));
    vec3 surface = mix(vColor, mix(vColor, vColor2, 0.55), bands * 0.8);
    float limb = pow(1.0 - n.z, 3.0) * smoothstep(-0.2, 0.3, lambert);
    vec3 body = surface * (0.06 + 0.94 * day * (0.45 + 0.55 * lambert)) + vec3(level) * limb * 0.8;
    vec2 rc = vec2(c.x * 0.94 + c.y * 0.34, (c.y * 0.94 - c.x * 0.34) * 3.4);
    float rd = length(rc);
    float ring = smoothstep(0.065 + aa, 0.065, abs(rd - 0.84));
    // The ring's far half passes behind the planet.
    float back = step(0.0, c.y * 0.94 - c.x * 0.34);
    ring *= 1.0 - inside * back;
    color = mix(vec3(0.0), body, inside) * (1.0 - ring) + vColor2 * ring * (0.5 + 0.5 * level);
  } else if (s < 1.5) {
    float core = smoothstep(0.42 + aa, 0.42, d);
    float rim = smoothstep(0.75 + aa, 0.75, d) - core;
    color = vec3(level) * core * 1.2 + vColor * rim;
  } else if (s < 2.5) {
    float star = max(smoothstep(0.16 + aa, 0.16, abs(c.x)) * smoothstep(1.0, 0.2, abs(c.y)),
      smoothstep(0.16 + aa, 0.16, abs(c.y)) * smoothstep(1.0, 0.2, abs(c.x)));
    float core = smoothstep(0.35 + aa, 0.35, d);
    color = vColor * max(star, core) + vec3(level) * core * 0.6;
  } else if (s < 3.5) {
    float k = abs(c.x) + abs(c.y) * 1.4;
    float gem = smoothstep(0.85 + aa, 0.85, k);
    float facet = c.x > 0.0 ? (c.y > 0.0 ? 1.0 : 0.55) : (c.y > 0.0 ? 0.75 : 0.35);
    float edge = gem - smoothstep(0.72 + aa, 0.72, k);
    color = vColor * gem * facet + vec3(level) * edge * 0.7;
  } else if (s < 4.5) {
    float ring = smoothstep(0.05 + aa, 0.05, abs(d - 0.9));
    color = vColor * ring;
  } else if (s < 5.5) {
    float cross = smoothstep(0.03 + aa, 0.03, abs(c.y)) * (1.0 - abs(c.x))
      + smoothstep(0.03 + aa, 0.03, abs(c.x)) * (1.0 - abs(c.y));
    float core = smoothstep(0.2 + aa, 0.2, d);
    color = vColor * (cross + core) + vec3(level) * core;
  } else {
    color = vColor * smoothstep(1.0, 1.0 - 2.0 * aa, d);
  }
  fragColor = vec4(color, 1.0);
}
