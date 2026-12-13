// THE SONG'S FILM: the TV's own visuals rendered ahead on the server
// (`visuals/offline/`), decoded by the TV's video decoder into an external
// texture (film.rs). It takes the place of the scenes, `final.glsl`, and
// `present.glsl`, drawn straight onto the screen at its size: the film
// has its glow, grade, vignette, and grain in it already (rendered bare,
// with no fade and no shade for the words), so this pass only reads it
// once a pixel, adds the words' shade as `final.glsl` does (helpers.glsl),
// the fade in, and the fine grain against banding. Over the live scenes,
// it covers them by `uMix` (blended, while one gives way to the other).
// `FILM_SAMPLER` is `samplerExternalOES` on the TV (gpu.rs adds the
// extension) and `sampler2D` in the lab.

uniform FILM_SAMPLER uFilm;
// The texture's own transform (SurfaceTexture.getTransformMatrix): it
// flips and crops the decoder's picture. highp: it makes the texture
// coordinate, and a 1080p picture needs more than mediump's steps.
uniform highp mat4 uFilmTransform;
uniform float uMix;
// How much light shows at all: the visuals' fade in.
uniform float uKeep;
uniform float uSide;
uniform float uCentre;
uniform vec2 uPool;

void main() {
  highp vec2 uv = (uFilmTransform * vec4(vUv, 0.0, 1.0)).xy;
  vec3 color = texture(uFilm, uv).rgb;

  // Where the words are, the light they can't stand over is held down, as
  // `final.glsl` holds it (without its glow to tell a thin line from
  // broad light, which the film doesn't carry).
  float calm = 0.0;
  if (uSide > 0.0) {
    calm = uSide * max(wordsZone(vUv), 0.5 * songZone(vUv));
    color = holdForWords(color, calm);
  }
  color *= uKeep * wordsKeep(vUv, uSide, uCentre, uPool, calm);

  // The grain `present.glsl` adds, so the shaded darks never band.
  highp float grain = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
  fragColor = vec4(color + (float(grain) - 0.5) * 0.012, uMix);
}
