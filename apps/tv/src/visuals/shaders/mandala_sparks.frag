// MANDALA (sparks): each point a round hot dot. No reads.

in vec3 vColor;

void main() {
  vec2 c = gl_PointCoord * 2.0 - 1.0;
  float d2 = dot(c, c);
  if (d2 > 1.0) discard;
  fragColor = vec4(vColor * (1.0 - d2), 1.0);
}
