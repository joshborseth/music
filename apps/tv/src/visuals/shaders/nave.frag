// NAVE (the melody): the line's light, a glowing core in the accent
// colour.

in float vAcross;
in float vLight;

void main() {
  float x = vAcross;
  float core = exp(-x * x * 9.0);
  float glow = 1.0 - x * x;
  vec3 color = uColorE * (0.5 * glow + 1.2 * core) + mix(uColorE, uColorHot, 0.5) * core * core * 0.8;
  fragColor = vec4(color * vLight, 1.0);
}
