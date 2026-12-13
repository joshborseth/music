// ORRERY (bodies): each point sprite's pixels, by its shape, with hard
// edges a pixel wide, blended over the scene by how much of it there is:
// 0 a planet (a banded sphere lit from the sun, `vDir` toward it, a deep
// night side, a lit limb, and a ring in the deeper shade of its colour),
// 1 a comet's head, 2 a four-point spark, 3 a faceted gem, 4 a kick's
// ring, 5 a snare's cross flare, 6 a round bead. One swatch each, made
// darker or brighter, never paler; only the smallest cores burn hot.

in vec3 vColor;
in vec3 vColor2;
in float vShape;
in vec3 vDir;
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
  // How far faded in (the colour carries it); the hue at full strength.
  float level = max(vColor.r, max(vColor.g, vColor.b));
  if (level < 0.004) discard;
  vec3 hue = vColor / level;
  vec3 color;
  float alpha;
  if (s < 0.5) {
    // The sphere fills most of the sprite; the ring runs round it, tilted.
    float R = 0.6;
    vec2 b = c / R;
    float bd = length(b);
    float inside = smoothstep(1.0, 1.0 - aa / R, bd);
    vec3 n = vec3(b, sqrt(max(1.0 - bd * bd, 0.0)));
    vec3 light = normalize(vDir + vec3(0.0, 0.0, 0.05));
    float lambert = dot(n, light);
    float day = smoothstep(-0.05, 0.15, lambert);
    float bands = step(0.5, fract(b.y * 2.6 + 0.25 * b.x + 0.5));
    float limb = pow(1.0 - n.z, 3.0) * smoothstep(-0.2, 0.3, lambert);
    float lit = 0.5 + 0.5 * day * (0.45 + 0.55 * max(lambert, 0.0));
    vec3 body = hue * lit * (1.0 - 0.3 * bands) + hue * limb * 0.4;
    // A small hot glint where the sun reflects.
    float spec = pow(max(dot(reflect(-light, n), vec3(0.0, 0.0, 1.0)), 0.0), 30.0);
    body += uColorHot * spec * 0.5 * day;
    vec2 rc = vec2(c.x * 0.94 + c.y * 0.34, (c.y * 0.94 - c.x * 0.34) * 3.4);
    float rd = length(rc);
    float ring = smoothstep(0.07 + aa, 0.07, abs(rd - 0.86));
    float back = step(0.0, c.y * 0.94 - c.x * 0.34);
    ring *= 1.0 - inside * back;
    vec3 ringColor = vColor2 / level;
    color = mix(body, ringColor, ring);
    alpha = max(inside, ring);
  } else if (s < 1.5) {
    float core = smoothstep(0.3 + aa, 0.3, d);
    float head = smoothstep(0.8 + aa, 0.8, d);
    color = hue + uColorHot * core * 0.4;
    alpha = head;
  } else if (s < 2.5) {
    float star = max(smoothstep(0.16 + aa, 0.16, abs(c.x)) * smoothstep(1.0, 0.2, abs(c.y)),
      smoothstep(0.16 + aa, 0.16, abs(c.y)) * smoothstep(1.0, 0.2, abs(c.x)));
    float core = smoothstep(0.25 + aa, 0.25, d);
    color = hue + uColorHot * core * 0.5;
    alpha = max(star, core);
  } else if (s < 3.5) {
    float k = abs(c.x) + abs(c.y) * 1.4;
    float gem = smoothstep(0.85 + aa, 0.85, k);
    float facet = c.x > 0.0 ? (c.y > 0.0 ? 1.0 : 0.6) : (c.y > 0.0 ? 0.8 : 0.42);
    float edge = gem - smoothstep(0.7 + aa, 0.7, k);
    color = hue * mix(facet, 1.0, edge);
    alpha = gem;
  } else if (s < 4.5) {
    float ring = smoothstep(0.05 + aa, 0.05, abs(d - 0.9));
    color = hue;
    alpha = ring;
  } else if (s < 5.5) {
    float cross = max(smoothstep(0.035 + aa, 0.035, abs(c.y)) * (1.0 - abs(c.x)),
      smoothstep(0.035 + aa, 0.035, abs(c.x)) * (1.0 - abs(c.y)));
    float core = smoothstep(0.12 + aa, 0.12, d);
    color = hue + uColorHot * core * 0.5;
    alpha = max(cross, core);
  } else {
    color = hue;
    alpha = smoothstep(1.0, 1.0 - 2.0 * aa, d);
  }
  alpha *= min(level, 1.0);
  if (alpha < 0.004) discard;
  fragColor = vec4(min(color, vec3(1.0)), alpha);
}
