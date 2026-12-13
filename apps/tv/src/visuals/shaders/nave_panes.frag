// NAVE (the landing's flying glass shards): sculpted beveled crystal
// shards with cover-tinted jewel body, deep lead frame, and specular
// hot catchlight.

in vec2 vPane;
in vec3 vColor;
in float vLight;

void main() {
  // Taper into an angled crystal shard silhouette inside the quad.
  vec2 q = vPane - 0.5;
  float shardDist = max(abs(q.x) * 1.15 + abs(q.y) * 0.32, abs(q.y));
  if (shardDist > 0.5) discard;
  float edge = 0.5 - shardDist;
  float lead = smoothstep(0.0, 0.075, edge);
  float bevel = exp(-edge * 34.0);
  float radial = clamp(1.0 - 1.5 * dot(q, q), 0.0, 1.0);
  float diag = smoothstep(0.45, 0.0, abs(q.x * 0.72 + q.y * 0.68));
  float lum = dot(cover(vPane * 0.9 + 0.05), vec3(0.3, 0.55, 0.15));
  float covMod = mix(0.95, 0.8 + 0.4 * lum, 0.5 * uHasCover);
  vec3 jewel = mix(uColorDeep * 0.45, vColor * (0.7 + 0.2 * radial) * covMod, lead);
  // Lit by multiplying its own swatch, never toward white: a lifted
  // emerald is mint, a lifted cobalt cyan.
  jewel += vColor * 0.3 * (0.28 * diag + 0.85 * bevel);
  // Room for the shared lift on a drop (about half again), as the hall's
  // own glass leaves it: at full light emerald shards went mint.
  jewel *= 0.78 / (1.0 + 0.5 * uDrop);
  fragColor = vec4(jewel, clamp(vLight * smoothstep(0.0, 0.03, edge), 0.0, 1.0));
}
