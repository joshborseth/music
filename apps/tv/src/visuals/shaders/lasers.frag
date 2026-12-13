// LASERS (beams): each pixel of a moving head's cone. A soft cone that
// widens and fades away from the lens, a hot core near it, both lit only
// where the haze is (one fbm read; a film adds shafts along the beam).

in highp vec2 vWorld;
in highp vec2 vLocal;
// The cone's half width at the lens and far out, and its length.
in vec3 vShape;
in vec3 vColor;
in float vWhite;
in float vCone;
in vec3 vWall;

void main() {
  float t = clamp(vLocal.x / vShape.z, 0.0, 1.0);
  float halfW = mix(vShape.x, vShape.y, t);
  float x = vLocal.y / halfW;
  float cone = exp(-x * x * 2.2);
  // Light spreads out as the cone widens.
  float fall = 1.0 / (1.0 + 6.0 * t);
  // A landing's cores are thick and run far: white-hot rods, not threads.
  float hot = clamp(vWhite, 0.0, 1.0);
  float core = exp(-x * x * mix(40.0, 12.0, hot)) * exp(-t * mix(5.0, 1.8, hot));
  highp vec2 q = vWorld * 2.6 + vec2(0.05, -0.02) * uTime;
  float haze = fbm(q);
#ifdef FILM
  // Shafts: streaks of thicker smoke running along the beam.
  float shaft = fbm(vec2(x * 1.3 + vShape.y * 40.0, vLocal.x * 0.9 - 0.12 * uTime));
  haze = haze * (0.45 + 1.1 * shaft);
#endif
  // The build's lone last beam: one solid line with a white core.
  if (vWhite > 1.5) {
    core = exp(-x * x * 30.0) * (1.0 - 0.5 * t);
    haze = 0.8;
  }
  float light = cone * fall * (0.15 + 2.2 * haze * haze) * vCone * 2.2 + core * 0.7;
  // Fade in from the lens over a short way, so the lens draws the start.
  light *= smoothstep(0.0, 0.03, vLocal.x);
  // The cone keeps its hue; only the core burns white (more at a landing).
  float coreLight = core * 0.7 * (1.0 + 1.5 * min(vWhite, 1.5)) * smoothstep(0.0, 0.03, vLocal.x);
  vec3 color = vColor * max(light - core * 0.7, 0.0);
  color += mix(vColor, uColorHot * peakOf3(vColor) * 1.6, clamp(0.4 + vWhite, 0.0, 1.0)) * coreLight;
  // Over the video wall the cones thin, so the cover's darks stay dark.
  vec2 wq = abs(vWorld - vWall.xy) / vWall.z;
  color *= mix(1.0, 0.55, step(max(wq.x, wq.y), 1.0)) + 0.45 * hot;
  fragColor = vec4(color, 1.0);
}
