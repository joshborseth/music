// SKYLINE (lights): crisp volumetric searchlights, cover-colored roof
// beacons & avenue lamps, and the 3D architectural melody sky-ribbon.

in vec2 vQuad;
flat in vec3 vColor;
flat in vec3 vAltColor;
flat in float vKind;
in float vRibZ;

// The brightest a light gets: just under where `final.glsl` starts to
// burn a colour toward white (see `BURN` in `skyline.glsl`).
const float BURN = 1.1;

void main() {
  vec3 color;
  if (vKind > 2.5) {
    // The landing's ring, opening from the middle of the screen past its
    // edges in under a beat, thin and sharp, fading as it goes.
    float t = vAltColor.x;
    float radius = 0.08 + 2.0 * pow(t, 0.6);
    float width = 0.012 + 0.03 * radius;
    float ring = 1.0 - smoothstep(width, width * 1.6, abs(length(vQuad) - radius));
    color = vColor * BURN * ring * (1.0 - smoothstep(0.5, 0.8, t));
  } else if (vKind > 1.5) {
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
    // Shaded round: brightest along a rim off-centre, darker at the edges.
    float round_ = sqrt(max(1.0 - y * y, 0.0));
    float rimLight = exp(-pow((vQuad.y - 0.4) * 5.0, 2.0));
    // One hue, the accent, brightened by multiplying: a white-hot core
    // would turn crimson pink.
    // An opaque glass rod: dark at its edges, lit along a ridge above its
    // middle, with a sharp highlight, so it reads round, not flat.
    // The hue at full strength, then shaded: the glow's strength only
    // scales it, so the shading never flattens against the cap.
    float strength = min(peakOf3(vColor), 1.0);
    vec3 hue = vColor / max(peakOf3(vColor), 1e-4);
    float shade = 0.1 + 0.55 * round_ * round_ + 0.45 * rimLight + 0.25 * core + 0.5 * chev;
    color = hue * strength * shade;
    color *= min(1.0, BURN / max(peakOf3(color), 1e-4));
    // Rounded off where it fades out far away, not cut.
    fragColor = vec4(color, tube * smoothstep(0.0, 0.2, strength));
    return;
  } else if (vKind < 0.5) {
    // Volumetric sky searchlight beam.
    float x = vQuad.y;
    float along = vQuad.x;
    float core = exp(-x * x * 32.0);
    float glow = exp(-x * x * 3.5) * 0.55;
    color = vColor * (1.4 * core + glow) * (1.0 - along) * (1.0 - along);
  } else {
    // Crisp circular lamp / roof beacon glow with tight hot core.
    float r2 = dot(vQuad, vQuad);
    float glow = exp(-r2 * 5.5) * (1.0 - smoothstep(0.7, 1.0, r2));
    float core = exp(-r2 * 42.0);
    color = vColor * (glow + 1.5 * core);
  }
  // Laid over by alpha, not added: the light covers what is behind it in
  // proportion to its strength, so a red light over a blue face stays red
  // instead of adding into pink.
  // Held below the tone curve's burn to white, which would turn a red
  // light pink.
  color *= min(1.0, BURN / max(peakOf3(color), 1e-4));
  float a = clamp(peakOf3(color), 0.0, 1.0);
  fragColor = vec4(color / max(a, 1e-3), a);
}
