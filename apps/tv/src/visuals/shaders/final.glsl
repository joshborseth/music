// THE PICTURE: the scene, its glow, and the camera tricks that tie it all
// to the music: a punch in on the kick, the light lifting with it, a shake
// and the light closing in as a drop builds, a flash in the cover's color
// and split colors when it lands. Then the grade (saturation, and a
// filmic curve whose highlights burn white-hot), the vignette, and what
// the app's words need, which the UI would otherwise paint as full-screen
// layers on top (`ui/app.slint`, NOW PLAYING, draws them only without
// visuals). The picture is never dimmed as a whole: only where words are
// is the light held down (the song along the top, `uTop`; the subtitles
// along the bottom, `uSubtitles`; the full lyrics in the middle,
// `uFullLyrics`), and only what is brighter than they stand out from, so
// a bright line never crosses the words: a thin line is pulled toward how
// bright its neighborhood is (it softens to a haze), light past a dim knee
// of lightness is compressed (a full color keeps most of itself, a white
// glare falls to grey), and the drop's flash is kept low there. The rest
// of the screen, the middle of every scene, is left alone.
//
// THE MOMENTS. While one scene takes over from another, the old one has
// stopped drawing and its last frame waits, frozen, in `uSceneB`; the new
// one draws into `uSceneA` every frame, and this pass destroys the frozen
// frame to show it (over `uMix`, transition.rs): it shatters
// into shards flying at the camera, melts away in drips, rushes past the
// camera through a hole that opens in it, is dragged along the new scene's
// shapes until it smears (a datamosh), or is swept away by an edge in the
// cover's color. The beat before a build's landing the dark closes in to a
// point (`uCueInhale`).
//
// Each change is its own program, this file compiled with `TRANSITION`
// defined as its number (1 shatter, 2 melt, 3 zoom through, 4 datamosh,
// 5 wipe; gpu.rs): the picture drawn between changes carries none of their
// code, so a TV's GPU gives it no more registers than it needs.
//
// Drawn at the scenes' size, never the screen's: the scenes are drawn
// small, so everything that works on them happens at their size, where a
// pixel costs a half to a fifth of one at the screen's. `present.glsl`
// stretching it loses little.

// The scene showing (the one coming in, during a change), and the frozen
// last frame of the one leaving.
#ifndef TRANSITION
#define TRANSITION 0
#endif

uniform sampler2D uSceneA;
uniform sampler2D uSceneB;
uniform sampler2D uBloom;
// How far the change of scene is, 0 to 1, and the incoming scene's look,
// which varies it.
uniform float uMix;
uniform float uTransSeed;
// Worked out once a frame (motion.rs, `Screen`), not at every pixel: how
// large the picture is read (the punch) and how much more at its edges
// (the bulge), how bright its light is (the lift), the colors' split, the
// glow's strength, the drop's flash, and the vignette (where it starts,
// where it ends, how dark its corners are).
uniform float uPunch;
uniform float uBulge;
uniform float uLift;
uniform float uSplit;
uniform float uGlow;
uniform vec3 uFlash;
uniform vec3 uVignette;
// The inhale before a build's landing (motion.rs, `Screen`).
uniform float uCueInhale;
// The shake as a drop builds (motion.rs, `Motion`).
uniform vec2 uShake;
// How much light shows at all: the fade in when the visuals start.
uniform float uKeep;
// How much of each readability zone shows, 0 to 1: the compact top bar,
// bottom-center cinema subtitles, and centered full lyrics.
uniform float uTop;
uniform float uSubtitles;
uniform float uFullLyrics;

// How much more saturated the grade makes the picture (motion.rs,
// `Screen`): 1 leaves it, above 1 pushes every color away from grey.
uniform float uSat;

// The words' shade (`topZone`, `subtitlesZone`, `fullLyricsZone`,
// `wordsCalm`, `holdForWords`, `wordsKeep`) is in helpers.glsl: the song's
// film (film.glsl) is shaded the same way.

