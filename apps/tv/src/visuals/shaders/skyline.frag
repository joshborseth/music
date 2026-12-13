// SKYLINE (towers): each pixel of a tower's face. A grid of windows, some
// lit warm, some dark, box-filtered to the pixel so far or edge-on grids
// soften to their average instead of shimmering; the roof's edge and the
// corners glow in the district's hue. On each kick a band of hot windows
// runs up every tower; on each snare a checker of window blocks flips to
// the second hue. Some tall towers carry the cover on a billboard. Then
// the haze.

flat in vec4 vBox;
flat in vec3 vRim;
flat in vec3 vRim2;
flat in vec4 vLight;
flat in vec3 vFogColor;
flat in float vLand;
flat in float vDz;
in vec2 vFace;
in float vFog;

// How much of a pixel `width` wide around `x` falls in the lit part
// (`a` to `b` of each unit) of a repeating window: the exact box filter.
float windowCover(float x, float width, float a, float b) {
  float lo = x - 0.5 * width;
  float hi = x + 0.5 * width;
  float upper = floor(hi) * (b - a) + clamp(fract(hi), a, b) - a;
  float lower = floor(lo) * (b - a) + clamp(fract(lo), a, b) - a;
  return clamp((upper - lower) / max(width, 1e-4), 0.0, 1.0);
}

void main() {
  float kind = vBox.z;
  vec3 rim = vRim;
  vec3 color;
  float kick = max(uHit, uKick * (0.45 + 0.55 * uIntensity));
  if (kind < 1.5) {
    // The walls: the deep tint, the side a little darker.
    float shade = kind < 0.5 ? 1.0 : 0.55;
    vec3 wall = (uColorDeep * 0.55 + rim * 0.05) * shade;
    vec2 g = vFace * vec2(15.0, 19.0);
    vec2 cell = floor(g);
    vec2 fw = max(fwidth(g), vec2(1e-3));
    // A burning tower's windows shrink to slits of light, so close up it
    // is still mostly dark wall.
    float slit = 0.12 * vLight.y;
    float win = windowCover(g.x, fw.x, 0.2 + slit, 0.8 - slit) * windowCover(g.y, fw.y, 0.24 + slit, 0.78 - slit);
    // In busy music the lit windows change on every beat.
    highp float flip = floor(uBeats) * step(0.75, uIntensity);
    float id = hash12(cell + vBox.w * 311.0 + vec2(flip * 7.0, 0.0));
    float lit = step(id, vLight.x);
    // The kick: a wave of lit floors running away down the avenue, every
    // window of the towers it reaches burning as it passes.
    float waveD = (vDz - (0.8 + (1.0 - kick) * 9.0)) * 1.6;
    float chase = exp(-waveD * waveD) * smoothstep(0.05, 0.3, kick);
    float hot = max(vLight.y, chase);
    float tint = hash12(cell * 1.31 + 5.0);
    vec3 warm = mix(uColorHot, mixVivid(uColorHot, uColorA, 0.75), tint);
    warm = tint > 0.7 ? mixVivid(rim, uColorHot, 0.25) * 1.2 : warm;
    warm = saturate3(warm, 1.5);
    // Hot windows burn in the district's hue, white only at the core.
    vec3 burn = mix(saturate3(rim, 2.0) * 1.1, uColorHot * 1.3, 0.25 * step(0.8, tint));
    vec3 light = mix(warm * (0.45 + 0.5 * id), burn, hot);
    // A burning tower keeps half its windows dark, so it reads as hot
    // cores on a deep wall rather than a pale sheet.
    float on = max(lit * (1.0 - 0.6 * vLight.y), step(id, 0.4) * hot);
    // Close up a lit grid would flood the glow: windows peak at full
    // colour, never past it, and a burning tower's at three quarters.
    light *= (1.0 - 0.25 * vLight.y) / max(1.0, peakOf3(light));
    // The snare: half the towers turn to the second hue, whole faces.
    float block = step(0.5, fract(vBox.w * 7.31));
    float flipped = step(0.3, uSnare) * block;
    light = mix(light, vRim2 * 1.5, flipped);
    on = max(on, flipped * step(id, 0.8));
    wall = mix(wall, saturate3(vRim2, 1.5) * 0.3, flipped);
    rim = mix(rim, vRim2 * 1.3, flipped);
    // Smaller than a pixel: the cells' lit share, held low and in the hue,
    // so a wall seen edge-on in a dive stays deep, not a pastel sheet.
    float far = smoothstep(0.5, 1.0, max(fw.x, fw.y));
    light = mix(light, saturate3(light, 1.5), far);
    float glowing = mix(win * on, 0.2 * max(max(vLight.x, hot), flipped), far);
    color = wall * (1.0 - 0.5 * vLight.y) + light * glowing;
    // A billboard of the cover high on the face, framed in the rim.
    if (vLight.z > 0.5) {
      float top = vBox.y - 0.06;
      float side = vBox.x;
      vec2 uv = vec2(vFace.x / side, (vFace.y - (top - side * 0.9)) / (side * 0.9));
      vec2 inside = min(uv, 1.0 - uv);
      if (min(inside.x, inside.y) > -0.06) {
        vec3 board = saturate3(cover(clamp(uv, 0.0, 1.0)), 1.5) * (1.2 + 0.6 * kick);
        color = min(inside.x, inside.y) > 0.0 ? board : rim * 1.6;
      }
    }
    // Never chalky: faces at most full colour, pushed back toward their
    // hue; only the edges go white.
    // In a landing's dive, and close up, where the towers fill the screen, the
    // faces are held down so the glow doesn't flood them into slabs.
    color *= 0.8 / max(0.8, peakOf3(color));
    float dist = 1.0 / gl_FragCoord.w;
    color = saturate3(color, 1.25) * (1.0 - 0.45 * vLand) * (kind < 0.5 ? 1.0 : 0.65)
      * mix(0.5, 1.0, smoothstep(0.4, 2.5, dist));
    // The roof's edge and the corners in the district's hue.
    float toTop = vBox.y - vFace.y;
    // On the snare every roof's sign flashes white-hot.
    float sign_ = exp(-toTop * 60.0);
    color += rim * (1.6 * sign_ + 0.4 * exp(-toTop * 8.0))
      + mix(rim, uColorHot, 0.6) * sign_ * 3.0 * smoothstep(0.2, 0.6, uSnare);
    float corner = min(vFace.x, vBox.x - vFace.x);
    color += rim * 0.5 * exp(-corner * 70.0);
  } else {
    // The roof: dark, its edge lit.
    float edge = min(min(vFace.x, vBox.x - vFace.x), min(vFace.y, vBox.y - vFace.y));
    color = uColorDeep * 0.4 + rim * (0.12 + 1.8 * exp(-edge * 50.0));
  }
  color = mix(color, vFogColor, vFog);
  fragColor = vec4(color, 1.0);
}
