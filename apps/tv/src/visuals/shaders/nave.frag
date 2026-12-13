// NAVE (the 3D melody center beam): dual-rail crystal plasma ribbon
// strictly in the cover's accent and hot hues.

in float vAcross;
in float vLight;

void main() {
  float x = vAcross;
  float core = exp(-x * x * 10.0);
  float rail = exp(-pow(abs(abs(x) - 0.60), 2.0) * 26.0);
  float glow = max(1.0 - x * x, 0.0);
  // A solid ribbon laid over the hall: the cover's anchor hue with a thin
  // white-hot core, never added onto the glass (a hue plus white glass is
  // a pastel).
  vec3 tint = uColorA;
  vec3 color = mix(tint * (0.85 + 0.35 * rail), vec3(1.0), smoothstep(0.55, 0.95, core));
  float alpha = clamp(vLight * max(glow * 1.6, rail), 0.0, 1.0);
  fragColor = vec4(color, alpha);
}
