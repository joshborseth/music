// LASERS (lasers): each pixel of a laser beam. A white-hot core a pixel
// and a half across in a halo of its pure hue. A film also lets the haze
// thin and thicken along it.

in float vAcross;
// The core's half width, as a share of the quad's.
in float vCore;
in vec3 vColor;
in highp vec2 vWorld;
in vec3 vWall;
in highp vec2 vScreen;

void main() {
  // A sheet (the melody's curtain): flat colour, faded by its vertices.
  if (vCore < 0.0) {
    vec2 wqs = abs(vScreen - vWall.xy) / max(vWall.z, 1e-3);
    fragColor = vec4(vColor * mix(1.0, 0.25, step(0.0, vWall.z) * step(max(wqs.x, wqs.y), 1.0)), 1.0);
    return;
  }
  // The hot centre: the cover's hot, or white on a neutral beam.
  float chromaOf = (peakOf3(vColor) - min(vColor.r, min(vColor.g, vColor.b))) / max(peakOf3(vColor), 1e-3);
  vec3 hotC = mix(vec3(peakOf3(uColorHot)), uColorHot, smoothstep(0.1, 0.35, chromaOf));
  float c = vAcross / vCore;
  float core = exp(-c * c);
  float halo = exp(-vAcross * vAcross * 6.0) * 0.2;
  // The line in its own hue, brightened by multiplying; only its centre
  // pixel runs hot.
  float centre = exp(-c * c * 4.0);
  vec3 color = vColor * (core * 1.6 + halo) + hotC * peakOf3(vColor) * centre * 0.25;
#ifdef FILM
  color *= 0.55 + 0.9 * fbm(vWorld * 3.0 + vec2(0.06, 0.0) * uTime);
#endif
  // Over the video wall the lasers thin, so the cover reads through.
  vec2 wq = abs(vScreen - vWall.xy) / max(vWall.z, 1e-3);
  color *= mix(1.0, 0.25, step(0.0, vWall.z) * step(max(wq.x, wq.y), 1.0));
  fragColor = vec4(color, 1.0);
}
