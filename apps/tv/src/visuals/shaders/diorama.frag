// DIORAMA (mesh): each pixel of the relief is the cover, lit: a raking key
// light whose shadows the relief casts on itself (marched along the light
// through the depth), a glint where the light catches it, its rims lit in
// its own color, the melody's spotlight, the hi-hats' glints, and the far
// flats sunk in the haze.
// Every light multiplies the cover's own color, so it stays the cover's.
// That is a film's. The TV's GPU lights each point of the relief instead
// (diorama.vert), without the shadows, and its pixels only mix that light
// into the cover's color; the TV's pixels cost what they did before.
//
// The points read the depth smoothed (diorama.vert), so where the cover
// steps from a figure to what is behind it, the relief slopes, and the
// far side's pixels are drawn forward on the slope, round the figure.
// Each pixel reads its own depth, sharp: one that lies further back than
// its point holds is on that slope, and falls into shadow, the side of the
// cut-out. So a figure's outline is the picture's own.

// The cover's depth (diorama.glsl), which the points read too.
uniform sampler2D uDepth;

in vec3 vEdge;
in float vShard;
// The depth as the points read it, smooth.
in float vDepth;
#ifdef FILM
in float vOutside;
in vec3 vNormal;
in highp vec3 vPos;
in vec3 vKey;
in highp vec3 vEye;
// Where the lead's spotlight lies on the relief (diorama.vert).
in vec2 vSpot;
// How high a unit of depth stands, how far the flats peel apart, the key
// light's strength, and how black-and-white the cover is.
in vec4 vShape;
// The lead, how wound up a build is, the landing's punch, the hi-hats.
in vec4 vMusic;
in vec3 vFog;
in float vHaze;
// How much to open up for a dark cover (diorama.vert).
in float vExposure;
// The snare's ring, where it passes (diorama.vert).
in float vWave;
#else
// The TV lights each point (diorama.vert), and its pixels only mix the
// light the points worked out, in as few values as will do. Each already
// holds what the haze leaves and the opening up for a dark cover.
// The light on the cover's colors: key, spotlight, and fill.
in float vLit;
// How far inside the cover the point is (0 past its edges).
in float vInside;
// The cover's tone (diorama.glsl): the same for every pixel, so the TV
// skips the chrome for a colored cover and the dark cover's grading for a
// bright one.
uniform highp vec2 uDioramaCover;
// The glint, the rim, how dark a steep wall goes, and the chrome's studio.
in vec4 vShine;
// The backdrop's color in the haze, and a dark cover's light in its dark.
in vec3 vAdd;
#endif

#ifdef FILM
// The shadow's march toward the key light.
const int SHADOW_STEPS = 9;
const float SHADOW_FIRST = 0.035;
const float SHADOW_GROW = 0.18;
// The mip level the points read the depth at (diorama.vert).
const float SMOOTH = 1.7;

// diorama.glsl's `flats`; keep them alike.
float flats(float d) {
  return smoothstep(0.37, 0.43, d) + smoothstep(0.59, 0.65, d) + smoothstep(0.79, 0.85, d);
}

float depthHere(highp vec2 uv, float lod) {
  highp vec2 m = mirrored(uv);
  return textureLod(uDepth, vec2(m.x, 1.0 - m.y), lod).r;
}

// The relief's height at `uv` on the cover, for its shading: as the points
// raise it, without the music's moves, and barely peeled (diorama.vert), so
// the flats' steps never shade as bands.
float heightAt(highp vec2 uv, float lod) {
  float d = depthHere(uv, lod);
  return d * vShape.x + 0.15 * vShape.y * (flats(d) - 2.4);
}

