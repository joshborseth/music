// NAVE (the landing's panes): each pane one flat, deep glass colour, the
// cover only as light and shade in it, edged white-hot.

in vec2 vPane;
in vec3 vColor;
in float vLight;

void main() {
  vec2 e = min(vPane, 1.0 - vPane);
  float edge = exp(-min(e.x, e.y) * 30.0);
  float lum = dot(cover(vPane), vec3(0.3, 0.55, 0.15));
  float core = exp(-min(e.x, e.y) * 90.0);
  vec3 color = vColor * (0.6 + 0.4 * mix(0.75, lum, uHasCover)) * (1.0 - 0.6 * edge) + uColorHot * core * 0.9;
  fragColor = vec4(color, clamp(vLight, 0.0, 1.0));
}
