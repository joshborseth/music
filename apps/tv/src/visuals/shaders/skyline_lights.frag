// SKYLINE (lights): crisp volumetric searchlights, cover-colored roof
// beacons & avenue lamps, and the 3D architectural melody sky-ribbon.

in vec2 vQuad;
flat in vec3 vColor;
flat in vec3 vAltColor;
flat in float vKind;
in float vRibZ;

void main() {
  vec3 color;
  if (vKind > 1.5) {
    // 3D Architectural Melody Ribbon: crisp dual rails (`vAltColor` in uColorD/Hot),
    // clean center spine, and forward-racing beat chevrons over a translucent
    // `uColorA`/`uColorC` deck (balanced so additive overlap never smears white!).
    // A neon tube with a hard edge: the accent glass, a white-hot core,
    // and beats running along it toward the camera.
    float y = abs(vQuad.y);
    float tube = 1.0 - smoothstep(0.78, 0.9, y);
    float core = 1.0 - smoothstep(0.15, 0.38, y);
    // Beads a beat apart riding the tube toward the camera.
    float chevPhase = fract(vRibZ * 0.9 - float(uBeats));
    float chev = smoothstep(0.8, 0.95, chevPhase) * (1.0 - smoothstep(0.95, 1.0, chevPhase)) * tube;
    color = vColor * tube * 0.8 + vAltColor * (core * 0.7 + chev * 0.6);
  } else if (vKind < 0.5) {
    // Volumetric sky searchlight beam.
    float x = vQuad.y;
    float along = vQuad.x;
    float core = exp(-x * x * 32.0);
    float glow = exp(-x * x * 3.5) * 0.55;
    color = (vColor * (core + glow) + uColorHot * core * 0.28 * dot(vColor, vec3(0.33)))
      * (1.0 - along) * (1.0 - along);
  } else {
    // Crisp circular lamp / roof beacon glow with tight hot core.
    float r2 = dot(vQuad, vQuad);
    float glow = exp(-r2 * 5.5) * (1.0 - smoothstep(0.7, 1.0, r2));
    float core = exp(-r2 * 42.0);
    color = vColor * glow + uColorHot * core * min(dot(vColor, vec3(0.45)), 1.2);
  }
  fragColor = vec4(color, 1.0);
}
