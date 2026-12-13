// A particle's light: a soft round dot, brightest in its middle; a near
// one (`vSoft`) a flatter disc with a faint rim, as a light out of focus.
// Comes after common.glsl only (there is no `vUv` to read).

precision mediump float;

in vec3 vLight;
in float vSoft;
out vec4 fragColor;

void main() {
  vec2 d = gl_PointCoord * 2.0 - 1.0;
  float r2 = dot(d, d);
  float fall = max(1.0 - r2, 0.0);
  float dot_ = fall * fall;
  float disc = smoothstep(1.0, 0.8, r2) * (0.7 + 0.5 * smoothstep(0.4, 0.95, r2));
  fragColor = vec4(vLight * mix(dot_, disc, vSoft), 0.0);
}
