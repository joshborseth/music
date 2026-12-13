// DIORAMA (mesh): the cover raised by its depth into a stage of cut-out
// flats. Comes after diorama.glsl (with `DIORAMA_MESH` defined). Points are
// worked out from `gl_VertexID` alone, with no vertex buffers.
//
// A grid of `COLUMNS` × `ROWS` squares over the cover and far past its
// edges, where the cover goes on as its mirror image, curving away into the
// haze like the walls of a panorama, so the picture is full wherever the
// camera looks. Its squares are larger out there, where nobody sees them
// close. Drawn two ways (the engine picks by `uDioramaShatter`, as this
// does):
//
// - Whole, as triangle strips, one a row of squares, joined by empty
//   triangles: each point is shared by the squares round it.
// - Shattering, as triangles with three points of their own, so each can
//   fly off on its own: the grid is cut into shards, right triangles
//   `SHARD` squares on a side, and every triangle of a shard moves with
//   it. The shards' edges are lit by where each point sits in its shard
//   (`vEdge`).
//
// The relief is cut into four flats by depth (`flats`): the backdrop, the
// middle, the subject, and what stands nearest. A build peels them apart,
// the far ones falling back; a landing blows them apart and springs them
// home. The camera (diorama.rs) orbits slowly; on top of it this file cuts
// to a new shot every four bars (`shot`) with a whip, tightens through a
// build, and punches out wide on the landing.

// Squares across the cover itself, and past each of its edges; how far
// past the edges the grid reaches.
// A film's grid is denser (diorama.rs, `FILM_GRID`, `LIVE_GRID`).
#ifdef FILM
const ivec2 INNER = ivec2(100, 100);
const ivec2 OUTER = ivec2(40, 16);
const int SHARD = 20;
const float SMOOTH = 1.7;
#else
const ivec2 INNER = ivec2(66, 66);
const ivec2 OUTER = ivec2(32, 12);
const int SHARD = 12;
const float SMOOTH = 2.2;
#endif
// The TV cuts its shards from squares twice as large (diorama.rs,
// `Grid::coarse`): they fly apart, nobody reads the relief's fine slopes
// on them, and a quarter of the points cost a quarter as much.
#ifdef FILM
const int COARSE = 1;
#else
const int COARSE = 2;
#endif
const int COLUMNS = INNER.x + 2 * OUTER.x;
const int ROWS = INNER.y + 2 * OUTER.y;
const vec2 BEYOND = vec2(2.4, 1.3);
// The points read the depth `SMOOTH` mip levels down, about one of the
// grid's squares wide: a figure's step into the distance becomes a slope
// a square or two across, which the grid follows smoothly. The pixels
// read it sharp.

// Where grid line `line` (0 to the squares across, each axis) lies on the
// cover: evenly across it, further apart past its edges.
vec2 gridUv(vec2 line) {
  vec2 inner = vec2(INNER);
  vec2 outer = vec2(OUTER);
  vec2 into = (line - outer) / inner;
  vec2 before = -BEYOND + line * BEYOND / outer;
  vec2 after = 1.0 + (line - outer - inner) * BEYOND / outer;
  return mix(mix(before, into, step(outer, line)), after, step(outer + inner + 0.5, line));
}

out highp vec2 vUv;
out vec3 vEdge;
out float vShard;
out float vDepth;
// A film lights each pixel (diorama.frag); the TV lights each point, here,
// and its pixels only mix what the points worked out (diorama.frag says
// what each value is).
#ifdef FILM
out float vOutside;
out vec3 vNormal;
out highp vec3 vPos;
out vec3 vKey;
out highp vec3 vEye;
out vec2 vSpot;
out vec4 vShape;
out vec4 vMusic;
out vec3 vFog;
out float vHaze;
out float vExposure;
// The snare's ring, where it passes, lit.
out float vWave;
#else
out float vLit;
out float vInside;
out vec4 vShine;
out vec3 vAdd;
#endif

// `v` turned `angle` round the unit `axis`.
vec3 turn(vec3 v, vec3 axis, float angle) {
  float c = cos(angle), s = sin(angle);
  return v * c + cross(axis, v) * s + axis * dot(axis, v) * (1.0 - c);
}