float luma(vec3 color) {
  return dot(color, vec3(0.3, 0.55, 0.15));
}

// The scene showing: the one coming in while a change runs.
vec3 live(highp vec2 uv) {
  return texture(uSceneA, uv).rgb;
}

// The frozen frame of the scene leaving, black outside it.
vec3 frozen(highp vec2 uv) {
  vec2 inside = step(vec2(0.0), uv) * step(uv, vec2(1.0));
  return texture(uSceneB, uv).rgb * inside.x * inside.y;
}

#if TRANSITION == 1
// SHATTER: the frozen frame breaks like glass struck in the middle, into
// shards (Voronoi cells, their points from the noise texture) small at the
// strike and larger outward, which fly at the camera: the whole sheet
// rushes closer while each shard drifts, turns, and tilts its own way,
// lit along its edges in the cover's color, and drops away, the middle
// first, showing the new scene behind through the widening cracks. Most of
// it happens at once, on the beat, then slows.
//
// The two shards nearest each place were worked out once for the change
// (`shards.glsl`, `uShards`), so each pixel here reads them instead of
// searching four: the sheet coming closer only reads them nearer the
// middle. Which of the two is nearer, and the edge between them, are
// worked out here, so the cracks stay sharp.
uniform sampler2D uShards;
vec3 shatter(vec3 fresh, highp vec2 uv, float t) {
  highp vec2 aspect = vec2(uRes.x / uRes.y, 1.0);
  float fast = 1.0 - (1.0 - t) * (1.0 - t);
  // The whole sheet flies at the camera; the shards spread with it.
  float zoom = 1.0 + 2.4 * fast * fast;
  highp vec2 at = 0.5 + (uv - 0.5) / zoom;
  highp vec2 g = toShards((at - 0.5) * aspect);
  ivec2 size = textureSize(uShards, 0);
  ivec2 texel = clamp(ivec2(at * vec2(size)), ivec2(0), size - 1);
  highp vec4 cells = floor(texelFetch(uShards, texel, 0) * 255.0 + 0.5) - SHARD_CELL_BIAS;
  ivec2 shift = shardShift(uTransSeed);
  vec4 first = shard(cells.xy, shift);
  vec4 other = shard(cells.zw, shift);
  // Each shard's point drifts its own way as it goes.
  float drift = 0.24 * fast;
  highp vec2 firstAt = cells.xy + 0.2 + 0.6 * first.rg + (first.gr - 0.5) * drift;
  highp vec2 otherAt = cells.zw + 0.2 + 0.6 * other.rg + (other.gr - 0.5) * drift;
  float toFirst = length(vec2(g - firstAt));
  float toOther = length(vec2(g - otherAt));
  // The nearer of the two is this place's shard (picked without a
  // branch: neighbouring pixels pick differently, and a GPU would then
  // run both).
  float second = step(toOther, toFirst);
  vec4 chosen = mix(first, other, second);
  highp vec2 cell = mix(cells.xy, cells.zw, second);
  highp vec2 moved = mix(firstAt, otherAt, second);
  float edge = abs(toOther - toFirst);
  highp vec2 point = cell + 0.2 + 0.6 * chosen.rg;
  // Each shard turns and grows (comes nearer) at its own pace.
  float spin = (fract(chosen.r * 31.7) - 0.5) * 1.6 * fast;
  float nearer = 1.0 + 1.5 * fract(chosen.g * 23.1) * fast;
  // Turned by `spin` (small enough that 1 - spin²/2 and spin stand in
  // for its cosine and sine).
  highp vec2 off = (g - moved) / nearer;
  highp vec2 turned = vec2(1.0 - 0.5 * spin * spin, spin);
  highp vec2 home = point + vec2(turned.x * off.x - turned.y * off.y, turned.y * off.x + turned.x * off.y);
  vec3 old = frozen(fromShards(home) / aspect + 0.5);
  // A shard tilting catches the light, or turns from it.
  old *= 1.0 + 1.4 * (chosen.b - 0.5) * fast;
  // The middle goes first, the shards flying out from a hole punched
  // through; the last are gone before the end.
  float life = 0.04 + 0.4 * fract(chosen.r * 7.3 + chosen.g) + 0.48 * smoothstep(0.0, 3.0, length(point));
  float crack = 0.01 + 0.2 * fast * fast;
  float solid = step(t, life) * smoothstep(crack, crack + 0.02, edge);
  // The cracks flash in the cover's color the moment they open, then the
  // shards' edges keep a glint.
  float rim = (1.0 - smoothstep(0.0, crack + 0.035, edge)) * step(t, life);
  vec3 lit = mix(uColorA, vec3(1.0), 0.45) * rim * (0.35 + 2.0 * (1.0 - fast));
  return mix(fresh, old, solid) + lit;
}

