// THE VEIL: what the app's window draws over the song's film, which plays on
// a layer of its own under the window (film.rs): nothing but a shade, clear
// where no words are. It darkens the film where the words run, as
// `final.glsl` does for the live scenes (helpers.glsl), but by an even share,
// since it can't see the light it covers. It is drawn only when something in
// the window changes, not with every frame of the film.

uniform float uTop;
uniform float uSubtitles;
uniform float uFullLyrics;

void main() {
  float calm = wordsCalm(vUv, uTop, uSubtitles, uFullLyrics);
  float keep = wordsKeep(vUv, uTop, uSubtitles, uFullLyrics, calm) * (1.0 - 0.34 * calm);
  // A grain under one step of alpha, so the soft edges never band.
  highp float grain = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
  float shade = clamp(1.0 - keep + (float(grain) - 0.5) / 255.0, 0.0, 1.0);
  fragColor = vec4(0.0, 0.0, 0.0, shade);
}