// How far past the cover's edges `uv` lies (0 on it).
float outsideOf(vec2 uv) {
  vec2 o = max(abs(uv - 0.5) - 0.5, 0.0);
  return length(o * vec2(1.0, 1.6));
}

// The cover's depth at `uv`, its mirror image past its edges, read very
// smooth out there, where the squares are coarse, so nothing zigzags.
float depthOf(highp vec2 uv) {
  return depthAt(mirrored(uv), mix(SMOOTH, 4.5, smoothstep(0.0, 0.12, outsideOf(uv))));
}

// The relief's height at `uv`: the cover's own depth (`relief` per unit),
// the flats pushed apart by `peel` (the far ones back), and past the
// edges the panorama curving away.
float heightFrom(float d, float o, float relief, float peel) {
  float z = d * relief + peel * (flats(d) - 2.4);
  return z * (1.0 - 0.45 * smoothstep(0.0, 0.4, o)) - 0.55 * o;
}
float heightOf(highp vec2 uv, float relief, float peel) {
  return heightFrom(depthOf(uv), outsideOf(uv), relief, peel);
}

// Shot `i`: yaw, pitch, roll, and zoom; and where it pans (x, y) and which
// way it drifts while it holds (z).
vec4 shotAngles(highp float i) {
  vec2 seed = vec2(i * 1.37 + 0.11, uSeed * 91.0);
  vec4 h = vec4(hash12(seed), hash12(seed + 5.1), hash12(seed + 9.3), hash12(seed + 13.7));
  // Every other shot from the other side, so a cut always swings across.
  float side = mod(i, 2.0) < 0.5 ? -1.0 : 1.0;
  return vec4(side * (0.16 + 0.34 * h.x), (h.y - 0.45) * 0.5, (h.z - 0.5) * 0.16, 0.95 + 0.3 * h.w);
}
vec3 shotPan(highp float i) {
  vec2 seed = vec2(i * 1.37 + 0.11, uSeed * 91.0);
  return vec3(hash12(seed + 17.9) - 0.5, hash12(seed + 23.3) - 0.5, hash12(seed + 29.1) < 0.5 ? -1.0 : 1.0)
    * vec3(0.22, 0.16, 1.0);
}

// A whip from 0 to 1 that overshoots a little and settles.
float whip(float x) {
  x = clamp(x, 0.0, 1.0) - 1.0;
  return 1.0 + 2.2 * x * x * x + 1.2 * x * x;
}