#elif TRANSITION == 2
// MELT: the frozen frame slides down the screen in drips, each column at
// its own pace (fractal noise across: a slow wave, and its fine detail
// raised to make a few long fingers), smeared as it goes, with a wet
// bright lip at its top edge; the new scene shows above it.
vec3 melt(vec3 fresh, highp vec2 uv, float t) {
  highp float x = uv.x * uRes.x / uRes.y;
  vec2 drips = fbm2(vec2(x * 4.0, uTransSeed * 8.0));
  float wave = drips.x;
  float finger = smoothstep(0.4, 0.8, drips.y);
  finger = finger * finger;
  float fall = t * t * (0.9 + 1.2 * wave + 2.6 * finger) + 0.03 * t;
  float top = 1.0 - fall;
  if (uv.y > top) return fresh;
  // The nearer the lip, the more it is smeared from above.
  float near = clamp((top - uv.y) / 0.3, 0.0, 1.0);
  highp float from = uv.y + fall * mix(0.55, 1.0, near * near);
  vec3 old = frozen(vec2(uv.x, from));
  float lip = 1.0 - smoothstep(0.0, 0.02, top - uv.y);
  return old * (1.0 + 1.6 * lip) + mix(uColorA, vec3(1.0), 0.3) * 0.3 * lip;
}

#elif TRANSITION == 3
// ZOOM THROUGH: the frozen frame rushes past the camera, streaking, as a
// hole opens in its middle and grows past the corners, the new scene
// coming up from behind through it, its rim lit.
vec3 zoomThrough(highp vec2 uv, float t) {
  highp vec2 aspect = vec2(uRes.x / uRes.y, 1.0);
  highp vec2 c = uv - 0.5;
  float ease = t * t;
  float z = 1.0 + 6.0 * ease;
  highp vec2 at = c / z;
  // Streaks along the rush: two reads toward the middle.
  float streak = 0.1 * t;
  vec3 old = 0.55 * frozen(at + 0.5) + 0.45 * frozen(at * (1.0 - streak) + 0.5);
  highp vec2 q = c * aspect;
  float r = 1.25 * t * sqrt(t);
  // Ragged around the ring: waves along its direction, no angle needed.
  highp float far = length(q);
  vec2 way = q / max(far, 1e-3);
  float seed = uTransSeed * 40.0;
  float d = far + 0.025 * (sin(way.x * 7.0 + seed) + sin(way.y * 11.0 - seed + 3.0 * t));
  float open = 1.0 - smoothstep(r - 0.03, r + 0.03, d);
  // The new scene comes from behind, growing to its place.
  vec3 fresh = live(c * mix(0.55, 1.0, sqrt(t)) + 0.5);
  float rim = (1.0 - smoothstep(0.0, 0.05, abs(d - r))) * (1.0 - t) * step(0.01, t);
  return mix(old * (1.0 + 0.8 * ease), fresh, open) + mix(uColorA, vec3(1.0), 0.4) * rim * 1.4;
}

