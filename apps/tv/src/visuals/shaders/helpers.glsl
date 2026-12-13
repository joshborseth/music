// Helpers every shader may use. In fragment shaders they come after
// fragment.glsl, so a plain `float` here is mediump there: arguments that
// may hold a clock or a texture coordinate are marked highp.

mat2 rot(highp float a) {
  float c = cos(a), s = sin(a);
  return mat2(c, s, -s, c);
}

highp float hash12(highp vec2 p) {
  highp vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}

// Smooth value noise from the noise texture: cheap on a TV's GPU.
float noise(highp vec2 x) {
  highp vec2 i = floor(x);
  highp vec2 f = fract(x);
  f = f * f * (3.0 - 2.0 * f);
  return textureLod(uNoise, (i + f + 0.5) / 256.0, 0.0).r;
}

float noise3(highp vec3 x) {
  highp vec3 i = floor(x);
  highp vec3 f = fract(x);
  f = f * f * (3.0 - 2.0 * f);
  highp vec2 uv = (i.xy + vec2(37.0, 17.0) * i.z) + f.xy;
  vec2 rg = textureLod(uNoise, (uv + 0.5) / 256.0, 0.0).rg;
  return mix(rg.r, rg.g, f.z);
}

// Fractal noise, 0 to 1: four octaves of smooth noise, each about twice
// as fine as the last and turned, read in one go from `uFbm`. It repeats
// every 8 units.
float fbm(highp vec2 p) {
  return textureLod(uFbm, p / 8.0, 0.0).r;
}

// Two fractal noises at once, each 0 to 1: `fbm` and the same noise
// turned a quarter and moved (`uFbm`'s alpha), so they don't follow each
// other, and a point moving one way moves the second noise another.
vec2 fbm2(highp vec2 p) {
  return textureLod(uFbm, p / 8.0, 0.0).ra;
}

// How fast `fbm` rises across and up at `p`, per unit.
vec2 fbmSlope(highp vec2 p) {
  return (textureLod(uFbm, p / 8.0, 0.0).gb - 0.5) * 8.0;
}

float peakOf3(vec3 c) {
  return max(c.r, max(c.g, c.b));
}

// `a` to `b` as `f` goes 0 to 1, keeping the light of the two: a plain mix
// of two hues dims and greys in the middle; this lifts it back to the
// brightness the ends have, so the middle stays a color.
vec3 mixVivid(vec3 a, vec3 b, float f) {
  vec3 c = mix(a, b, f);
  return c * (mix(peakOf3(a), peakOf3(b), f) / max(peakOf3(c), 1e-3));
}

// The cover's colors, swinging as t goes 0 to 1 and on: the anchor, the
// second color a little deep, the anchor deeper, an accent a little deep,
// and back, easing in and out of each. Mostly the anchor, so a scene
// stays its own color; only the pair it is between is mixed.
vec3 palette(highp float t) {
  float s = fract(t) * 4.0;
  float f = fract(s);
  f = f * f * (3.0 - 2.0 * f);
  vec3 second = uColorD * 0.85;
  vec3 accent = uColorE * 0.85;
  vec3 from = s < 1.0 ? uColorA : (s < 2.0 ? second : (s < 3.0 ? uColorB : accent));
  vec3 to = s < 1.0 ? second : (s < 2.0 ? uColorB : (s < 3.0 ? accent : uColorA));
  return mixVivid(from, to, f);
}

// THE WHOLE PALETTE as a gradient, t 0 to 1 and on: the anchor, then the
// other three in order round the color wheel, and back, so neighbors mix
// and it never greys through an opposite. `uPalShift` drifts it with the
// music; use `pal(t)` for anything that should span every color (bands,
// rings, particles by index), `palette(t)` to stay near the anchor.
vec3 pal(highp float t) {
  highp float s = fract(t + uPalShift) * 4.0;
  int i = int(s);
  float f = fract(s);
  f = f * f * (3.0 - 2.0 * f);
  return mixVivid(uPalette[i], uPalette[(i + 1) & 3], f);
}

// `c` turned `turns` round the color wheel, keeping its brightness: a
// rotation about the grey axis (cheap: one sine and cosine).
// Scenes MUST stay faithful to the album cover: only tiny shading nudges
// (|turns| <= 0.05) are allowed; never invent off-cover hues.
vec3 hueTurn(vec3 c, float turns) {
  float a = turns * TAU;
  vec3 k = vec3(0.57735);
  float co = cos(a);
  return c * co + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - co);
}

