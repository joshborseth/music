#version 300 es
// A film's lyrics, one letter: the box its solid fits in, in the letter's
// own ems (words_letter.frag walks through it).
precision highp float;

// Where the letter's right, up, and facing axes and its origin are in the
// world, the box, and how far away the camera stands.
uniform mat3 uTurn;
uniform vec3 uMove;
uniform vec4 uBox;
uniform float uDepth;
uniform float uDistance;
uniform float uAspect;
// The camera, in the letter's ems.
uniform vec3 uEye;

out vec3 vAt;

void main() {
  // The box's 36 corners: six faces, two triangles each.
  int face = gl_VertexID / 6;
  int corner = gl_VertexID % 6;
  vec2 uv = vec2(corner == 1 || corner == 2 || corner == 4 ? 1.0 : 0.0,
                 corner == 2 || corner == 4 || corner == 5 ? 1.0 : 0.0);
  float end = float(face & 1);
  vec3 unit = face < 2 ? vec3(uv, end) : face < 4 ? vec3(uv.x, end, uv.y) : vec3(end, uv);
  vec3 low = vec3(uBox.xy, -uDepth - 0.02);
  vec3 high = vec3(uBox.zw, 0.02);
  vAt = mix(low, high, unit);
  vec3 world = uTurn * vAt + uMove;
  float far = uDistance - world.z;
  gl_Position = vec4(world.x / uAspect * uDistance, world.y * uDistance, 0.0, far);
  // Only the faces toward the camera, so each pixel walks in once.
  int axis = face < 2 ? 2 : face < 4 ? 1 : 0;
  bool toward = end > 0.5 ? uEye[axis] > high[axis] : uEye[axis] < low[axis];
  if (!toward) gl_Position = vec4(0.0, 0.0, 2.0, 1.0);
}
