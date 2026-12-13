// LASERS (lenses): the moving heads' lenses and the truss's chase lights,
// added on top. Comes after lasers.glsl (`with_scene`). A quad each: 24
// lenses, glowing even when their beam is dark, sparking into stars on
// the hats; then 48 lights along the truss's lower chord with a chase
// running both ways, a sixteenth a step, flaring on the hats. Through a
// build the chase doubles its rate each bar.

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
  vec2 centre;
  float size;
  if (id < FIXTURES) {
    Fixture fx = fixture(id);
    float sparkle = uHat * step(0.55, hash12(vec2(float(id), sixteenth + uSeed)));
    sparkle = max(sparkle, smoothstep(0.85, 1.0, landing()));
    centre = fx.lens;
    size = 0.03 + 0.05 * sparkle;
    vColor = mix(fx.color, uColorHot, 0.55) * fx.lensLevel * (1.0 + 0.6 * sparkle);
    vStar = sparkle;
  } else {
    int j = id - FIXTURES;
    highp float x = ((float(j) + 0.5) / 48.0 * 2.0 - 1.0) * (rigHalf() + 0.03);
    centre = vec2(x, TRUSS_Y - 0.021);
    // The chase: a sixteenth a step, doubling each bar of a build.
    float barsLeft = uCueIn / max(4.0 * uBeatSeconds, 0.5);
    float rate = building() > 0.5 ? exp2(clamp(3.0 - floor(barsLeft), 0.0, 3.0)) : 1.0;
    int stepAt = int(mod(floor(uBeats * 4.0 * rate), 8.0));
    float lit = float((j % 8) == stepAt);
    float lit2 = float(((47 - j) % 8) == stepAt);
    float on = max(lit, lit2 * step(0.5, rigE));
    // Each hat flares the step it lands on into a star.
    float hat = smoothstep(0.15, 0.6, uHat);
    size = 0.014 + 0.016 * on * max(hat, 0.5 * building());
    vColor = mix(uColorE, uColorHot, 0.35) * (0.08 + on * (0.5 + 2.4 * hat + 0.8 * uCueBuild * building()));
    vColor *= (1.0 - 0.6 * uStop) * (1.0 - blackout()) * (1.0 - 0.5 * slowSong());
    vStar = on * hat;
  }
  vQuad = q * size;
  gl_Position = placed(toScreen(centre) + q * size);
}
