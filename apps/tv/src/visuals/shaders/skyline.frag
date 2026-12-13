// SKYLINE (towers): true 3D shaded architectural glass/steel monoliths
// with crisp box-filtered window grids, specular highlights, and razor-sharp
// `uColorHot` roof-cap stripes. Face brightness stays deep & sculptural so
// adjacent towers never bloom into washed-out pastel slabs.

flat in vec4 vBox;
flat in vec3 vRim;
flat in vec3 vRim2;
flat in vec4 vLight;
flat in vec3 vFogColor;
flat in float vLand;
flat in float vDz;
flat in float vSideSign;
in vec2 vFace;
in float vWz;
in float vWy;
in float vFog;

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
  float neutral = 1.0 - smoothstep(0.03, 0.15, peakOf3(uColorE) - min(uColorE.r, min(uColorE.g, uColorE.b)));
  // A sunlit cover (its anchor a light blue), as `daySky` in `skyline.glsl`.
  float day = smoothstep(0.15, 0.35, uColorA.b - uColorA.r) * smoothstep(0.35, 0.55, peakOf3(uColorA))
    * (1.0 - neutral);

  if (kind < 1.5) {
    // True 3D directional lighting from the moon/sky direction + vertical AO.
    float chart = step(1.5, abs(vSideSign));
    vec3 N = kind < 0.5 ? vec3(0.0, 0.0, -1.0) : vec3(sign(vSideSign), 0.0, 0.0);
    vec3 L = normalize(vec3(0.32, 0.45, -0.83));
    float diff = 0.38 + 0.62 * max(dot(N, L), 0.0);
    float heightFrac = clamp(vFace.y / max(vBox.y, 0.05), 0.0, 1.0);
    float ao = 0.48 + 0.52 * smoothstep(0.0, 0.65, heightFrac);

    // Rich dark brushed steel / obsidian / cover-toned wall (never washed-out pastel!).
    vec3 baseWall = mix(uColorDeep * 0.55 + uColorC * 0.14, uColorDeep * 0.52 + uColorE * 0.16, neutral);
    // Under a day sky the faces are slate steel, the cover's deep tone
    // drained toward its own grey, so the blue is left to the sky and the
    // windows.
    vec3 slate = mix(vec3(dot(uColorC, vec3(0.3, 0.6, 0.1))), uColorC, 0.3) * 0.75;
    baseWall = mix(baseWall, slate, day);
    vec3 wall = baseWall * diff * ao;
    // Crisp metallic sheen near top of sunlit faces.
    wall += uColorD * 0.12 * max(dot(N, L), 0.0) * smoothstep(0.35, 1.0, heightFrac);

    // Crisp recessed architectural window grid.
    vec2 g = vFace * vec2(14.0, 20.0);
    vec2 cell = floor(g);
    vec2 fw = max(fwidth(g), vec2(1e-3));
    float slit = 0.08 * vLight.y;
    float win = windowCover(g.x, fw.x, 0.22 + slit, 0.78 - slit) * windowCover(g.y, fw.y, 0.26 + slit, 0.74 - slit);

    highp float flip = floor(uBeats) * step(0.75, uIntensity);
    float id = hash12(cell + vBox.w * 311.0 + vec2(flip * 7.0, 0.0));
    float lit = step(id, vLight.x);

    // Kick floor-chase wave racing down the canyon.
    float waveD = (vDz - (0.8 + (1.0 - kick) * 9.0)) * 1.5;
    float chase = exp(-waveD * waveD) * smoothstep(0.05, 0.3, kick);
    float hot = max(vLight.y, chase);

    float tint = hash12(cell * 1.31 + 5.0);
    // Windows strictly in cover accents (`uColorA` / `uColorD` / `uColorHot` / `rim`).
    // The chart in the cover's accent; the city behind in its district's
    // colour, chrome and paper white on a monochrome cover.
    // On a monochrome cover only the accent districts keep the accent.
    float isAccent = 1.0 - smoothstep(0.1, 0.3, distance(rim / max(peakOf3(rim), 0.01), uColorA / max(peakOf3(uColorA), 0.01)));
    vec3 chrome = mix(uColorD, uColorHot, 0.4);
    vec3 cityHue = mix(rim, chrome, neutral * 0.85 * (1.0 - isAccent));
    // Lit by multiplying, never mixed toward white: a lit crimson stays
    // crimson, not pink.
    vec3 accent = rim * (1.0 + 0.3 * tint);
    vec3 winHue = mix(tint > 0.6 ? cityHue * 1.2 : cityHue, accent, chart);
    winHue = mix(winHue, chrome, neutral * 0.85 * (1.0 - isAccent));
    // The kick's wave of lit floors in the cover's accent on a monochrome
    // cover, its one burst of colour.
    vec3 hotHue = mix(rim * 1.6, uColorA * 1.6, neutral * step(vLight.y, chase));
    vec3 light = mix(winHue * (0.55 + 0.45 * id), hotHue, hot);
    float on = max(lit * (1.0 - 0.35 * vLight.y), step(id, 0.45 + 0.55 * vLight.y) * hot);

    // Snare flips alternating tower faces' windows & penthouse signs to secondary cover swatch.
    float block = step(0.5, fract(vBox.w * 7.31));
    float flipped = step(0.28, uSnare) * block;
    light = mix(light, vRim2 * 1.3, flipped);
    on = max(on, flipped * step(id, 0.72));

    float far = smoothstep(0.55, 1.0, max(fw.x, fw.y));
    float glowing = mix(win * on, 0.22 * max(max(vLight.x, hot), flipped), far);
    // Every pane near full exposure, raised by multiplying, so a dim
    // cream never reads khaki; then capped so panes stay crisp.
    light *= clamp(0.8 / max(peakOf3(light), 0.01), 1.0, 1.8);
    light *= 0.85 / max(0.85, peakOf3(light));
    // Under a day sky the windows burn less, or their glow washes every
    // face pale and leaves each pane in a dark frame.
    light *= 1.0 - 0.35 * day;
    color = wall + light * glowing;

    // Cover artwork billboard on select tall tower shafts (capped below bloom knee!).
    if (vLight.z > 0.5) {
      float top = vBox.y - 0.05;
      float sideW = vBox.x;
      vec2 uv = vec2(vFace.x / sideW, (vFace.y - (top - sideW * 0.9)) / (sideW * 0.9));
      vec2 inside = min(uv, 1.0 - uv);
      if (min(inside.x, inside.y) > -0.05) {
        vec3 board = cover(clamp(uv, 0.0, 1.0)) * (0.58 + 0.14 * kick);
        color = min(inside.x, inside.y) > 0.0 ? board : rim * 1.2;
      }
    }

    // Strict wall brightness cap (0.68) so faces read rich & architectural.
    color *= 0.68 / max(0.68, peakOf3(color));

    // Razor-sharp `uColorHot` roof-cap stripe & crisp vertical corner trim!
    float toTop = vBox.y - vFace.y;
    float roofCap = 1.0 - smoothstep(0.0, 0.022, toTop);
    float signGlow = exp(-toTop * 70.0);
    // Caps in the cover's third colour when it has one far from the anchor
    // (Triceratops' emerald), white-hot otherwise.
    float third = smoothstep(0.4, 0.7, distance(uColorE / max(peakOf3(uColorE), 0.01), uColorA / max(peakOf3(uColorA), 0.01)))
      * (1.0 - neutral);
    vec3 capColor = mix(rim * 1.8, uColorE * 1.35, third);
    // Snare: every roof's sign flares; hats: every other tower's cap
    // strobes hard on and off.
    float hatOn = step(0.3, uHat) * step(0.5, fract(vBox.w * 13.7));
    // Laid over the face rather than added, so an emerald cap on a crimson
    // face stays emerald instead of mixing to a third hue.
    float corner = min(vFace.x, vBox.x - vFace.x);
    vec3 caps = capColor * (1.05 * roofCap + 0.45 * signGlow)
      + capColor * (roofCap + 2.0 * signGlow) * 1.2 * smoothstep(0.22, 0.6, uSnare)
      + capColor * roofCap * 1.6 * hatOn
      + capColor * 0.42 * exp(-corner * 85.0);
    color = color * (1.0 - clamp(peakOf3(caps), 0.0, 1.0)) + caps;
  } else {
    // 3D Rooftop: dark architectural deck catching moonlight + sharp `uColorHot` parapet edge.
    float edge = min(min(vFace.x, vBox.x - vFace.x), min(vFace.y, vBox.y - vFace.y));
    float border = 1.0 - smoothstep(0.0, 0.018, edge);
    vec3 roofBase = mix(uColorDeep * 0.42 + uColorC * 0.10, uColorDeep * 0.45 + uColorE * 0.14, neutral);
    vec3 capColor = rim * 1.8;
    color = roofBase + capColor * (1.05 * border + 0.25 * exp(-edge * 45.0));
  }

  // The landing's ring: a wall of the cover's lightest colour (`uColorHot`,
  // its own near-white) sweeping out across every tower face from the
  // camera over the beat after it, so it shows on faces of any hue.
  {
    float beat = clamp(uBeatSeconds, 0.25, 1.2);
    float landed = step(0.05, max(uCueLanded, uDrop)) * step(uCueSince, 2.0 * beat);
    float ringAt = 2.5 + uCueSince / beat * 10.0;
    // A low hoop around the camera, as high as a first floor, so with
    // its arc across the road it reads as one ring.
    float band = (1.0 - smoothstep(0.25, 0.35, abs(vWz - ringAt))) * landed * exp(-0.7 * uCueSince / beat)
      * (1.0 - smoothstep(0.9, 1.1, vWy));
    vec3 wall = uColorHot * 1.1 * band;
    color = color * (1.0 - clamp(peakOf3(wall), 0.0, 1.0)) + wall;
  }
  // Distance haze, as `hazeOver` in `skyline.glsl`: a lit window dims in
  // its own hue rather than blending into the blue haze.
  // (Not under a day sky, whose haze is lighter than the windows: there
  // a window kept out of it would sit in a dark ring on a hazed face.)
  float hazeLit = smoothstep(0.03, 0.15, peakOf3(color)) * (1.0 - day);
  // A day sky's haze is thinner, or it washes the near faces out.
  float fog = vFog * (1.0 - 0.55 * day);
  color = mix(mix(color, vFogColor, fog), color * (1.0 - 0.6 * fog), hazeLit);
  // Held below the burn to white (`BURN` in `skyline.glsl`).
  color *= min(1.0, 1.1 / max(peakOf3(color), 1e-4));
  fragColor = vec4(color, 1.0);
}
