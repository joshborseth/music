// LASERS (lenses): a lens or a truss light. A hot disc in a glow, and on
// the hats a four-pointed star.

in vec2 vQuad;
in vec3 vColor;
in float vStar;

void main() {
  // The hot centre: the cover's hot, or white on a neutral beam.
  float chromaOf = (peakOf3(vColor) - min(vColor.r, min(vColor.g, vColor.b))) / max(peakOf3(vColor), 1e-3);
  vec3 hotC = mix(vec3(peakOf3(uColorHot)), uColorHot, smoothstep(0.1, 0.35, chromaOf));
  float d = length(vQuad);
  float disc = smoothstep(0.0065, 0.0045, d);
  float glow = exp(-d * 120.0) * 0.6 + exp(-d * 30.0) * 0.12;
  vec2 a = abs(vQuad);
  float star = (exp(-a.x * 900.0) * exp(-a.y * 40.0) + exp(-a.y * 900.0) * exp(-a.x * 40.0)) * vStar;
  vec3 color = vColor * (glow + star) + mix(vColor, hotC * max(peakOf3(vColor), 0.3), 0.7) * disc;
  fragColor = vec4(color, 1.0);
}