// Thin-film iridescence along the cover's own palette: as `x` (a
// thickness, a slope, an angle; 0 to 1 and on) changes, the color walks
// through the cover's swatches (`pal`) and flares toward `uColorHot`.
vec3 film(highp float x) {
  vec3 c = pal(x * 1.4);
  float flare = 0.5 + 0.5 * cos(float(x) * TAU * 2.3);
  return mix(c, uColorHot, 0.35 * flare * flare);
}

// Light in the color `hue` (one at full strength), 0 to 1: black, through
// its deep shade and the full color, to a white-hot core tinted by the
// palette's hot. One hue throughout, so a scene shaded with it looks lit
// rather than painted, and the brightest of it burns.
vec3 glowIn(float x, vec3 hue) {
  vec3 color = mix(hue * 0.02, hue * 0.5, smoothstep(0.0, 0.45, x));
  color = mix(color, hue, smoothstep(0.35, 0.78, x));
  return mix(color, mix(hue, uColorHot, 0.55), smoothstep(0.78, 1.0, x));
}

// Light in the cover's strong color.
vec3 glow(float x) {
  return glowIn(x, uColorA);
}

// 0 to 1 and back, so a picture repeats as mirror images instead of seams.
highp vec2 mirrored(highp vec2 uv) {
  return 1.0 - abs(1.0 - mod(uv, 2.0));
}

// The cover with y up, like the screen; it repeats as mirror images.
vec3 cover(highp vec2 uv) {
  highp vec2 m = mirrored(uv);
  return texture(uCover, vec2(m.x, 1.0 - m.y)).rgb;
}

float spectrum(highp float x) {
  return texture(uSpectrum, vec2(clamp(x, 0.0, 1.0), 0.5)).r;
}

// The bands `ago` seconds back (0 to 1 is the whole history).
float history(highp float x, highp float ago) {
  return texture(uHistory, vec2(clamp(x, 0.0, 1.0), clamp(ago, 0.0, 1.0))).r;
}

float wave(highp float x) {
  return texture(uWave, vec2(x, 0.5)).r * 2.0 - 1.0;
}

vec3 saturate3(vec3 c, float amount) {
  float grey = dot(c, vec3(0.299, 0.587, 0.114));
  return max(mix(vec3(grey), c, amount), 0.0);
}

// 1 just after each beat, easing back to 0 before the next: for steps that
// land exactly on the beat.
float onBeat(float sharpness) {
  return exp(-fract(uBeats) * sharpness);
}

// Moves one step per beat, snapping quickly then holding.
highp float beatSteps() {
  highp float f = fract(uBeats);
  return floor(uBeats) + smoothstep(0.0, 0.22, f);
}

// The song's score (music.rs, `AHEAD_ROWS` rows of `SCORE_COLUMNS`): what
// the music does from a moment ago to six seconds ahead, worked out by the
// server from the whole song. What a scene draws from it at `ahead`
// seconds arrives exactly as that music plays. 0 without a score.
const float SCORE_COLUMNS = 32.0;
const float SCORE_ROWS = 128.0;
const float SCORE_DRUMS = 24.0;
const float SCORE_KICK = 25.0;
const float SCORE_SNARE = 26.0;
const float SCORE_HAT = 27.0;
const float SCORE_BASS = 28.0;
const float SCORE_LEAD = 29.0;
const float SCORE_MELODY = 30.0;
const float SCORE_BRIGHT = 31.0;

highp float scoreRow(highp float ahead) {
  return (uScoreBehind + uScoreShift + ahead * uScoreRate + 0.5) / SCORE_ROWS;
}

// One column of the score, `ahead` seconds from now (negative: past).
float score(float column, highp float ahead) {
  return texture(uScore, vec2((column + 0.5) / SCORE_COLUMNS, scoreRow(ahead))).r;
}

// The spectrum `ahead` seconds from now, x from low (0) to high (1).
float futureSpectrum(highp float x, highp float ahead) {
  highp float u = (0.5 + clamp(x, 0.0, 1.0) * 23.0) / SCORE_COLUMNS;
  return texture(uScore, vec2(u, scoreRow(ahead))).r;
}

