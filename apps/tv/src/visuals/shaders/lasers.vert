// LASERS (beams): the moving heads' beams, added over the room. Comes
// after lasers.glsl (`with_scene`), whose `fixture3D` says where each of
// the 24 hangs and aims in the rig, how bright, and in what colour, and
// whose `camera3D` is the shot. One quad a beam: the beam is a segment in
// the room from the lens out along its aim, cut at the camera's near
// plane and projected; its width at each end is the cone's width there,
// seen at that end's distance, so beams swell as they come at the camera
// and thin into the back of the room. A beam that is off goes `NOWHERE`.

out highp vec2 vWorld;
out highp vec2 vLocal;
out vec3 vShape;
// How far along the beam, 0 at the lens to 1 at its far end.
out highp float vAlong;
out vec3 vColor;
out float vWhite;
// How much of the beam's light is in its wide cone, not its core.
out float vCone;
// The video wall on screen (centre, half size), for the cones to thin
// over it, and this vertex's place on screen.
out vec3 vWall;
out highp vec2 vScreen;

const float BEAM_LENGTH = 5.2;

void hide() {
  gl_Position = NOWHERE;
  vWorld = vec2(0.0);
  vLocal = vec2(0.0);
  vShape = vec3(1.0);
  vAlong = 0.0;
  vColor = vec3(0.0);
  vWhite = 0.0;
  vCone = 0.0;
  vWall = vec3(0.0, 0.0, -1.0);
  vScreen = vec2(0.0);
}

void main() {
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  Fixture3D fx = fixture3D(id);
  if (fx.level < 0.005) {
    hide();
    return;
  }
  Cam3D cam = camera3D();
  highp vec3 a = fx.lens;
  highp vec3 b = fx.lens + fx.aimDir * BEAM_LENGTH;
  // A beam aimed into the back of the stage stops at the wall.
  if (b.z < WALL_Z) b = a + (b - a) * (WALL_Z - a.z) / min(b.z - a.z, -1e-4);
  // Cut at the near plane, keeping how far along the beam each end is.
  highp float az = dot(a - cam.pos, cam.fwd);
  highp float bz = dot(b - cam.pos, cam.fwd);
  if (az < NEAR_Z && bz < NEAR_Z) {
    hide();
    return;
  }
  highp float ta = 0.0;
  highp float tb = 1.0;
  if (az < NEAR_Z) ta = (NEAR_Z - az) / max(bz - az, 1e-5);
  if (bz < NEAR_Z) tb = (NEAR_Z - az) / min(bz - az, -1e-5);
  highp vec3 pa = project3D(cam, mix(a, b, ta));
  highp vec3 pb = project3D(cam, mix(a, b, tb));

  // The cone's half width in the room at each end, then on screen.
  float w0 = 0.012;
  float w1 = fx.width * 2.4;
  float ha = 0.5 * mix(w0, w1, ta) * cam.focal / max(pa.z, NEAR_Z);
  float hb = 0.5 * mix(w0, w1, tb) * cam.focal / max(pb.z, NEAR_Z);
#ifdef FILM
  ha = min(ha, 0.45);
  hb = min(hb, 0.45);
#else
  // The TV's cones stay narrow: a cone at the camera would fill the screen
  // with additive light at every pixel.
  ha = min(ha, 0.22);
  hb = min(hb, 0.22);
#endif

  vec2 c = quadCorner(corner);
  highp vec2 sa = pa.xy;
  highp vec2 sb = pb.xy;
  highp vec2 d = sb - sa;
  highp float len = length(d);
  // A beam end-on to the camera: a short stub, its glow drawn round it.
  highp vec2 dir = len > 1e-4 ? d / len : vec2(0.0, -1.0);
  highp vec2 across = vec2(-dir.y, dir.x);
#ifdef FILM
  float margin = 1.8;
#else
  float margin = 1.0;
#endif
  float halfEnd = mix(ha, hb, c.x);
  float halfAt = halfEnd * margin + pixels(3.0);
  // Let the lens end start a little behind the lens, so the glow is round.
  highp vec2 at = mix(sa, sb, c.x) - dir * (1.0 - c.x) * pixels(2.0) + across * c.y * halfAt;
  gl_Position = placed(at);
  // Along the quad (0 to 1) and across it in screen units, against the
  // cone's half width at each end.
  highp float tAlong = mix(ta, tb, c.x);
  vLocal = vec2(c.x, c.y * halfAt);
  vAlong = tAlong;
  vShape = vec3(ha, hb, 1.0);
  highp vec3 wp = mix(a, b, tAlong);
  vWorld = vec2(wp.x + 0.6 * wp.z, wp.y);
  vScreen = at;
  // A cone right at the camera spreads its light over the screen: dimmer.
  float near = clamp(0.11 / max(max(ha, hb), 1e-3), 0.2, 1.0);
  vColor = fx.color * fx.level * near;
  vWhite = fx.white;

  vec4 cfg = stageConfig();
  highp vec3 wc = project3D(cam, vec3(cfg.xy, WALL_Z));
  vWall = wc.z > NEAR_Z ? vec3(wc.xy, cfg.z * cam.focal / wc.z) : vec3(0.0, 0.0, -1.0);

  // Calm: wide soft cones; loud: brighter cores in less of a cone.
  vCone = mix(1.25, 0.7, rigEnergy()) * (1.0 + 0.7 * slowSong()) * (1.0 - (0.65 - 0.4 * slowSong()) * smoothstep(0.3, 0.9, landing())) * (1.0 - 0.3 * building() * smoothstep(0.0, 0.5, uCueBuild));
}
