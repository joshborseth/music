// LASERS (beams): each pixel of a moving head's cone. A soft cone that
// widens and fades away from the lens, a hot core near it, both lit only
// where the haze is (one fbm read; a film adds shafts along the beam).

in highp vec2 vWorld;
in highp vec2 vLocal;
// The cone's half width on screen at the quad's two ends.
in vec3 vShape;
in highp float vAlong;
in vec3 vColor;
in float vWhite;
in float vCone;
in vec3 vWall;
in highp vec2 vScreen;

void main() {
  float t = clamp(vAlong, 0.0, 1.0);
  float halfW = max(mix(vShape.x, vShape.y, clamp(vLocal.x, 0.0, 1.0)), 1e-4);
  float x = vLocal.y / halfW;
  float cone = exp(-x * x * 2.2);
  // Light spreads out as the cone widens.
  float fall = 1.0 / (1.0 + 4.0 * t);
  // A landing's cores are thick and run far: white-hot rods, not threads.
  float hot = clamp(vWhite, 0.0, 1.0);
  float core = exp(-x * x * mix(40.0, 22.0, hot)) * exp(-t * mix(4.0, 1.5, hot));
  highp vec2 q = vWorld * 1.3 + vec2(0.05, -0.02) * uTime;
  float haze = fbm(q);
#ifdef FILM
  // Shafts: streaks of thicker smoke running along the beam.
  float shaft = fbm(vec2(x * 1.3 + vShape.y * 40.0, vAlong * 4.0 - 0.12 * uTime));
  haze = haze * (0.45 + 1.1 * shaft);
#endif
  // The wide cone stays in its swatch and dimmer; only the core runs hot.
  float light = cone * fall * (0.15 + 2.2 * haze * haze) * vCone * 1.6 + core * 0.7;
  // Fade in from the lens over a short way, so the lens draws the start.
  float start = smoothstep(0.0, 0.012, vAlong);
  light *= start;
  // The cone keeps its hue; only the core burns hot (more at a landing).
  float coreLight = core * 0.7 * (1.0 + 1.5 * hot) * start;
  vec3 color = vColor * max(light - core * 0.7, 0.0);
  // The hot centre: the cover's hot, or white on a neutral beam.
  float chromaOf = (peakOf3(vColor) - min(vColor.r, min(vColor.g, vColor.b))) / max(peakOf3(vColor), 1e-3);
  vec3 hotC = mix(vec3(peakOf3(uColorHot)), uColorHot, smoothstep(0.1, 0.35, chromaOf));
  // The core: the swatch brighter, its very centre hot.
  float centre = exp(-x * x * 160.0);
  color += vColor * 1.8 * coreLight + hotC * peakOf3(vColor) * centre * coreLight * (0.3 + 0.5 * hot);
  // Over the video wall the cones thin, so the cover's darks stay dark.
  vec2 wq = abs(vScreen - vWall.xy) / max(vWall.z, 1e-3);
  float onWall = step(0.0, vWall.z) * step(max(wq.x, wq.y), 1.0);
  color *= mix(1.0, 0.3, onWall) + 0.3 * hot * onWall;
  fragColor = vec4(color, 1.0);
}