#elif TRANSITION == 4
// DATAMOSH: as a broken video stream does, the frozen frame's pixels are
// dragged along the new scene's shapes, further each frame, and smear,
// keeping a stale tint in blocks, as a stream missing its keyframe; then
// the new scene breaks through, its brightest shapes first, and last in
// blocks.
//
// The drag is kept: this pass also writes the frozen frame, dragged one
// step on, into the other of its pair (`moshOut`, gpu.rs), which the next
// frame reads, so what was dragged stays dragged and smears build up, as
// in a stream whose every frame moves the last one's pixels on. It
// follows the incoming scene's slope (the glow's alpha, how bright the
// incoming scene is around each place: `bright.glsl`), turned a quarter
// so pixels run along its shapes' outlines rather than piling onto them,
// with a little down the slope; flat parts sway in slow waves. Whole
// pixels at a time, as a stream's motion does: the copied pixels stay
// sharp, however far they go. The frozen frame shows as dragged here,
// where it is, so the camera's punch and shake leave it be: it is read
// once, for both.
layout(location = 1) out vec4 moshOut;
// Sixtieths of a second since the last frame.
uniform float uTransStep;

// The frozen frame at `uv` (its own place, not the camera's), dragged one
// step on, `here` the incoming scene's brightness there.
vec4 moshStep(highp vec2 uv, float here) {
  // The incoming scene's slope, across two pixels of the glow.
  highp vec2 d = 2.0 / vec2(textureSize(uBloom, 0));
  vec2 slope = vec2(texture(uBloom, uv + vec2(d.x, 0.0)).a - here, texture(uBloom, uv + vec2(0.0, d.y)).a - here);
  float steep = length(slope);
  vec2 way = slope / max(steep, 1e-4);
  // The way it turns flips with the change's seed.
  float turn = uTransSeed < 0.5 ? 1.0 : -1.0;
  vec2 flow = (vec2(-way.y, way.x) * turn + 0.5 * way) * smoothstep(0.004, 0.08, steep);
  // Flat parts sway too, in slow waves across the picture (triangle
  // waves: a sine costs more).
  highp vec2 wave = uv * vec2(5.0, 4.0) + uTransSeed * 13.0 + uMix * 1.5;
  flow += (abs(fract(wave.yx * 0.16) - 0.5) - 0.25) * 1.4;
  // Pixels a step: faster as the change goes on, then whole pixels.
  float pixels = (2.0 + 5.0 * uMix) * uTransStep;
  ivec2 size = textureSize(uSceneB, 0);
  ivec2 at = ivec2(uv * vec2(size)) - ivec2(floor(flow * pixels + 0.5));
  return texelFetch(uSceneB, clamp(at, ivec2(0), size - 1), 0);
}

vec3 datamosh(vec3 fresh, vec3 old, highp vec2 uv, float t, float incoming) {
  highp vec2 block = floor(uv * uRes / 16.0);
  float jitter = hash12(block + uTransSeed * 17.0);
  old = mix(old, old.gbr, 0.2 * t * step(0.7, fract(jitter * 13.0)));
  // The new scene's bright shapes come through as it goes on, the
  // brightest first...
  float through = smoothstep(0.5, 0.8, 1.4 * incoming + 0.6 * t - 0.1) * smoothstep(0.0, 0.3, t);
  // ...and the rest a block at a time, at the end.
  through = max(through, step(fract(jitter * 31.0 + 0.37), t * 3.0 - 2.0));
  return mix(old, fresh, through);
}

