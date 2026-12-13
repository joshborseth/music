// SKYLINE (lights): a searchlight's beam, brightest at its middle and at
// the roof, fading up into the sky; a beacon's round glow with a hot
// core; or a piece of the melody's ribbon.

in vec2 vQuad;
flat in vec3 vColor;
flat in float vKind;

void main() {
  vec3 color;
  if (vKind > 1.5) {
    // The melody's ribbon: a neon tube, hard-edged, its colour round a
    // white-hot core.
    float x = abs(vQuad.y);
    float tube = 1.0 - smoothstep(0.7, 0.85, x);
    float core = 1.0 - smoothstep(0.2, 0.35, x);
    color = vColor * tube * 1.3 + uColorHot * core * 0.8;
  } else if (vKind < 0.5) {
    float x = vQuad.y;
    float along = vQuad.x;
    float core = exp(-x * x * 30.0);
    float glow = exp(-x * x * 3.0) * 0.6;
    color = (vColor * (core + glow) + uColorHot * core * 0.3 * dot(vColor, vec3(0.33)))
      * (1.0 - along) * (1.0 - along);
  } else {
    float r2 = dot(vQuad, vQuad);
    float glow = exp(-r2 * 5.0) * (1.0 - smoothstep(0.7, 1.0, r2));
    float core = exp(-r2 * 40.0);
    color = vColor * glow + uColorHot * core * min(dot(vColor, vec3(0.5)), 1.5);
  }
  fragColor = vec4(color, 1.0);
}
