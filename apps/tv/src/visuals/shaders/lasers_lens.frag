// LASERS (lenses): a lens or a truss light. A hot disc in a glow, and on
// the hats a four-pointed star.

in vec2 vQuad;
in vec3 vColor;
in float vStar;

void main() {
  float d = length(vQuad);
  float disc = smoothstep(0.0065, 0.0045, d);
  float glow = exp(-d * 120.0) * 0.6 + exp(-d * 30.0) * 0.12;
  vec2 a = abs(vQuad);
  float star = (exp(-a.x * 900.0) * exp(-a.y * 40.0) + exp(-a.y * 900.0) * exp(-a.x * 40.0)) * vStar;
  vec3 color = vColor * (glow + star) + mix(vColor, uColorHot, 0.7) * disc;
  fragColor = vec4(color, 1.0);
}
