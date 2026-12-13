// CORAL: a living reef the camera flies over, growing in time with the
// music. A reaction-diffusion (`coral_step.glsl`, run by `coral.rs` on a
// small grid that wraps round, several steps a frame) grows spots, worms,
// and mazes; `coral_field.glsl` smooths it into a height field, and this
// pass raymarches it as a relief seen in perspective: worms stand up as
// wet tubes over a dark floor, lit by a low key light that throws real
// shadows (film only) and glints on their crests, fading into the deep.
//
// Colour comes only from the cover: the cover is laid over the reef, very
// large and blurred, and each colony takes the palette swatch nearest the
// cover's colour there, so a black-and-white cover grows a chrome-and-
// white reef; the floor is the colony's colour, dim; the grooves glow in the
// cover's strong colour. One swatch per surface; light only multiplies
// it, and only the tiniest glints go to the palette's hot.
//
// What the music does: the camera surges forward on each beat and dips
// and pushes in on the kick, while the kick seeds new growth in sight and
// flares the glowing feet of the tubes; the snare raises a ridge that
// rolls out across the reef and tilts the camera; hats sparkle on the
// crests and in the drifting motes; the bass swells the relief and picks
// its pattern; the melody is a light gliding over the reef, raking it and
// leaving a trail of growth. The score's coming kicks roll in toward the
// camera as bands of light. A build skims the camera low toward the
// backlit horizon, leaning it over further and further, while the light
// closes into a spotlight on the middle and the rims glow hotter; a
// landing snaps it level and throws it up and wide, the relief leaps, a
// shock front of light runs out over the reef, and rings of new growth
// burst across it.
//
// The camera looks out to the horizon, where the water is lit from behind
// by the cover's hot light and a low sun; motes drift on three depths
// between, the nearest big and out of focus.

// The reef's smooth picture (coral_field.glsl): height, food, slope.
uniform sampler2D uState2;
// How bright the growing edge glows, how hard a drop hits the reef, and
// the reef's grid in texels.
uniform vec4 uCoralLook;

#ifdef FILM
const int MARCH = 34;
const int REFINE = 6;
const int SHADOW = 8;
const int SNOW = 3;
#else
// Live: no march (see main), the snare's ridge only in the light, no
// motes, no score bands, no polyp pits, a reef flattening into the
// distance (one read there), and the reef's picture at the grid's own
// size (`coral.rs`), so the TV holds its refresh.
const int SNOW = 0;
// Past this far the live reef lies flat: one read, no standing tubes.
const float FLAT_FROM = 0.75;
const float FLAT_AT = 1.3;
#endif
// The farthest the camera sees, in world units (the reef's tile is 1 deep).
const float FAR = 2.6;

// THE CAMERA (`coral_step.glsl` has a copy: keep the two in step). The
// reef lies in x and z, y up; a world unit is the grid's height.
// Worked out once a pixel (each call is a dozen sines and a tangent).
struct CoralCamera {
  // How wound up a build is, 0 to 1 (its progress, and in any case the
  // last six seconds before it lands), and how hard the last landing hit.
  float build;
  float landing;
  // Which way it flies, where it is over the floor, how high, how far it
  // looks down, the point it looks at, and the melody's light.
  highp vec2 dir;
  highp vec2 ground;
  float altitude;
  float pitch;
  highp vec2 focus;
  highp vec2 lead;
};
CoralCamera coralCamera() {
  CoralCamera c;
  c.build = uCueIn < 60.0 ? max(clamp(uCueBuild, 0.0, 1.0), clamp(1.0 - uCueIn / 6.0, 0.0, 1.0)) : 0.0;
  float cue = uCueSince < 60.0 ? exp(-uCueSince * 1.6) * (0.45 + 0.55 * uCueLanded) : 0.0;
  c.landing = max(cue, 0.8 * uDrop * uDrop * uDrop);
  highp float a = uSeed * TAU + uSection * 2.3;
  c.dir = vec2(cos(a), sin(a));
  highp vec2 side = vec2(-c.dir.y, c.dir.x);
  float wound = c.build * c.build;
  highp float travel = uSceneTime * 0.07 + beatSteps() * 0.02 + 0.6 * wound + 0.03 * uHit;
  c.ground = uSeed * vec2(13.7, 5.3) + c.dir * travel + side * 0.1 * sin(uSceneTime * 0.17);
  // A build skims the camera down low toward the horizon; a landing
  // throws it up to look down on the reef; each kick dips it.
  c.altitude = 0.2 + 0.025 * sin(uSection * 1.7) - 0.045 * wound + 0.26 * c.landing - 0.025 * uHit;
  c.pitch = 0.37 - 0.09 * wound + 0.38 * c.landing;
  c.focus = c.ground + c.dir * (c.altitude / tan(c.pitch));
  c.lead = mix(c.ground, c.focus, 0.75)
    + side * ((uMelody - 0.5) * 0.32 + 0.07 * sin(uSceneTime * 0.53))
    + c.dir * 0.03 * sin(uSceneTime * 0.9);
  return c;
}