#elif TRANSITION == 5
// WIPE: an edge in the cover's color sweeps across, ragged like ink, at
// an angle each change picks; ahead of it the frozen frame is dragged
// toward it (a slit scan), behind it the new scene shows.
vec3 wipe(vec3 fresh, highp vec2 uv, float t) {
  highp vec2 aspect = vec2(uRes.x / uRes.y, 1.0);
  float angle = uTransSeed * TAU;
  vec2 dir = vec2(cos(angle), sin(angle));
  highp vec2 q = (uv - 0.5) * aspect;
  float reach = 0.5 * (abs(dir.x) * aspect.x + abs(dir.y));
  float across = dot(q, vec2(-dir.y, dir.x));
  float s = 0.5 + 0.5 * dot(q, dir) / reach;
  s += 0.1 * (fbm(vec2(across * 4.0, uTransSeed * 8.0)) - 0.5);
  float ease = t * t * (3.0 - 2.0 * t);
  float at = mix(-0.16, 1.16, ease);
  float ahead = s - at;
  if (ahead < -0.04) return fresh;
  // Dragged toward the edge as it comes: the slit scan.
  float pull = 1.0 - smoothstep(0.0, 0.22, ahead);
  vec3 old = frozen(uv - dir / aspect * pull * 0.12 * reach);
  float band = 1.0 - smoothstep(0.0, 0.04, abs(ahead + 0.01));
  vec3 color = ahead < 0.0 ? fresh : old;
  return mix(color, mix(uColorA, vec3(1.0), 0.25) * 1.3, band);
}

#endif