void main() {
  highp vec2 uv = vUv;
  // Past the cover's edges its edge colors stream on (its mirror image
  // would show its lettering backwards).
  highp vec2 m = clamp(uv, 0.0, 1.0);
  highp vec2 tex = vec2(m.x, 1.0 - m.y);
  vec3 albedo = texture(uCover, tex).rgb;
  float exposure = vExposure;
  float mono = vShape.w;
  float key = vShape.z;
  float chroma = peakOf3(albedo) - min(albedo.r, min(albedo.g, albedo.b));
  float whiteness = dot(albedo, vec3(0.3, 0.55, 0.15));
  float grey = 1.0 - smoothstep(0.06, 0.2, chroma);
  // Near-whites with only a faint tint read as white.
  albedo = mix(albedo, vec3(whiteness), 0.35 * smoothstep(0.7, 0.92, whiteness) * grey);
  // A dark cover's dark parts are its concrete and its black: a faint
  // tint there (a floor's reflection) is dropped, so its gold reads alone.
  float darkCover = clamp((exposure - 1.0) * 2.5, 0.0, 1.0);
  albedo = mix(albedo, vec3(whiteness), 0.8 * darkCover * (1.0 - smoothstep(0.12, 0.4, whiteness)));
  // The greys of the cover (a chrome mask, steel) keep to 0.08–0.85, so the
  // light has room to shade them both ways; whites roll off before they
  // are lit, so paper keeps its shading instead of clipping flat.
  albedo = mix(albedo, albedo * 0.77 + 0.08, grey * mono);
  float paper = mix(0.74, 0.64, mono);
  albedo *= paper / max(peakOf3(albedo), paper);
  float depth = textureLod(uDepth, tex, 0.0).r;
  float inside = 1.0 - vOutside;
  float wound = vMusic.y;
  // The side of a cut-out: where the depth as the points read it (smooth)
  // stands nearer than the pixel's own. Read here, per pixel, so its edge
  // follows the picture, not the grid.
  float behind = smoothstep(0.04, 0.25, textureLod(uDepth, tex, SMOOTH).r - depth) * inside;
  vec3 L = normalize(vKey);
  vec3 V = normalize(vEye - vPos);

  // The surface, finer than the points give it, for the glints; read a few
  // levels down and a few texels apart, so the depth's 256 steps never
  // show as bands in the shading.
  vec3 n = normalize(vNormal);
  float lit = 1.0;
  if (inside > 0.01 && vShard < 0.01) {
    const float E = 6.0 / 256.0;
    float h = heightAt(uv, 2.5);
    float hx = heightAt(uv + vec2(E, 0.0), 2.5);
    float hy = heightAt(uv + vec2(0.0, E), 2.5);
    vec3 fine = normalize(vec3(-(hx - h) / E, -(hy - h) / E, 1.0));
    n = normalize(mix(n, fine, 0.5 * inside));
    // The shadow: march toward the light through the relief, read smooth
    // (the depth's steps would come out as rings of half shadow), soft.
    highp vec3 p = vec3(uv * 2.0 - 1.0, h + 0.04);
    float t = SHADOW_FIRST;
    for (int i = 0; i < SHADOW_STEPS; i++) {
      highp vec3 q = p + L * t;
      float above = q.z - heightAt((q.xy + 1.0) * 0.5, 2.5);
      lit = min(lit, clamp(4.0 * above / t + 0.25, 0.0, 1.0));
      t += SHADOW_FIRST + SHADOW_GROW * t;
    }
    lit = mix(1.0, lit, inside);
  }

  // Wrapped light: the shade turns away gradually, so a figure reads round,
  // not as flat slabs of lit and unlit.
  float diffuse = clamp((dot(n, L) + 0.35) / 1.35, 0.0, 1.0);
  // THE LEAD'S SPOTLIGHT: a pool of light that sweeps across the picture
  // with the melody, its pitch setting where; the rest dims a little while
  // the lead plays, so the pool reads.
  float pool = smoothstep(0.45, 0.1, length((vPos.xy - vSpot) * vec2(0.8, 1.0)));
  float lead = vMusic.x;
  float spot = pool * (1.3 * lead + 0.4 * wound);
  float light = key * 0.62 * diffuse * (0.45 + 0.55 * lit) + spot * (0.5 + 0.5 * diffuse);
  // The fill's hue: the cover round the pixel.
  vec3 spill = (cover(uv + vec2(0.12, 0.04)) + cover(uv - vec2(0.11, 0.06)) + cover(uv + vec2(-0.04, 0.13))
    + cover(uv + vec2(0.05, -0.12))) * 0.25;
  // Neither it nor the light it scatters past the cover's edges, where the
  // taps would read its mirror image (its lettering, backwards, as a tint).
  vec4 fillHue = vec4(spill / max(peakOf3(spill), 0.05), smoothstep(0.05, 0.3, peakOf3(spill)) * inside);
  float spillLight = dot(spill, vec3(0.3, 0.55, 0.15)) * inside;
  float ambient = (0.4 + 0.1 * n.z) * (1.0 - 0.2 * wound) * (1.0 - 0.45 * lead * (1.0 - pool));

  // CHROME: where each pixel's reflection looks, a studio round it: dim
  // floor, bright sky, falling off smoothly between, and a soft band of
  // light on the horizon that rises and falls with the bass and slides
  // along with the lead, so the sheen runs over the metal; and the key
  // light's own reflection, broad, so a curve shades from lit to dark
  // through every grey.
  vec3 bounce = reflect(-V, n);
  float horizon = 0.1 + 0.25 * uBass - 0.15 * wound + 0.12 * sin(bounce.x * 2.5 + vSpot.x * 2.0);
  float studio = 0.18 + 0.4 * smoothstep(-0.6, 0.8, bounce.y) + 0.32 * exp(-abs(bounce.y - horizon) * 5.0)
    + 0.35 * pow(max(dot(bounce, L), 0.0), 6.0) * (0.4 + 0.6 * lit) + 0.6 * spot;
  // The glint where the key light catches the relief.
  float gloss = pow(max(dot(n, normalize(L + V)), 0.0), 40.0) * lit * key;
  // Rims, brighter on the landing; the snare flares them.
  float rim = pow(1.0 - max(dot(n, V), 0.0), 3.0) * (0.3 + 0.7 * vMusic.z + 2.0 * uSnare);
  float flatness = smoothstep(0.3, 0.6, n.z);
  float steep = smoothstep(0.7, 0.92, 1.0 - normalize(vNormal).z);
  // The shade, filled. Grey and white parts take the hue of the cover round
  // them (a white figure against the sky goes steel-blue in its shadow);
  // colored parts keep their own.
  vec3 fill = mix(vec3(1.0), fillHue.rgb, 0.7 * grey * fillHue.a);
  vec3 color = albedo * (light + fill * ambient);

  // A black-and-white cover's greys (its whites too, where they stand
  // forward: a chrome mask's highlights, not the paper behind it) are
  // metal: the studio multiplied into the cover's own grey, which is
  // already a photograph of chrome, so its pattern stays and the studio's
  // gradient runs over it.
  float metal = grey * mono * mix(1.0 - smoothstep(0.66, 0.85, whiteness), 1.0, smoothstep(0.35, 0.5, depth)) * inside
    * (1.0 - 0.7 * behind);
  vec3 chrome = (albedo * 0.5 + 0.2) * fill * studio * (0.75 + 0.35 * key);
  color = mix(color, chrome, 0.75 * metal);

  // The glint: grey parts shine grey (chrome is chrome), colored parts in
  // their own color; not on a cut-out's steep sides, where it would only
  // flicker.
  float flat_ = flatness * (1.0 - behind);
  vec3 shine = mix(albedo * 1.2, vec3(0.85), metal);
  color += shine * gloss * (1.0 - 0.5 * metal) * flat_ * (0.8 + 0.4 * metal);
  // Rims in the cover's own color, and the snare's ring lit as it passes.
  color += albedo * (rim * flat_ + 1.2 * vWave * (1.0 - behind));
  // The side of a cut-out falls into the dark, so a figure stands off what
  // is behind it as a cut-out does, not stretched over it. A steep wall,
  // where a figure stands far out of what is behind it, shows only a few
  // texels drawn out over its whole height: it falls into the shade too,
  // so a trumpet stands out of the sky, not smeared down it.
  float wall = steep * inside;
  color *= (1.0 - 0.75 * behind) * (1.0 - 0.55 * wall * (1.0 - behind));

  // The hi-hats strike glints off the relief: four-pointed stars, a few
  // cells at a time, new ones each sixteenth, in the cover's color there.
  highp vec2 g = uv * 36.0;
  highp vec2 cell = floor(g);
  float pick = hash12(cell + vec2(floor(uBeats * 4.0) * 7.31, 3.0));
  vec2 d = abs(fract(g) - 0.5);
  float star = (smoothstep(0.12, 0.0, length(d)) + smoothstep(0.03, 0.0, min(d.x, d.y)) * smoothstep(0.5, 0.05, max(d.x, d.y)))
    * step(0.9, pick) * vMusic.w;
  color += (albedo + 0.15) * 2.2 * star * inside * flat_;

  // The haze: the far flats and the panorama past the edges sink into the
  // dark, multiplied, so a far color stays its own hue.
  // The cover's own light, scattered in the haze: what is dark here glows,
  // as bright as the cover round it, in the cover's anchor hue (a gold
  // cover's light is gold). Only as much as the cover is dark: a black
  // cover's doorway lights its floor; a white cover's black mask stays black.
  color = mix(color, color * mix(0.3, 0.42, vOutside) + vFog * vOutside, vHaze);
  vec3 glowHue = uColorA / max(peakOf3(uColorA), 0.05);
  vec3 glow = (glowHue * spillLight * 0.25 + uColorA * 0.02) * (0.6 + 0.4 * key)
    * clamp((exposure - 1.0) * 1.6, 0.0, 1.0);
  color += glow * (1.0 - smoothstep(0.03, 0.35, peakOf3(color))) * (1.0 - 0.5 * behind);

  color *= exposure;

  if (vShard > 0.001) {
    // A line a pixel and a half wide along each edge of the shard, in the
    // cover's anchor, kept below white so a crimson stays crimson.
    vec3 width = fwidth(vEdge) * 1.5;
    vec3 inside3 = smoothstep(vec3(0.0), width, vEdge);
    float edge = 1.0 - min(min(inside3.x, inside3.y), inside3.z);
    color = mix(color, uColorA * 1.3, edge * min(vShard * 3.0, 1.0));
  }
  // A soft shoulder: light past 0.6 rolls off, so white paper stays paper,
  // the greys of a chrome mask survive the key light, and nothing lit
  // reaches past a little over 1, where the shared pass would bleach it.
  float peak = peakOf3(color);
  color *= (0.6 + max(peak - 0.6, 0.0) / (1.0 + 1.5 * max(peak - 0.6, 0.0))) / max(peak, 0.6);
  fragColor = vec4(color, 1.0);
}
#else