// Set once a pixel in main.
highp vec2 gTile;
float gRelief;
highp vec2 gFocus;
highp vec2 gEye;
float gRidge;
float gRidgeR;

// The reef's picture at a point of the floor, its height squared back
// (coral_field.glsl keeps the root, for fine steps near the floor).
vec4 reefAt(highp vec2 q) {
  vec4 reef = textureLod(uState2, q / gTile, 0.0);
  reef.r *= reef.r;
  return reef;
}

// The snare's ridge: a ring rolling out from the middle of the picture.
float snareRidge(highp vec2 q) {
  float d = abs(length(q - gFocus) - gRidgeR);
  return gRidge * (1.0 - smoothstep(0.012, 0.026, d));
}

// The reef lies flatter into the distance, where its tubes would only
// fizz against the horizon (1 near, 0.35 far).
float standing(highp vec2 q) {
  highp vec2 d = q - gEye;
  return 1.0 - 0.65 * smoothstep(1.2, 4.0, dot(d, d));
}

float heightAt(highp vec2 q) {
#ifdef FILM
  return gRelief * (reefAt(q).r * standing(q) + 1.1 * snareRidge(q));
#else
  return gRelief * reefAt(q).r;
#endif
}

// The swatch a colony takes: the palette's colour nearest the cover's at
// this place on the reef. The cover lies over the reef, mirrored, a few
// tiles across, its edges wavering with the fractal noise.
vec3 colonyAt(highp vec2 q, float muted) {
  // Blurred well past the cover's own edges, so a colony's border is a
  // soft curve, never a straight line out of the picture.
#ifdef FILM
  highp vec2 at = q * 0.2 + (fbm2(q * 0.9) - 0.5) * 0.4 + (fbm2(q * 3.7 + 5.0) - 0.5) * 0.05;
  vec3 c = 0.2 * cover(at);
  for (int i = 0; i < 8; i++) {
    float a = float(i) * 0.785 + 0.3;
    c += 0.1 * cover(at + 0.11 * vec2(cos(a), sin(a)));
  }
#else
  // Live: the wavering from two sines, not the fractal noise.
  highp vec2 at = q * 0.2 + 0.07 * sin(q.yx * vec2(2.3, 1.9) + q * 0.7);
  vec3 c = cover(at);
#endif
  vec3 best = uColorA;
  vec3 d = c - uColorA;
  float bestD = dot(d, d) * 0.85;
  d = c - uColorD;
  float dd = dot(d, d);
  if (dd < bestD) { best = uColorD; bestD = dd; }
  d = c - uColorE;
  dd = dot(d, d);
  if (dd < bestD) { best = uColorE; bestD = dd; }
  d = c - uColorF;
  dd = dot(d, d);
  if (dd < bestD) { best = uColorF; bestD = dd; }
  // The cover's own white (a sun, a page, snow) grows white coral.
  d = c - uColorHot;
  dd = dot(d, d) * 1.15;
  if (dd < bestD) { best = uColorHot; bestD = dd; }
  // A muted cover's colours (a drab bronze, an olive) grow greyer, so
  // they never read as mustard. Without a cover, the anchor and the
  // second colour by turns.
  best = mix(best, vec3(dot(best, vec3(0.3, 0.55, 0.15))), 0.85 * muted);
  return uHasCover > 0.5 ? best : (fbm(q * 1.3) > 0.5 ? uColorA : uColorD);
}

