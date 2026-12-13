// LASERS (lenses): the moving heads' lenses and the truss's chase lights,
// added on top. Comes after lasers.glsl (`with_scene`). A quad each,
// placed in the room and seen through the shot's camera, so near ones are
// big and far ones small: 24 lenses, glowing even when their beam is
// dark, sparking into stars on the hats; then 48 lights along the front
// and middle arches' lower chords with a chase running both ways, a
// sixteenth a step, flaring on the hats. Through a build the chase
// doubles its rate each bar.

out vec2 vQuad;
out vec3 vColor;
out float vStar;

void main() {
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  vec2 c = quadCorner(corner);
  vec2 q = vec2(c.x * 2.0 - 1.0, c.y);
  float rigE = rigEnergy();
  highp float sixteenth = floor(uBeats * 4.0);
  highp vec3 centre;
  float size;
  if (id < FIXTURES) {
    Fixture3D fx = fixture3D(id);
    float sparkle = uHat * step(0.55, hash12(vec2(float(id), sixteenth + uSeed)));
    sparkle = max(sparkle, smoothstep(0.85, 1.0, landing()));
    centre = fx.lens;
    size = 0.03 + 0.05 * sparkle;
    vColor = fx.color * 1.6 * fx.lensLevel * (1.0 + 0.6 * sparkle);
    vStar = sparkle;
  } else {
    int j = id - FIXTURES;
    int row = j / 24;
    int i = j - row * 24;
    highp float x = ((float(i) + 0.5) / 24.0 * 2.0 - 1.0) * (SIDE_X - 0.1);
    float z = row == 0 ? FRONT_ARCH_Z : MID_ARCH_Z;
    centre = vec3(x, TRUSS_Y - 0.08, z + 0.02);
    // The chase: a sixteenth a step, doubling each bar of a build.
    float barsLeft = uCueIn / max(4.0 * uBeatSeconds, 0.5);
    float rate = building() > 0.5 ? exp2(clamp(3.0 - floor(barsLeft), 0.0, 3.0)) : 1.0;
    int stepAt = int(mod(floor(uBeats * 4.0 * rate), 8.0));
    int n = row == 0 ? i : 23 - i;
    float lit = float((n % 8) == stepAt);
    float lit2 = float(((23 - n) % 8) == stepAt);
    float on = max(lit, lit2 * step(0.5, rigE));
    // Each hat flares the step it lands on into a star.
    float hat = smoothstep(0.15, 0.6, uHat);
    size = 0.016 + 0.03 * on * max(hat, 0.5 * building());
    vColor = rigHue(uColorE, false) * 1.4 * (0.08 + on * (0.8 + 4.0 * hat + 0.8 * uCueBuild * building()));
    vColor *= (1.0 - 0.6 * uStop) * (1.0 - 0.5 * slowSong());
    vStar = on * hat;
  }
  Cam3D cam = camera3D();
  highp vec3 s = project3D(cam, centre);
  if (s.z < NEAR_Z + 0.1) {
    gl_Position = NOWHERE;
    vQuad = vec2(0.0);
    return;
  }
  // Seen from 4.5 away a light is its own size; nearer, bigger.
#ifdef FILM
  float persp = clamp(4.5 * cam.focal / s.z, 0.35, 3.0);
#else
  float persp = clamp(4.5 * cam.focal / s.z, 0.35, 1.4);
  // The TV draws no dark lens and no unlit chase light (each is a quad of
  // additive pixels for nearly nothing), and smaller glows.
  if (peakOf3(vColor) < 0.06) {
    gl_Position = NOWHERE;
    vQuad = vec2(0.0);
    return;
  }
  size *= 0.7;
#endif
  vQuad = q * size;
  gl_Position = placed(s.xy + q * size * persp);
}