// 1 when the song has a score.
float hasScore() {
  return step(0.001, uScoreRate);
}

// SHATTER's shards (`shards.glsl` works them out, `final.glsl` reads
// them): the sheet's shards are smaller toward the middle, so it is read
// at the square root of the distance from it (no `pow`, which a TV's GPU
// and the lab's software renderer both pay for), and back.
const float SHARDS = 3.0;
// The shard texture keeps a cell plus this in a byte.
const float SHARD_CELL_BIAS = 8.0;
highp vec2 toShards(highp vec2 p) {
  return p * sqrt(inversesqrt(max(dot(p, p), 1e-6))) * SHARDS;
}
highp vec2 fromShards(highp vec2 g) {
  return g * length(g) / (SHARDS * SHARDS);
}
// Where in the noise texture a change's shards read, from its seed.
ivec2 shardShift(float seed) {
  return ivec2(128.0 + seed * 61.0);
}
// The noise texture's values for the shard of cell `n`: its point, its
// turn, its tilt.
vec4 shard(highp vec2 n, ivec2 shift) {
  return texelFetch(uNoise, (ivec2(n) + shift) & 255, 0);
}

// THE WORDS' SHADE, which final.glsl puts over the scenes and film.glsl
// over the song's film, alike.
// Top bar (cover, title, artist, clock): a shallow strip along the top edge.
float topZone(vec2 uv) {
  return smoothstep(0.78, 0.94, uv.y);
}

// Bottom-center cinema subtitles: a shallow band along the bottom edge,
// leaving the entire focal center of every visualizer untouched.
float subtitlesZone(vec2 uv) {
  return 1.0 - smoothstep(0.10, 0.28, uv.y);
}

// Centered full-lyrics column (`lyrics-box` in `ui/app.slint`, 14% to 86%
// across and below the top bar): soft rounded box so the calm has no edge.
float fullLyricsZone(vec2 uv) {
  vec2 d = max(abs(uv - vec2(0.5, 0.48)) - vec2(0.28, 0.26), 0.0);
  // In widths of the screen, so the fade is as wide up as across.
  d.y *= uRes.y / uRes.x;
  return 1.0 - smoothstep(0.0, 0.2, length(d));
}

// Combined readability calm for the active word zones, 0 to 1.
float wordsCalm(vec2 uv, float top, float subtitles, float fullLyrics) {
  float calm = 0.0;
  if (top > 0.0) calm = max(calm, 0.65 * top * topZone(uv));
  if (subtitles > 0.0) calm = max(calm, subtitles * subtitlesZone(uv));
  if (fullLyrics > 0.0) calm = max(calm, fullLyrics * fullLyricsZone(uv));
  return calm;
}

// Behind the words (`calm`, 0 to 1), whatever is brighter than white
// words stand out from is held down, by its lightness (luma), not its
// strongest channel: a white glare falls furthest, a full red or blue,
// dark to the eye already, keeps most of itself, and the dark and the dim
// keep their shades. What is held down grows more saturated as it
// darkens, as through tinted glass, so a pale haze turns a deep color
// rather than grey.
vec3 holdForWords(vec3 color, float calm) {
  float bright = dot(color, vec3(0.3, 0.55, 0.15));
  float over = max(bright - 0.2, 0.0);
  float held = (bright - over + over / (1.0 + 6.0 * calm * over)) / max(bright, 1e-4);
  color *= held;
  float left = dot(color, vec3(0.3, 0.55, 0.15));
  return max(left + (color - left) * (1.0 + 1.5 * (1.0 - held)), 0.0);
}

// How much light the words' shade keeps at `uv`: a light top edge for the
// compact header, a light bottom band when subtitles show, and a gentle
// calm when full lyrics are open.
float wordsKeep(vec2 uv, float top, float subtitles, float fullLyrics, float calm) {
  float keep = 1.0;
  if (top > 0.0) keep *= 1.0 - 0.34 * top * topZone(uv);
  if (subtitles > 0.0) keep *= 1.0 - 0.28 * subtitles * subtitlesZone(uv);
  if (fullLyrics > 0.0) keep *= 1.0 - 0.22 * fullLyrics * fullLyricsZone(uv);
  if (calm > 0.0) keep *= 1.0 - 0.1 * calm;
  return keep;
}