void main() {
  // The grid point, and for a shard's triangle which half of its square
  // it is (0: the lower right, 1: the upper left).
  ivec2 square;
  ivec2 at;
  int half_ = 0;
  if (uDioramaShatter.y > 0.0) {
    int corner = gl_VertexID % 3;
    int triangle = gl_VertexID / 3;
    int index = triangle / 2;
    half_ = triangle - index * 2;
    square = ivec2(index % (COLUMNS / COARSE), index / (COLUMNS / COARSE)) * COARSE;
    at = (half_ == 0
      ? (corner == 0 ? ivec2(0, 0) : (corner == 1 ? ivec2(1, 0) : ivec2(1, 1)))
      : (corner == 0 ? ivec2(0, 0) : (corner == 1 ? ivec2(1, 1) : ivec2(0, 1)))) * COARSE;
  } else {
    int perStrip = 2 * (COLUMNS + 1) + 2;
    int strip = gl_VertexID / perStrip;
    int j = gl_VertexID - strip * perStrip;
    int column = j < 2 * (COLUMNS + 1) ? j / 2 : (j == 2 * (COLUMNS + 1) ? COLUMNS : 0);
    int row = j < 2 * (COLUMNS + 1) ? strip + (j & 1) : strip + 1;
    square = ivec2(column, row);
    at = ivec2(0);
  }
  highp vec2 uv = gridUv(vec2(square + at));

  ivec2 shardSquare = square / SHARD;
  ivec2 local = square - shardSquare * SHARD;
  int shardHalf = local.x > local.y || (local.x == local.y && half_ == 0) ? 0 : 1;
  vec2 f = vec2(local + at) / float(SHARD);
  vEdge = shardHalf == 0
    ? vec3(1.0 - f.x, f.x - f.y, f.y)
    : vec3(1.0 - f.y, f.x, f.y - f.x);

  // THE MUSIC'S SHAPE. Beats since the latest landing; how far into a
  // build (0 outside one); the landing's snap and its longer ring.
  float beat = max(uBeatSeconds, 0.2);
  float since = uCueSince / beat;
  float landed = uCueSince < 90.0 ? clamp(uCueLanded, 0.0, 1.0) : 0.0;
  float punch = landed * exp(-since * 1.6);
  float ring = landed * exp(-since * 0.35);
  float build = uCueIn < 60.0 ? clamp(uCueBuild, 0.0, 1.0) : 0.0;
  build = max(build, 0.6 * clamp(uTension, 0.0, 1.0));
  float wound = build * build;
  float fuller = clamp(0.5 * uIntensity + 0.5 * uEnergy, 0.0, 1.0);

  // How far the flats stand apart: a little in a verse, more in a chorus,
  // pulled wide through a build, blown apart on the landing and sprung
  // home with a wobble.
  float spring = punch * (0.55 + 0.45 * cos(since * 5.0));
  float peel = 0.03 + 0.07 * fuller + 0.3 * wound + 0.55 * spring + 0.45 * uSnare;
  float relief = RELIEF * (1.0 + 0.6 * uBass + 0.25 * punch);

  // The relief.
  float o = outsideOf(uv);
  float outside = smoothstep(0.0, 0.08, o);
  float own = depthOf(uv);
  vDepth = own;
  float z = heightFrom(own, o, relief, peel);
  // The slope, for the light, a few texels each way (the depth comes in
  // 256 steps: read closer, its slopes would come out in bands). Lit as if
  // barely peeled: the flats' steps show as parallax, not as bands of shade.
  const float E = 5.0 / 256.0;
  float shade = 0.15 * peel;
#ifdef FILM
  float across = heightOf(uv + vec2(E, 0.0), relief, shade) - heightOf(uv - vec2(E, 0.0), relief, shade);
  float up = heightOf(uv + vec2(0.0, E), relief, shade) - heightOf(uv - vec2(0.0, E), relief, shade);
  // Where the relief steps sheer (a thin figure, a trumpet, standing far
  // out of the sky), it sinks part of the way toward the depth round it, so
  // a thin thing stands out as a low cut-out, not drawn out into a tube.
  float sheer = smoothstep(0.6, 2.0, length(vec2(across, up)) / (2.0 * E) / max(relief, 0.1));
  float round_ = depthAt(mirrored(uv), 5.0);
  z = mix(z, heightFrom(round_ + 0.35 * (own - round_), o, relief, peel), sheer * (1.0 - outside));
#else
  // The TV reads two neighbours, not four.
  float here = 2.0 * heightFrom(own, o, relief, shade);
  float across = 2.0 * heightOf(uv + vec2(E, 0.0), relief, shade) - here;
  float up = 2.0 * heightOf(uv + vec2(0.0, E), relief, shade) - here;
#endif
  vec3 normal = normalize(vec3(-across / (2.0 * E), -up / (2.0 * E), 1.0));

  // Each flat with its own part of the music: the nearest jumps at you
  // with the kick, the middle swells with the bass, and the snare sends a
  // ring out through the whole relief from the middle of the picture.
  float layer = flats(own) * (1.0 - outside);
  float near = smoothstep(2.4, 3.0, layer);
  float middle = smoothstep(0.6, 1.2, layer) * (1.0 - smoothstep(1.8, 2.6, layer));
  float r = length((uv - 0.5) * 2.0);
  float front = (r - (1.0 - uSnare) * 1.8) * 4.0;
  float wave = uSnare * exp(-front * front);
  float subject = smoothstep(1.2, 2.2, layer);
  // The score's coming kicks roll forward through the flats: each bumps
  // as a kick that many beats off passes its depth, the nearest on it.
  highp float ahead = (1.0 - own) * 2.0 * beat;
  float coming = score(SCORE_KICK, ahead) * hasScore() * (1.0 - outside);
  // The kick moves the flats only a little each (the camera does the
  // rest): pushed further, a figure's sides would stretch like rubber. The
  // bass swells the foundation, the bottom of the picture rising at you.
  float foundation = (1.0 - smoothstep(0.0, 0.55, uv.y)) * (1.0 - smoothstep(0.0, 0.6, o));
  z += 0.28 * uHit * subject + 0.12 * uHit * near + 0.4 * uBass * middle
    + 0.5 * uBass * foundation + 0.45 * wave * (1.0 - outside) + 0.12 * coming;
  highp vec3 position = vec3(uv * 2.0 - 1.0, z);

  // The shatter.
  float shatter = uDioramaShatter.y;
  float flying = 0.0;
  if (shatter > 0.0) {
    int id = shardSquare.y * 64 + shardSquare.x;
    highp vec2 seed = vec2(float(id), float(shardHalf) * 7.3 + uSeed * 13.0);
    vec3 random = vec3(hash12(seed), hash12(seed + 3.1), hash12(seed + 5.7));
    float t = uDioramaShatter.x;
    float out_ = smoothstep(0.0, 0.07 + 0.05 * random.x, t);
    float home = smoothstep(0.15 + 0.3 * random.y, 0.55 + 0.4 * random.y, t);
    home = home * home * (3.0 - 2.0 * home);
    flying = shatter * out_ * (1.0 - home);
    vec2 corner = vec2(shardSquare * SHARD);
    highp vec2 middleUv = gridUv(corner + (shardHalf == 0 ? vec2(2.0, 1.0) : vec2(1.0, 2.0)) / 3.0 * float(SHARD));
    float middleDepth = depthOf(middleUv);
    vec3 centre = vec3(middleUv * 2.0 - 1.0, heightFrom(middleDepth, outsideOf(middleUv), relief, peel));
    vec3 away = normalize(vec3(centre.xy * 0.8 + (random.xy - 0.5) * 1.2, 0.5 + 0.6 * random.z));
    vec3 axis = normalize(random - 0.5 + 1e-3);
    float burst = 0.25 + 0.9 * middleDepth;
    float spin = flying * (1.0 + 4.0 * random.y) * burst * (random.x < 0.5 ? -1.0 : 1.0);
    float reach = flying * (0.2 + 0.6 * random.z) * burst;
    position = centre + turn(position - centre, axis, spin) + away * reach
      - vec3(0.0, 0.45 * flying * flying * random.x, 0.0);
    normal = turn(normal, axis, spin);
  }
  vShard = flying;

  // THE SHOT, on top of diorama.rs's camera. Every four bars a new one,
  // swung in with a whip from the last; while it holds, the camera flies
  // slowly into the picture and drifts round. A build takes over: square
  // on, tighter and tighter, rolling as it winds up, shaking in its last
  // beat. The landing snaps out wide and low, the stage blown apart.
  highp float barStart = uBeats - clamp(uBar, 0.0, 1.0) * 4.0;
  highp float bar = floor(barStart / 4.0 + 0.5);
  highp float phrase = floor(bar / 4.0);
  float into = (mod(bar, 4.0) + clamp(uBar, 0.0, 1.0)) / 4.0;
  float swing = whip(into * 16.0 / 0.45);
  vec4 before = shotAngles(phrase - 1.0);
  vec4 now = shotAngles(phrase);
  vec3 panBefore = shotPan(phrase - 1.0);
  vec3 panNow = shotPan(phrase);
  vec4 angles = mix(before, now, swing);
  vec3 pan = mix(panBefore, panNow, swing);
  float hold = mix(1.0, into, swing);
  float calm = 0.55 + 0.45 * fuller;
  angles.xyz *= calm;
  angles.x += pan.z * 0.16 * (hold - 0.5) * calm;
  float dolly = 0.22 * hold;
  // The build.
  float shake = step(uCueIn, beat) * build;
  vec4 tight = vec4(angles.x * 0.25, -0.04, sign(now.z + 1e-3) * 0.14 * wound, angles.w + 0.08 * wound);
  angles = mix(angles, tight, smoothstep(0.0, 0.5, build));
  angles.xy += shake * 0.012 * vec2(sin(uTime * 61.0), cos(uTime * 47.0));
  dolly += 0.1 * wound;
  pan.xy *= 1.0 - build;
  // The landing.
  angles.y += 0.28 * ring;
  angles.x -= 0.2 * ring * pan.z;
  angles.w *= 1.0 - 0.28 * punch;
  dolly -= 0.3 * punch;
  // The kick dollies in a little; the snare snaps the roll, left then right.
  dolly += 0.28 * uHit;
  angles.w *= (1.0 + 0.14 * uHit) * (1.0 + 0.12 * fuller);
  float snareSide = mod(floor(uBeats * 0.5), 2.0) < 0.5 ? -1.0 : 1.0;
  angles.z += 0.12 * uSnare * snareSide;
  angles.x += 0.12 * uSnare * snareSide;
  // The groove: the bass rocks the camera side to side, a swing every two
  // beats as deep as the bass is loud; the lead lifts and lowers it with
  // the melody's pitch.
  angles.x += 0.15 * uBass * sin(uBeats * PI) * (1.0 - build);
  angles.y += 0.08 * uLead * (uMelody - 0.5) * 2.0;

  // The world turned and moved for the shot (the camera's move, seen from
  // it), round a point in the relief.
  const vec3 PIVOT = vec3(0.0, 0.0, 0.3);
  vec3 axisY = vec3(0.0, 1.0, 0.0);
  vec3 axisX = vec3(1.0, 0.0, 0.0);
  vec3 moved = turn(turn(position - PIVOT, axisY, angles.x), axisX, angles.y) + PIVOT
    + vec3(0.0, 0.0, dolly);
  gl_Position = uDioramaView * vec4(moved, 1.0);
  // The lens: zoom, roll, and pan on the picture itself.
  float aspect = uRes.x / max(uRes.y, 1.0);
  vec2 clip = gl_Position.xy * vec2(aspect, 1.0);
  clip = rot(-angles.z) * clip * angles.w;
  gl_Position.xy = clip / vec2(aspect, 1.0) + pan.xy * gl_Position.w;
  vUv = uv;
  // The eye, in the relief's own frame: the shot's move undone.
  vec3 eye = uDioramaEye.xyz - vec3(0.0, 0.0, dolly) - PIVOT;
  eye = turn(turn(eye, axisX, -angles.y), axisY, -angles.x) + PIVOT;

  // THE KEY LIGHT: each part of the song from its own side, swinging with
  // the lead melody so the shadows follow the tune, low and raking through
  // a build, and thrown to the other side on a landing.
  float sideOf = hash12(vec2(uSection * 3.1 + 0.7, uSeed * 17.0)) * TAU;
  highp float sway = 0.3 * sin(uBeats * TAU / 32.0);
  // The lead swings it to and fro over four beats, as far as the lead
  // stands out, and its pitch sets where it swings round.
  float az = sideOf + 3.0 * (uMelody - 0.5) * step(0.05, uLead) + sway + 2.2 * ring
    + 1.1 * uLead * sin(uBeats * TAU * 0.25);
  float rake = 0.75 + 0.6 * wound + 0.5 * ring;
  vec3 L = normalize(vec3(cos(az) * rake, 0.35 + sin(az) * rake * 0.7, 1.0));
  // Constant over the relief: how high a unit of depth stands and how far
  // the flats peel apart (for the pixels' shadows), the light's strength,
  // and where the lead's spotlight lies on the relief: across by the
  // melody's pitch, sweeping to and fro every four beats.
  float key = 1.0 + 0.35 * fuller + 0.5 * punch;
  vec2 spotAt = vec2(mix(-0.6, 0.6, uMelody) + 0.45 * sin(uBeats * TAU * 0.5), 0.1 + 0.35 * cos(uBeats * TAU * 0.25));

  // How much to open up for a dark cover, and how black-and-white it is.
  float exposure = uDioramaCover.x;
  float mono = uDioramaCover.y;

  // The haze: the far flats sink into the deep color, and the panorama
  // past the cover's edges fades into the backdrop.
  float distance_ = length(eye - position);
  float haze = 0.28 * (1.0 - own) * (1.0 - own) * (1.0 - outside) * (1.0 - 0.6 * flying);
  haze = max(haze, smoothstep(2.8, 6.5, distance_));
  haze = max(haze, 0.15 * outside + 0.55 * smoothstep(0.2, 1.6, o));
  // The backdrop's color, only where the panorama fades into it.
  vec3 fog = vec3(0.0);
  if (o > 0.0) {
    highp vec2 screen = gl_Position.xy / max(gl_Position.w, 1e-3);
    fog = dioramaSky(vec2(screen.x * aspect, screen.y) * 0.5, uDioramaEye.w);
  }
#ifdef FILM
  vOutside = outside;
  vNormal = normal;
  vPos = position;
  vKey = L;
  vEye = eye;
  vSpot = spotAt;
  vShape = vec4(relief, peel, key, mono);
  vMusic = vec4(uLead, wound, punch, uHat);
  vFog = fog;
  vHaze = haze;
  vExposure = exposure;
  vWave = wave * (1.0 - outside);
#else
  // THE LIGHT, at the point (diorama.frag does the same at each pixel of a
  // film, with the relief's shadows): the key, wrapped so a figure reads
  // round; the lead's spotlight; the fill; the chrome's studio; the glint;
  // the rim.
  vec3 V = normalize(eye - position);
  vec3 n = normal;
  float diffuse = clamp((dot(n, L) + 0.35) / 1.35, 0.0, 1.0);
  float pool = smoothstep(0.45, 0.1, length((position.xy - spotAt) * vec2(0.8, 1.0)));
  float spot = pool * (1.3 * uLead + 0.4 * wound);
  float ambient = (0.4 + 0.1 * n.z) * (1.0 - 0.2 * wound) * (1.0 - 0.45 * uLead * (1.0 - pool));
  vec3 bounce = reflect(-V, n);
  float horizon = 0.1 + 0.25 * uBass - 0.15 * wound + 0.12 * sin(bounce.x * 2.5 + spotAt.x * 2.0);
  float studio = 0.18 + 0.4 * smoothstep(-0.6, 0.8, bounce.y) + 0.32 * exp(-abs(bounce.y - horizon) * 5.0)
    + 0.6 * spot;
  // No `pow`, which the TV's GPU pays for: powers by squaring.
  float toward = max(dot(bounce, L), 0.0);
  toward *= toward;
  studio += 0.35 * toward * toward * toward;
  float facing = max(dot(n, normalize(L + V)), 0.0);
  facing *= facing;
  facing *= facing;
  facing *= facing;
  float edgeOn = 1.0 - max(dot(n, V), 0.0);
  // What the haze leaves of the color, and the opening up for a dark cover,
  // go into every light.
  float gain = (1.0 - haze + haze * mix(0.3, 0.42, outside)) * exposure;
  float inside = 1.0 - outside;
  float flatness = smoothstep(0.3, 0.6, n.z);
  // No fill's hue on the TV (a film's greys take the cover round them):
  // the cover's own color, lit.
  vLit = (key * 0.62 * diffuse + spot * (0.5 + 0.5 * diffuse) + ambient) * gain;
  vInside = inside;
  vShine = vec4(
    0.84 * facing * facing * key * flatness * gain,
    (edgeOn * edgeOn * edgeOn * (0.3 + 0.7 * punch + 2.0 * uSnare) * flatness + 1.2 * wave * inside) * gain,
    0.55 * smoothstep(0.7, 0.92, 1.0 - n.z) * inside,
    studio * (0.75 + 0.35 * key) * gain);
  vec3 glowHue = uColorA / max(peakOf3(uColorA), 0.05);
  vAdd = fog * outside * haze * exposure + (glowHue * 0.04 + uColorA * 0.02)
    * (0.6 + 0.4 * key) * clamp((exposure - 1.0) * 1.6, 0.0, 1.0) * exposure;
#endif
}
