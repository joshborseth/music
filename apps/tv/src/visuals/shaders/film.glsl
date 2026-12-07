// THE STAGE FILM: the song's concert stage, rendered in Blender on the
// server and decoded by the TV's video decoder into an external texture
// (film.rs). It takes the place of the scenes and of `final.glsl`: the
// film has its own lights, glow, and vignette, so this only adds the
// shade the app's words need, as `final.glsl` does, and the fade in.
// `FILM_SAMPLER` is `samplerExternalOES` on the TV and `sampler2D` in the
// lab.

uniform FILM_SAMPLER uFilm;
// The texture's own transform (SurfaceTexture.getTransformMatrix): it
// flips and crops the decoder's picture.
uniform mat4 uFilmTransform;
uniform float uKeep;
uniform float uSide;
uniform float uCentre;
uniform vec2 uPool;

void main() {
  highp vec2 uv = (uFilmTransform * vec4(vUv, 0.0, 1.0)).xy;
  vec3 color = texture(uFilm, uv).rgb;

  // Where the lyrics run, bright light past a dim knee is held down, so a
  // beam crossing the words fades to a glimmer (`final.glsl` does more,
  // with the glow it has; the film's light is broad).
  if (uSide > 0.0) {
    float calm = uSide * wordsZone(vUv);
    float lit = max(color.r, max(color.g, color.b));
    float over = max(lit - 0.1, 0.0);
    color *= (lit - over + over / (1.0 + 8.0 * calm * over)) / max(lit, 1e-4);
  }

  float keep = uKeep;
  if (uSide > 0.0) keep *= 1.0 - uSide * sideShade(vUv.x);
  if (uCentre > 0.0) keep *= 1.0 - uCentre * 0.50 * max(0.0, 1.0 - length((vUv - 0.5) * uPool));
  fragColor = vec4(color * keep, 1.0);
}