// The TV's: the cover's color in the points' light, its greys turned to
// chrome on a black-and-white cover, the glint and the rim, a cut-out's
// sides in the dark; two reads, of the cover and of the depth.
void main() {
  highp vec2 m = clamp(vUv, 0.0, 1.0);
  highp vec2 tex = vec2(m.x, 1.0 - m.y);
  vec3 albedo = texture(uCover, tex).rgb;
  float depth = textureLod(uDepth, tex, 0.0).r;
  float behind = clamp((vDepth - depth - 0.04) * 4.8, 0.0, 1.0) * vInside;
  float open = 1.0 - behind;
  if (uDioramaCover.x > 1.0) {
    // A dark cover's dark parts lose their faint tints.
    float whiteness = dot(albedo, vec3(0.3, 0.55, 0.15));
    albedo = mix(albedo, vec3(whiteness),
      2.0 * clamp(uDioramaCover.x - 1.0, 0.0, 0.4) * (1.0 - smoothstep(0.12, 0.4, whiteness)));
  }
  vec3 color = albedo * (vLit + (vShine.x + vShine.y) * open);
  if (uDioramaCover.y > 0.01) {
    // A black-and-white cover's greys are metal: the studio in the
    // cover's own grey, and a grey glint; its paper whites held down.
    float whiteness = dot(albedo, vec3(0.3, 0.55, 0.15));
    float grey = 1.0 - smoothstep(0.06, 0.2, peakOf3(albedo) - min(albedo.r, min(albedo.g, albedo.b)));
    float metal = 0.75 * grey * uDioramaCover.y * vInside * (1.0 - 0.7 * behind)
      * mix(1.0 - smoothstep(0.66, 0.85, whiteness), 1.0, smoothstep(0.35, 0.5, depth));
    color = mix(color * (0.64 / max(whiteness, 0.64)), (albedo * 0.36 + 0.2) * vShine.w + 0.6 * vShine.x * open,
      metal);
  }
  color *= (1.0 - 0.75 * behind) * (1.0 - vShine.z * open);
  // The cover's own light in its dark.
  color += vAdd * clamp(1.0 - (albedo.r + albedo.g + albedo.b), 0.0, 1.0);
  if (vShard > 0.001) {
    vec3 width = fwidth(vEdge) * 1.5;
    vec3 inside3 = smoothstep(vec3(0.0), width, vEdge);
    float edge = 1.0 - min(min(inside3.x, inside3.y), inside3.z);
    color = mix(color, uColorA * 1.3, edge * min(vShard * 3.0, 1.0));
  }
  // The film's soft shoulder, which holds down the bright parts of a
  // colored cover too.
  float peak = peakOf3(color);
  float over = max(peak - 0.6, 0.0);
  color *= (0.6 + over / (1.0 + 1.5 * over)) / max(peak, 0.6);
  fragColor = vec4(color, 1.0);
}
#endif
