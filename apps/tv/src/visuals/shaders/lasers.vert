// LASERS (beams): the moving heads' beams, added over the room. Comes
// after lasers.glsl (`with_scene`), whose `fixture` says where each of
// the 24 aims, how bright, and in what colour. One quad a beam, narrow at
// the lens and wide far out; a beam that is off goes `NOWHERE`.
//
// The quad is placed in the beam's own frame, and the fragment shader
// gets its distance along and across (both exact anywhere in the quad),
// so it can shape the cone itself. Then the camera (`toScreen`).

out highp vec2 vWorld;
out highp vec2 vLocal;
out vec3 vShape;
out vec3 vColor;
out float vWhite;
// How much of the beam's light is in its wide cone, not its core.
out float vCone;
// The video wall's centre and half size (`wallFrame`), for the cones to
// thin over it.
out vec3 vWall;

const float BEAM_LENGTH = 1.7;

void main() {
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  Fixture fx = fixture(id);
  vWall = wallFrame();
  if (fx.level < 0.005) {
    gl_Position = NOWHERE;
    vWorld = vec2(0.0);
    vLocal = vec2(0.0);
    vShape = vec3(1.0);
    vColor = vec3(0.0);
    vWhite = 0.0;
    vCone = 0.0;
    return;
  }
  vec2 dir = vec2(sin(fx.angle), -cos(fx.angle));
  vec2 across = vec2(-dir.y, dir.x);
  vec2 c = quadCorner(corner);
  float w0 = 0.006;
  float w1 = fx.width;
  // The quad's sides are a little wider than the cone, for its glow.
  float along = c.x * BEAM_LENGTH;
  #ifdef FILM
  float halfAt = 0.5 * mix(w0, w1, c.x) * 1.8 + pixels(3.0);
#else
  float halfAt = 0.5 * mix(w0, w1, c.x) * 1.2 + pixels(3.0);
#endif
  vec2 at = fx.lens + dir * (along - 0.01) + across * c.y * halfAt;
  gl_Position = placed(toScreen(at));
  vWorld = at;
  vLocal = vec2(along - 0.01, c.y * halfAt);
  vShape = vec3(w0 * 0.5, w1 * 0.5, BEAM_LENGTH);
  vColor = fx.color * fx.level;
  vWhite = fx.white;
  // Calm: wide soft cones; loud: brighter cores in less of a cone.
  vCone = mix(1.25, 0.7, rigEnergy()) * (1.0 + 0.7 * slowSong()) * (1.0 - (0.65 - 0.4 * slowSong()) * smoothstep(0.3, 0.9, landing())) * (1.0 - 0.3 * building() * smoothstep(0.0, 0.5, uCueBuild));
}