void main() {
  // Kept highp: the reads land between the scenes' own pixels.
  highp vec2 c = vUv - 0.5;

  // Punch in on the kick, the edges a little more, like a lens thumped;
  // shake as a drop builds.
  c = c * (uPunch - uBulge * dot(c, c)) + uShake;
  highp vec2 uv = c + 0.5;

  // Split the colors outward when a drop builds and lands. Until the
  // split reaches half a pixel in the corners, the scene is read once.
  // While a change runs, its own reads take the place of the split's: the
  // change is the show, and a change costs no more than a scene alone
  // plus a few reads.
  vec4 bloom = texture(uBloom, uv);
  vec3 color;
#if TRANSITION == 0
  if (uSplit < 0.0005) {
    color = live(uv);
  } else {
    highp vec2 dir = c * uSplit;
    color = vec3(live(uv + dir).r, live(uv).g, live(uv - dir).b);
  }
#elif TRANSITION != 3
  color = live(uv);
#endif

  // A change of scene: the frozen frame destroyed, the new scene showing
  // through.
#if TRANSITION == 1
  color = shatter(color, uv, clamp(uMix, 0.0, 1.0));
#elif TRANSITION == 2
  color = melt(color, uv, clamp(uMix, 0.0, 1.0));
#elif TRANSITION == 3
  color = zoomThrough(uv, clamp(uMix, 0.0, 1.0));
#elif TRANSITION == 4
  moshOut = moshStep(vUv, bloom.a);
  color = datamosh(color, moshOut.rgb, uv, clamp(uMix, 0.0, 1.0), bloom.a);
#elif TRANSITION == 5
  color = wipe(color, uv, clamp(uMix, 0.0, 1.0));
#endif

  // The light lifts on the kick and through a drop, and glows.
  // The glow lights the dark around a bright shape; over what is lit
  // already it would only lay a pale veil, the blur of every color
  // around, so it falls away there.
  color *= uLift;
  // How broad the light here is, 0 to 1: its neighborhood (the glow's
  // blur of the picture's brightness) against its own, before the flash
  // and the glow change either. A beam's core is far brighter than its
  // surroundings; a field of one color is as bright as them.
  float broad = min(bloom.a * uLift / max(max(color.r, max(color.g, color.b)), 1e-4), 1.0);
  color += bloom.rgb * uGlow * (1.0 - 0.85 * smoothstep(0.3, 1.1, luma(color)));

  // THE GRADE, first the color: every color pushed away from grey, so a
  // haze reads as colored light, never as grey.
  float grey = luma(color);
  color = max(grey + (color - grey) * uSat, 0.0);

  // Where the words are (top bar, bottom subtitles, or full lyrics), 0
  // elsewhere. (Every pixel takes the same side of a branch on a uniform,
  // so bare offline renders pay nothing.)
  float calm = wordsCalm(vUv, uTop, uSubtitles, uFullLyrics);

  // The inhale, the beat before a landing: the dark closes in on the
  // picture as an iris, slowly and then all at once, down to a point of
  // light that the landing bursts out of. What is left inside keeps its
  // colors and brightens, as if the light were pressed together, and as
  // it gets small its rim burns white-hot in the cover's color.
  if (uCueInhale > 0.0) {
    highp vec2 q = (vUv - 0.5) * vec2(uRes.x / uRes.y, 1.0);
    float r = length(q);
    float open = 1.25 * pow(1.0 - uCueInhale, 1.6) + 0.03 * uCueInhale;
    float soft = 0.015 + 0.1 * open;
    float rim = (r - open) / (0.01 + 0.035 * open);
    color *= (1.0 - smoothstep(open - soft, open, r)) * (1.0 + 0.6 * uCueInhale);
    color += mix(uColorA, uColorHot, 0.5 + 0.5 * uCueInhale) * exp(-rim * rim) * 1.8 * smoothstep(0.45, 0.9, uCueInhale);
  }

  // When a drop lands, a flash in the cover's color, everywhere but
  // behind the lyrics, where it would wash out their dim lines. Most of
  // it is the picture's own light turned up, so the shapes and their
  // colors flash rather than drown in one flat pastel, and the shadows
  // between them stay deep, with only a breath of the cover's color. A
  // broad lit area (gas, fog, a wall of light) is turned up less than a
  // thin shape, or a scene that fills the frame flashes to one flat sheet.
  // It is over in half a beat; the rest of the drop lives in the lift, the
  // glow, and the scenes.
  float flash = max(uFlash.r, max(uFlash.g, uFlash.b)) * (1.0 - 0.75 * calm);
  if (flash > 0.0) {
    float lit = luma(color);
    color *= 1.0 + 1.1 * flash * smoothstep(0.03, 0.45, lit) * (1.0 - 0.6 * broad);
    color += uFlash * (1.0 - 0.75 * calm) * 0.04 * (1.0 - smoothstep(0.1, 0.6, lit));
  }

  // Then the light, a filmic curve on the brightest channel, applied to
  // all three (a channel clipping on its own would turn orange to yellow
  // and teal to green): a toe that sinks the faint haze to black, so a
  // black scene stays black, straight through the middle, and a shoulder
  // that rolls highlights off. What the curve takes past white burns
  // toward a white-hot core through the color's own hue.
  float peak = max(color.r, max(color.g, color.b));
  float toned = 1.3 * peak * peak / ((peak + 0.04) * (1.0 + 0.25 * peak));
  color *= toned / max(peak, 1e-4) / max(toned, 1.0);
  // Only a thin shape burns white (a beam's core, a spark): a broad
  // field of one color that did would be a pastel wash, so it keeps its
  // color the broader it is.
  color = mix(color, vec3(1.0), clamp(0.4 * (toned - 1.2), 0.0, 0.45) * (1.0 - 0.9 * broad));

  // Behind the words, only the light they can't stand over is held down,
  // and only as much as they need: the picture stays as alive and as
  // colored as it is elsewhere.
  if (calm > 0.0) {
    // A thin bright line is far brighter than its neighborhood on average
    // (the glow's alpha, the picture's brightness blurred), and crossing
    // a word it breaks it up: it fades the more it stands out, toward the
    // haze around it, while broad light keeps its level.
    float lit = max(peak, 1e-4);
    float around = bloom.a * uLift + max(bloom.r, max(bloom.g, bloom.b)) * uGlow;
    float stands = min(around / lit, 1.0);
    color *= 1.0 - 0.6 * calm * (1.0 - stands * stands);
    // Then whatever is brighter than white words stand out from.
    color = holdForWords(color, calm);
  }

  // Dark corners, closing in as a drop builds, then the little shade the
  // app's words need; each covers what is under it, as the UI's layers
  // did.
  float vignette = smoothstep(uVignette.x, uVignette.y, length(vec2(c) * vec2(1.0, 0.8)));
  float keep = mix(uVignette.z, 1.0, vignette) * uKeep;
  keep *= wordsKeep(vUv, uTop, uSubtitles, uFullLyrics, calm);
  fragColor = vec4(color * keep, 1.0);
}