void main() {
  highp vec2 p = centered();
  vec2 grid = uCoralLook.zw;
  gTile = vec2(grid.x / grid.y, 1.0);
  CoralCamera camera = coralCamera();
  float build = camera.build;
  float land = camera.landing;
  float landHit = max(land, uCoralLook.y);
  gRelief = 0.03 * (0.8 + 0.45 * uBass + 1.0 * landHit) * (1.0 + 0.3 * uHit);
  gFocus = camera.focus;
  gEye = camera.ground;
  gRidge = uSnare;
  gRidgeR = (1.0 - uSnare) * 0.45 + 0.04;

  // The camera, its heading turned a little by the snare.
  highp vec2 dir = camera.dir;
  vec3 flatFwd = vec3(dir.x, 0.0, dir.y);
  float pitch = camera.pitch;
  highp vec3 ro = vec3(camera.ground.x, camera.altitude, camera.ground.y);
  vec3 fwd = flatFwd * cos(pitch) - vec3(0.0, sin(pitch), 0.0);
  vec3 right = normalize(cross(fwd, vec3(0.0, 1.0, 0.0)));
  vec3 up = cross(right, fwd);
  // A build winds the camera over into a steepening tilt; the landing
  // snaps it level.
  float lean = fract(uSeed * 7.0) < 0.5 ? 1.0 : -1.0;
  float roll = 0.06 * uSnare * (mod(floor(uBeats), 2.0) < 1.0 ? 1.0 : -1.0)
    + 0.04 * sin(uSceneTime * 0.23) + 0.42 * lean * build * build;
  vec3 r2 = right * cos(roll) + up * sin(roll);
  up = up * cos(roll) - right * sin(roll);
  right = r2;
  // Wide on a landing, a nudge in on the kick.
  float zoom = 1.05 + 0.12 * uHit - 0.4 * land;
  highp vec3 rd = normalize(fwd * zoom + right * p.x + up * p.y);

  // Into the reef (a film): from where the ray comes down to the coral's
  // top to where it meets the floor, in even steps, then halved down to
  // the hit.
  float top = gRelief * 2.8;
  highp float t = FAR;
  vec4 reef = vec4(0.0);
  bool hit = false;
  if (rd.y < -0.01) {
#ifdef FILM
    highp float t0 = max((ro.y - top) / -rd.y, 0.0);
    highp float t1 = min(ro.y / -rd.y, FAR);
    highp float before = t0;
    highp float stride = (t1 - t0) / float(MARCH);
    // A little jitter a pixel hides the steps.
    highp float s = t0 + stride * 0.5 * hash12(gl_FragCoord.xy + fract(uTime) * 61.0);
    for (int i = 0; i < MARCH; i++) {
      highp vec3 q = ro + rd * s;
      if (q.y < heightAt(q.xz)) {
        hit = true;
        break;
      }
      before = s;
      s += stride;
    }
    if (hit) {
      highp float after = s;
      for (int i = 0; i < REFINE; i++) {
        highp float mid = 0.5 * (before + after);
        highp vec3 q = ro + rd * mid;
        if (q.y < heightAt(q.xz)) after = mid;
        else before = mid;
      }
      // The last stretch as a straight line: where it crosses the coral.
      highp vec3 qa = ro + rd * before;
      highp vec3 qb = ro + rd * after;
      float da = qa.y - heightAt(qa.xz);
      float db = qb.y - heightAt(qb.xz);
      t = mix(before, after, clamp(da / max(da - db, 1e-6), 0.0, 1.0));
    } else {
      t = t1;
      hit = t1 < FAR;
    }
#else
    // Live, no march: read how high the coral stands where the ray
    // crosses its middle height, and go down to that height. Tubes stand
    // up and hide what is behind them nearly as the film's do, for one
    // read (and one more for the picture).
    highp float s = (ro.y - gRelief * 0.5) / -rd.y;
    reef = reefAt((ro + rd * s).xz);
    if (s < FLAT_AT) {
      s = (ro.y - gRelief * reef.r * (1.0 - smoothstep(FLAT_FROM, FLAT_AT, s))) / -rd.y;
      reef = reefAt((ro + rd * s).xz);
    }
    t = min(s, FAR);
    hit = t < FAR;
#endif
  }

  float aPeak = max(peakOf3(uColorA), 0.05);
  float aChroma = (aPeak - min(uColorA.r, min(uColorA.g, uColorA.b))) / aPeak;
  float muted = aChroma > 0.54 ? 0.0 : 1.0;
  // The light closes in on the middle of the picture as a build winds up,
  // the edges sinking toward a fifth, sky and sun too.
  float pool = mix(1.0, 0.18 + 0.92 * exp(-dot(p, p) * (2.0 + 10.0 * build * build)), build);
  // The melody's light, gliding just over the reef.
  highp vec2 ll = camera.lead;
  highp vec3 lead = vec3(ll.x, gRelief * 2.2 + 0.03, ll.y);
  float leadOn = smoothstep(0.15, 0.6, uLead) * (0.6 + 0.4 * uEnergy);

  // The deep: farther is darker, into the shadow colour, until far off
  // the water is lit from behind, so the reef stands in silhouette against
  // it. That light is the cover's own: its anchor (Cobra's sky blue,
  // Levels' gold), or for a muted cover its second colour (a snow white).
  vec3 water = muted > 0.5 ? uColorD : uColorA;
  water *= 0.8 / max(peakOf3(water), 0.05);
  // How light the cover is overall, from its swatches: a pale sunlit sky
  // (Cobra) or a snowfield gets a bright day over the reef, a dark cover a
  // night deep.
  const vec3 LUMA = vec3(0.3, 0.55, 0.15);
  float light = 0.25 * (dot(uColorA, LUMA) + dot(uColorD, LUMA) + dot(uColorE, LUMA) + dot(uColorF, LUMA));
  float day = smoothstep(0.3, 0.55, light) * (1.0 - 0.6 * build);
  float horizon = smoothstep(0.9, FAR, t) * smoothstep(-0.25, -0.02, rd.y) * exp(-max(rd.y, 0.0) * (5.0 - 3.5 * day));
  vec3 deep = uColorDeep * 0.6 * (1.0 - 0.7 * day) + water * (0.1 + 0.25 * day + (0.45 + 0.35 * day) * horizon * horizon);
  // The sun, low and near the middle, dims while a build holds the eye on
  // the spotlight.
  highp vec3 sunDir = normalize(flatFwd + vec3(-dir.y, 0.0, dir.x) * 0.14 * lean + vec3(0.0, 0.035, 0.0));
  // Its disc (the 1024th power) and glow (the 32nd), by squaring.
  highp float sun = max(dot(rd, sunDir), 0.0);
  sun *= sun;
  sun *= sun;
  sun *= sun;
  sun *= sun;
  highp float glow = sun * sun;
  sun = glow * glow;
  sun *= sun;
  sun *= sun;
  sun *= sun;
  sun *= sun;
  deep += (uColorHot * sun * (1.2 + 0.8 * day) + (water * 0.35 + uColorHot * 0.25 * day) * glow) * (0.8 + 0.3 * uBright) * (1.0 - 0.7 * build);
  // Gone into the deep well before the farthest the camera sees: past
  // that, nothing of the reef is worked out.
  float clear = exp(-max(t - 0.25, 0.0) * 1.1) * (1.0 - smoothstep(FAR * 0.55, FAR * 0.85, t));
  vec3 color = deep;
  if (hit && clear > 0.004) {
    highp vec3 q = ro + rd * t;
#ifdef FILM
    reef = reefAt(q.xz);
#endif
    float h = reef.r;
    float food = reef.g;
    vec2 slope = (reef.ba - 0.5) / 1.2 * grid.y * gRelief;
#ifdef FILM
    slope *= standing(q.xz);
#else
    slope *= 1.0 - 0.7 * smoothstep(FLAT_FROM, FLAT_AT * 1.6, t);
#endif
    // Pitted with polyps, so it reads as coral, not plastic.
    // Faded with distance, where they would only fizz.
#ifdef FILM
    // Fainter where the tube turns away (its silhouette) and up close.
    float facing = dot(normalize(vec3(-slope.x, 1.0, -slope.y)), -rd);
    vec2 pits = fbmSlope(rot(0.7) * q.xz * 61.0) * 0.06 * (1.0 - smoothstep(0.25, 1.0, t))
      * smoothstep(0.15, 0.45, facing) * smoothstep(0.05, 0.2, t);
#else
    vec2 pits = vec2(0.0);
#endif
    float body = smoothstep(0.04, 0.4, h);
    vec3 n = normalize(vec3(-slope.x - pits.x * body, 1.0, -slope.y - pits.y * body));
    vec3 sw = colonyAt(q.xz, muted);
    // Each colony a little lighter or darker in patches, richness without a
    // second hue, and no brighter than a white wall can stand under the key.
#ifdef FILM
    sw *= 0.8 + 0.4 * fbm(q.xz * 3.1 + 7.0);
#endif
    sw *= min(1.0, 0.45 / max(dot(sw, vec3(0.3, 0.55, 0.15)), 0.01));
    // The accent the grooves glow in: the cover's strong colour, as bright
    // as it goes, so it pops against a pale reef; a muted cover (a drab
    // anchor) glows in its own hot near-white instead, never a muted colour
    // turned up into one the cover lacks.
    vec3 accent = muted > 0.5 ? uColorHot * 0.6 : uColorA * (0.9 / aPeak);

    // The key light: low, from ahead and to the left, so the tubes catch it
    // on their far sides and throw shadows toward the camera.
    vec3 key = normalize(flatFwd * 0.55 - right * 0.6 + vec3(0.0, 0.55, 0.0));
    float diffuse = max(dot(n, key), 0.0);
    float shadow = 1.0;
#ifdef FILM
    {
      highp vec3 s = q + n * 0.002;
      for (int i = 1; i <= SHADOW; i++) {
        highp vec3 at = s + key * (float(i) * 0.011);
        float above = at.y - heightAt(at.xz);
        shadow = min(shadow, clamp(0.5 + above * 120.0, 0.0, 1.0));
      }
    }
#else
    shadow = 0.55 + 0.45 * smoothstep(0.1, 0.6, h);
#endif
    // The floor between the tubes is the colony's own colour, dim, so a bare
    // patch never shows the cover's straight edges.
    float ao = mix(0.3, 1.0, smoothstep(0.0, 0.7, h));
    // Where the key light doesn't reach, the colony's colour deepens, as
    // gold goes amber, never toward grey (which turns gold olive); a muted
    // cover's greys stay grey.
    vec3 deeper = mix(sw * sw / max(peakOf3(sw), 0.02), sw, muted);
    vec3 albedo = mix(deeper * (0.25 + 0.15 * muted), sw, body);
    vec3 shaded = mix(deeper * (0.25 + 0.15 * muted), deeper, body);
    // Light rippling down through the water onto it (a film's only).
#ifdef FILM
    highp vec2 wq = q.xz * 9.0;
    highp float drift = uTime * 0.6;
    float caustic = abs(sin(wq.x + 1.3 * sin(wq.y * 0.8 + drift))) * abs(sin(wq.y * 1.1 + 1.2 * sin(wq.x * 0.7 - drift * 0.8)));
    caustic = smoothstep(0.55, 1.0, 1.0 - caustic);
#else
    float caustic = 0.3;
#endif

    float exposure = 0.85 + 0.3 * uEnergy + 0.2 * uCueClimax + 0.2 * uChordChange;

    vec3 hv = normalize(key - rd);
    // The 64th power, by squaring.
    float spec = max(dot(n, hv), 0.0);
    spec *= spec;
    spec *= spec;
    spec *= spec;
    spec *= spec;
    spec *= spec;
    spec *= spec;
    float rim = 1.0 - max(dot(n, -rd), 0.0);
    float sheen = rim * rim * rim;
    color = (shaded * ((0.25 + 0.3 * day) * ao + 0.3 * caustic * ao) + albedo * diffuse * shadow * ao) * exposure;
    // Metal: the sky mirrored in it, the water's colour where it faces up
    // and the cover's own white at grazing angles (Fresnel), so a gold reef
    // reads as polished gold and silver, never as brown plastic.
    vec3 bounce = reflect(rd, n);
    float skyward = smoothstep(-0.05, 0.5, bounce.y);
    float fresnel = sheen * rim;
    color += (sw * skyward * (0.18 + 0.2 * day) + uColorHot * fresnel * (0.25 + 0.2 * day)) * ao * body;
    // A tight glint, tighter than the key's diffuse.
    color += uColorHot * spec * spec * shadow * body * (0.6 + 0.5 * uBright);
    color += uColorHot * spec * shadow * body * 0.15;

    // The melody's light, gliding just over the reef.
    vec3 toLead = lead - q;
    float leadNear = 1.0 / (1.0 + dot(toLead, toLead) * 260.0);
    color += sw * leadOn * leadNear * (0.3 + 1.6 * max(dot(n, toLead) * inversesqrt(dot(toLead, toLead)), 0.0)) * ao;

    // Glowing from within, in the accent, down in the grooves (where it
    // lights the dark, never a pale wall): the floor, more as the music
    // fills; the growing edge, flaring on the kick; the tubes' feet, more
    // as a build winds up; the score's coming kicks; the snare's ridge; a
    // landing's shock front. The floor itself stays dark, so the tubes
    // always stand out of it.
    float groove = 1.0 - body;
    float foot = smoothstep(0.0, 0.06, h) * (1.0 - smoothstep(0.08, 0.24, h));
    float edge = foot * smoothstep(0.4, 0.8, food);
    float glowing = groove * (0.02 + 0.3 * caustic * caustic) * (0.25 + 0.75 * uEnergy);
    glowing += foot * (0.12 + 0.18 * uEnergy) * (1.0 + 1.6 * build * build + 1.5 * uHit) + edge * uCoralLook.x * 0.35;
    highp float ahead = dot(q.xz - gFocus, dir) * 1.6;
    // Each coming kick: a band of light across the reef, rolling in toward
    // the camera and reaching it as the kick lands, its attack the band's
    // hard near edge, its decay fading it out behind.
#ifdef FILM
    float coming = hasScore() * smoothstep(0.26, 0.32, score(SCORE_KICK, ahead))
      * smoothstep(-0.5, -0.1, ahead) * smoothstep(2.2, 0.8, ahead);
#else
    float coming = 0.0;
#endif
    glowing += groove * coming * 2.0;
    float ridge = snareRidge(q.xz);
    float crest = gRidge * (1.0 - smoothstep(0.003, 0.008, abs(length(q.xz - gFocus) - gRidgeR)));
    glowing += ridge * 1.6 * groove + crest * 1.2;
    float wave = (length(q.xz - gFocus) - uCueSince * 0.7) * 22.0;
    float front = uCueSince < 60.0 ? exp(-wave * wave) * land : 0.0;
    glowing += front * 0.9 * (0.3 + groove) + groove * landHit * 0.2 * caustic;
    color += accent * min(glowing, 1.1);
    // The snare's ridge and the coming kicks light what they roll over, in
    // its own colour, and glow on its crests in the accent.
    color *= 1.0 + (1.2 * ridge + 1.4 * coming) * body;
    color += accent * (0.6 * ridge + 0.5 * coming) * body;

    // The hats glint on the crests.
    highp vec2 cell = q.xz * grid.y * 1.5;
    float rnd = hash12(floor(cell) + floor(uBeats * 4.0) * 17.0);
    float spark = step(0.9, rnd) * smoothstep(0.3, 0.05, length(fract(cell) - 0.5)) * smoothstep(0.55, 0.85, h);
    color += uColorHot * spark * uHat * 1.6;
    color = mix(deep, color, clear);
  }

  // Marine snow: motes drifting in the water between the camera and the
  // reef, on three depths, so near ones sweep past faster than far ones.
  // The nearest are big soft discs out of focus, the farthest fine points.
  for (int layer = 0; layer < SNOW; layer++) {
    float fl = float(layer);
    float depth = 0.06 + 0.09 * fl * (fl + 1.0);
    highp float along = depth / max(dot(rd, fwd), 0.2);
    if (along > t) break;
    float cells = 16.0 + 10.0 * fl;
    highp vec3 at = ro + rd * along + vec3(0.0, uTime * 0.004, 0.0);
    highp vec3 cell = floor(at * cells);
    // Kept off the cell's walls, so no disc is ever cut straight.
    highp vec3 mote = (cell + 0.3 + 0.4 * vec3(hash12(cell.xy + cell.z * 7.1), hash12(cell.yz + 3.3), hash12(cell.zx - 1.7))) / cells;
    float near = length(at - mote) * cells;
    float shows = step(0.6, hash12(cell.xz * 1.3 + cell.y * 5.7));
    float size = 0.26 - 0.07 * fl;
    color += uColorHot * shows * (smoothstep(size, size * (0.15 + 0.25 * fl), near) * (0.16 + 0.12 * fl) + exp(-near * near * 60.0) * 0.2)
      * (0.6 + 0.8 * uHat);
  }

  // The melody's light itself, a small hot core with a halo.
  highp vec3 toL = lead - ro;
  highp float along = dot(toL, rd);
  if (along > 0.0 && along < t + 0.05) {
    float miss = length(toL - rd * along) / along;
    color += uColorHot * leadOn * (exp(-miss * miss * 2500.0) * 1.6 + exp(-miss * miss * 150.0) * 0.15);
  }

  color *= (1.0 - 0.3 * dot(p, p)) * pool;
  fragColor = vec4(max(color, 0.0), 1.0);
}
