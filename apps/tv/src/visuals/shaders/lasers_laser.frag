// LASERS (lasers): each pixel of a laser beam. A white-hot core a pixel
// and a half across in a halo of its pure hue. A film also lets the haze
// thin and thicken along it.

in float vAcross;
// The core's half width, as a share of the quad's.
in float vCore;
in vec3 vColor;
in highp vec2 vWorld;

void main() {
  float c = vAcross / vCore;
  float core = exp(-c * c);
  float halo = exp(-vAcross * vAcross * 6.0) * 0.2;
  vec3 color = vColor * (core * 0.9 + halo) + vec3(0.6 * core) * dot(vColor, vec3(0.33));
#ifdef FILM
  color *= 0.55 + 0.9 * fbm(vWorld * 3.0 + vec2(0.06, 0.0) * uTime);
#endif
  fragColor = vec4(color, 1.0);
}
