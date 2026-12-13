// MANDALA: an endlessly blooming kaleidoscope spun from the cover and the
// song's own waveform by feedback. Each frame the last one is read back
// through an N-fold mirror, drawn a little larger and turned a hair, and
// re-tinted a step along the palette, so what is drawn near the middle
// flows outward and repeats itself into lace, each ring out one colour
// further on.
//
// New light each frame: the cover itself folded through the mirrors into
// the medallion at the middle, the waveform bent into a ring around it,
// spectrum ticks, and an outer ring the kicks still to come (from the
// score) arrive from, closing in on the middle as each is heard. Sparks
// ride the rings and the petal tips (`mandala_sparks.vert`).
//
// The kick sends a shock ring out through the whole lace and pushes the
// outer tips out hardest; the snare snaps the mirrors half a petal round
// and doubles the petals; the hats strike sparks on the tips; the bass
// thickens the ring and wobbles the warp; the melody turns the mandala; a
// chord change sends a new colour out from the middle. A build steps the
// petals up a fold count a bar, spins faster, pulls the rings in on each
// beat of its last bar and heats toward the cover's hot colour; only the
// last beat goes dark. The landing throws lace to the frame's edges on a
// hot ground in the cover's colour. A stop freezes it.
//
// The gain is held three ways, so it neither whites out nor dies: faint
// haze and broad lit fields fade faster than lines, a colour past white
// is scaled back by its brightest channel, and each ring is re-tinted
// toward its palette colour rather than added to; dim lace sinks toward
// the deep violet shadow, never brown. A film also sharpens the lace
// every frame, which keeps it crisp.
//
// The alpha channel is the scene's own memory: the palette step each
// pixel's lace has reached, and in the corner pixels, the chord and snare
// counts.

const highp vec2 MANDALA_CENTRE = vec2(0.08, 0.015);

// A build under way: 0 until eight seconds out, 1 at the landing.
float mandalaPull() {
  return smoothstep(8.0, 0.5, uCueIn) * step(uCueIn, 98.0);
}

// A landing just now, by its size: 1 on its frame, gone in a second.
float mandalaBurst() {
  return uCueLanded * smoothstep(1.0, 0.0, uCueSince);
}

// 6, 8 or 12 petals by the seed. A build doubles them in each of its
// last three bars (6, 12, 24); a landing adds half again for two bars.
// (The snare doubles only the corona's, `main`.)
float mandalaFolds() {
  float pick = fract(uSeed * 7.31);
  float n = pick < 0.34 ? 6.0 : (pick < 0.67 ? 8.0 : 12.0);
  float barsLeft = uCueIn / (4.0 * uBeatSeconds);
  float steps = step(uCueIn, 98.0) * clamp(4.0 - ceil(barsLeft), 0.0, 2.0);
  n *= exp2(steps);
  n += floor(n * 0.5) * uCueLanded * step(uCueSince, 8.0 * uBeatSeconds);
  return n;
}

// The snares counted so far (eighths, kept in a corner pixel): each turns
// the mirrors half a petal.
float mandalaSnares() {
  return texelFetch(uPrev, ivec2(2, 0), 0).a;
}

// How far the mandala is turned: slowly with time, with the melody's
// height, and half a petal for every snare.
highp float mandalaTurn(float n, float snares) {
  return uSeed * 9.0 + uSceneTime * 0.015 + uMelody * uLead * 0.9 + floor(snares * 8.0 + 0.5) * PI / n;
}

// `p` folded into the first half-petal (mirrored), keeping its turn;
// `across` says where across the half-petal it was, 0 at a mirror to 1
// at the next.
highp vec2 kaleido(highp vec2 p, float n, highp float turn, out float across) {
  highp float a = atan(p.y, p.x) + turn;
  highp float w = TAU / n;
  a = mod(a, w);
  a = min(a, w - a);
  across = a / (0.5 * w);
  a -= turn;
  return length(p) * vec2(cos(a), sin(a));
}

// The seed ring's radius: larger with the bass and the energy.
float mandalaRing() {
  return 0.12 + 0.02 * uBass + 0.015 * uEnergy;
}

// Where the kick's shock ring is: out from the seed ring as the hit fades.
float mandalaShock() {
  return mandalaRing() + 1.1 * (1.0 - uHit);
}

// THE CORONA's rings: each a growth of this much out from the last,
// starting at this radius.
const float CORONA_GROWTH = 1.75;
const float CORONA_START = 0.13;

// The corona's flow outward, in rings (0 to 6, kept in two corner pixels
// at sixteen bits, so it moves exactly as the lace does).
float mandalaFlow() {
  return 6.0 * (texelFetch(uPrev, ivec2(4, 0), 0).a + texelFetch(uPrev, ivec2(5, 0), 0).a / 255.0);
}

#ifndef LAYER

highp vec2 toUv(highp vec2 q) {
  return (q + MANDALA_CENTRE) * uRes.y / uRes + 0.5;
}

void main() {
  highp vec2 p = centered() - MANDALA_CENTRE;
  float r = length(p);
  float fresh = step(uSceneTime, 0.05);
  float frames = clamp(uDt * 60.0, 0.5, 3.0);
  float pull = mandalaPull();
  float burst = mandalaBurst();
  // The engine closes an iris over a build's last beat: the scene stays
  // rich and wound up under it, never drained.
  float lastBeat = 0.0;
  float lastBar = step(uCueIn, 4.0 * uBeatSeconds) * pull;
  float calm = 1.0 - clamp(uIntensity * 0.6 + uEnergy * 0.5, 0.0, 1.0);

  // The counts kept in the bottom-left pixels' alpha: chords, then the
  // last frame's chord change, snares, the last frame's snare.
  float chords = texelFetch(uPrev, ivec2(0, 0), 0).a * (1.0 - fresh);
  float lastChord = texelFetch(uPrev, ivec2(1, 0), 0).a;
  float snares = mandalaSnares() * (1.0 - fresh);
  float lastSnare = texelFetch(uPrev, ivec2(3, 0), 0).a;
  float chordOnset = step(0.6, uChordChange) * step(lastChord, 0.5);
  float snareOnset = step(0.45, uSnare) * step(lastSnare, 0.3);
  float seedPhase = fract((floor(chords * 4.0 + 0.5) + chordOnset) / 4.0);
  snares = fract((floor(snares * 8.0 + 0.5) + snareOnset) / 8.0);

  float n = mandalaFolds();
  highp float turn = mandalaTurn(n, snares);

  // THE READ: the last frame through the fold, drawn a little larger (so
  // the lace flows out, the outer tips hardest on the kick), turned, and
  // wobbled with the bass.
  float x;
  highp vec2 q = kaleido(p, n, turn, x);
  // Quiet songs flow on the voice and the melody, not only the drums.
  float sing = max(uEnergy, 0.55 * uLead + 0.35 * uBright);
  float growBase = 0.004 + 0.016 * sing * sing + 0.06 * burst + 0.02 * uDrop;
  float growKick = 0.05 * uHit * uHit * (0.3 + 1.4 * uIntensity * uIntensity);
  // Through a build, the lace is pulled back in instead, faster near the
  // end, and in a step on each beat of the last bar.
  float growPull = -0.004 - 0.015 * pull * pull - 0.05 * lastBar * onBeat(8.0);
  float grow = mix(growBase + growKick * (0.3 + 1.2 * r), growPull, pull);
  // The corona flows with the lace, by its zoom at a middle radius.
  float growMid = mix(growBase + growKick * 0.72, growPull, pull);
  float flow = mod(mandalaFlow() * (1.0 - fresh)
    + log(1.0 + growMid * frames) / log(CORONA_GROWTH) * (1.0 - uStop), 6.0);
  highp float spin = (0.0015 + 0.009 * uEnergy * uEnergy) * (1.0 - 2.0 * step(0.01, pull)) * (1.0 + 4.0 * pull * pull + 2.0 * uDrop)
    + 0.025 * uSnare * uSnare * (1.0 - pull);
  float wob = 1.0 + (0.003 + 0.012 * uBass) * sin(r * 45.0 - uDrive * 3.0 + x * 4.0);
  q = rot(spin * frames * (1.0 - uStop)) * q;
#ifdef FILM
  // Petals grown, not stamped: the fold itself drifts on slow noise.
  q += (fbm2(q * 5.0 + vec2(uDrive * 0.05, uSeed * 13.0)) - 0.5) * 0.004 * (1.0 + 2.0 * uBass) * (1.0 - uStop);
#endif
  q *= mix(wob / (1.0 + grow * frames), 1.0, uStop);
  highp vec2 uv = toUv(q);
  vec3 prev = texture(uPrev, uv).rgb;
#ifdef FILM
  // Sharpen against the pixels around: lines stay lines instead of
  // blurring into fields. Three pixels out, so the lines it keeps are a
  // few pixels wide and don't shimmer.
  highp vec2 t = 3.0 / uRes;
  vec3 around = 0.25 * (texture(uPrev, uv + vec2(t.x, 0.0)).rgb + texture(uPrev, uv - vec2(t.x, 0.0)).rgb
    + texture(uPrev, uv + vec2(0.0, t.y)).rgb + texture(uPrev, uv - vec2(0.0, t.y)).rgb);
  float sharp = peakOf3(prev);
  prev *= max(sharp + 0.5 * (1.0 - uStop) * (sharp - peakOf3(around)), 0.0) / max(sharp, 1e-3);
  // How lit the lace is around here, wider: a field, not a filament.
  highp vec2 w8 = 7.0 / uRes;
  float spread = 0.5 * (peakOf3(texture(uPrev, uv + w8).rgb) + peakOf3(texture(uPrev, uv - w8).rgb));
#else
  // The TV sharpens against one pixel, two along the diagonal.
  highp vec2 t = 2.0 / uRes;
  float sharp = peakOf3(prev);
  float spread = peakOf3(texture(uPrev, uv + t).rgb);
  prev *= max(sharp + 0.5 * (1.0 - uStop) * (sharp - spread), 0.0) / max(sharp, 1e-3);
#endif
  float phase = texelFetch(uPrev, ivec2(clamp(uv, 0.0, 1.0) * (uRes - 1.0)), 0).a;
  prev *= 1.0 - fresh;

  // RE-TINT: toward the palette colour this ring has reached, at its own
  // brightness; dim lace sinks toward the deep violet shadow instead of a
  // dark (brown, olive) shade of its hue. A build heats it toward the
  // cover's hot colour.
  float level = peakOf3(prev);
  // A palette step per generation out: by how far the lace moved, so
  // the rings out are other colours however fast it flows.
  float step_ = (0.004 + 1.8 * abs(grow) + 0.02 * pull) * frames;
  float at = fract(phase + step_ * (1.0 - uStop));
  vec3 hue = pal(at);
#ifdef FILM
  // Iridescent where the lace is bright: oil on water along the threads.
  hue = mix(hue, film(at * 3.0 + level), 0.3 * smoothstep(0.3, 0.9, level));
#endif
  // (toward the cover's colour at full saturation, never a pale tint)
  vec3 coverHue = (uColorA - min(uColorA.r, min(uColorA.g, uColorA.b))) / max(peakOf3(uColorA) - min(uColorA.r, min(uColorA.g, uColorA.b)), 0.05);
  hue = mix(hue, coverHue, 0.6 * pull * pull);
  // Low light is violet whatever the cover (a cover's deep colour can be
  // olive), leaning a little toward it.
  vec3 violet = mix(vec3(0.55, 0.15, 1.0), uColorDeep / max(peakOf3(uColorDeep), 0.02), 0.2);
  vec3 tinted = mixVivid(violet, hue, smoothstep(0.12, 0.55, level)) * min(level, 1.0);
  vec3 color = mix(prev, tinted, min(0.25 * frames, 1.0) * (1.0 - uStop));
  // The decay: long, deep lace when wild, short when calm; drained on a
  // build's last beat.
  float keep = mix(0.93, 0.965, uIntensity);
  // Out where the lace has spread thin, it lasts longer.
  // Out past the rings, trails die sooner: deep shadow, not hatching.
  keep = mix(keep, 0.92, smoothstep(0.5, 0.85, r));
  keep = mix(keep, 0.8, lastBeat);
  // Faint haze dies faster than the filaments, so the cracks stay deep,
  keep *= mix(0.95 + 0.03 * calm, 1.0, smoothstep(0.02, 0.25, level));
  // and a broad lit field fades faster than a line with dark around it:
  // the gain held by the local brightness, so it never washes out.
  keep *= 1.0 - 0.18 * smoothstep(0.1, 0.4, min(spread, level));
  // A stop holds the frame whole.
  color *= mix(pow(keep / (1.0 + 0.25 * level * level), frames), 1.0, uStop);
  // A step down as well: in eight bits, a slow fade alone stalls on the
  // low values and leaves a flat haze.
  color = max(color - (1.0 - uStop) * 0.6 / 255.0, 0.0);

  // THE KICK'S SHOCK: a ring running out through the whole lace as the
  // hit fades, lighting what it crosses.
  float ds = (r - mandalaShock()) / (0.012 + 0.025 * r);
  float shock = exp(-ds * ds) * smoothstep(0.02, 0.3, uHit) * (1.0 - uStop);
  color *= 1.0 + (0.4 + 0.8 * uEnergy * uEnergy) * shock;

  // NEW LIGHT, in the seed's colour, white-hot at its core.
  vec3 seed = pal(seedPhase);
  float px = 1.0 / uRes.y;
  float ringR = mandalaRing();
  float wave_ = wave(x * 0.5 + 0.25);
  float d = abs(r - ringR - 0.03 * wave_ * (0.5 + uEnergy));
  float thick = px * (3.0 + 4.0 * uBass);
  float ring = exp(-d * d / (thick * thick));
  highp float sixteenth = fract(uBeats * 4.0);
  // (A quiet song's voice keeps the seed ring lit: its thin hot point.)
  float pulse = exp(-sixteenth * 10.0) * (0.35 + 0.65 * uHat) + uHit + 0.6 * calm * sing;
  // Spectrum ticks just outside it: spokes that the spin bends into
  // spirals, which the mirrors cross into a lattice. The snare throws
  // them far out.
  float tickR = ringR + 0.04;
  float band = spectrum(x);
  float spokes = 3.0 + floor(fract(uSeed * 3.7) * 3.0);
  float tick = smoothstep(0.14, 0.0, abs(fract(x * spokes) - 0.5)) * step(tickR, r) * step(r, tickR + 0.01 + 0.08 * band + 0.3 * uSnare);
  // The kicks to come, from the score, arriving from the outer ring: each
  // closes in on the seed ring and reaches it as it is heard. Without a
  // score, the outer ring pulses on the beat.
  float outerR = 0.48 + 0.04 * wave_;
  float coming = 0.0;
  float kickRows = hasScore() * step(0.3, uDrums);
#ifdef FILM
  const int KICKS = 3;
#else
  const int KICKS = 1;
#endif
  float speed = (outerR - ringR) / (float(KICKS) * uBeatSeconds);
  for (int i = 0; i < KICKS; i++) {
    if (kickRows < 0.5 || r > outerR + 0.02) break;
    float ahead = (float(i) + 1.0 - fract(uBeats)) * uBeatSeconds;
    float kick = smoothstep(0.3, 0.9, score(SCORE_KICK, ahead));
    float dk = abs(r - ringR - ahead * speed - 0.01 * wave_) / (thick * 1.2);
    coming += kick * exp(-dk * dk) * (0.6 + 0.6 * uEnergy);
  }
  float dout = abs(r - outerR) / thick;
  float outer = exp(-dout * dout) * (0.25 + 0.5 * mix(onBeat(6.0), pulse, kickRows)) * (0.2 + 0.9 * uEnergy * uEnergy);
  // THE COUNTDOWN: from four bars out, one bright ring enters from the
  // frame's edge on each beat and reaches the medallion two beats later,
  // white-hot and thick, brighter as the landing nears.
  float edge = 0.0;
  float beatsLeft = uCueIn / uBeatSeconds;
  if (beatsLeft < 16.0 && uCueIn < 98.0) {
    for (int i = 0; i < 2; i++) {
      float ahead = fract(beatsLeft) + float(i);
      float rr = ringR + (1.0 - ringR) * ahead / 2.0;
      float de = abs(r - rr - 0.01 * wave_) / (px * 7.0);
      edge += exp(-de * de) * (1.0 - 0.4 * ahead / 2.0) * (0.9 + 1.2 * smoothstep(16.0, 0.0, beatsLeft));
    }
    edge *= 1.0 - lastBeat * 0.6;
    // and the rings that arrived in the last bar stack round the
    // medallion, one more each beat: the count down, in any one frame.
    float arrived = clamp(4.0 - ceil(beatsLeft), 0.0, 3.0);
    float stackD = r - ringR - 0.012;
    float slotI = floor(stackD / 0.018);
    float slotU = fract(stackD / 0.018);
    edge += step(0.0, stackD) * step(slotI, arrived - 1.0) * smoothstep(0.15, 0.3, slotU) * smoothstep(0.85, 0.7, slotU) * 1.2;
  }
  float light = ring * pulse + tick * (0.3 + 0.6 * band) + coming + outer + edge;
  light *= 1.0 - 0.7 * uStop * (1.0 - smoothstep(ringR - 0.02, ringR, r) * smoothstep(ringR + 0.03, ringR, r));
  color += seed * light + uColorHot * max(light - 0.6, 0.0) + seed * shock * (0.1 + 0.5 * uEnergy * uEnergy)
    + uColorHot * edge * 0.8;

  // THE CORONA: the cover again in every ring out from the medallion,
  // each folded once more than the one inside it (n, half again, twice),
  // each a different window on the artwork and turned its own way with
  // the melody, flowing outward exactly as the lace does (inward through
  // a build). Its darks stay black and its lights keep the cover's own
  // colours, graded vivid (a grey cover is lit in the palette), so the
  // lace is visibly the cover, and two covers make two mandalas. Each
  // ring is lit by its own band of the spectrum, so a song without drums
  // still fills the frame and moves with the voice.
  highp float lr = log(max(r, 1e-3) / CORONA_START) / log(CORONA_GROWTH) - flow;
  float k = floor(lr);
  float u = fract(lr);
  float k6 = mod(k, 6.0);
  float nk = n * (1.0 + 0.5 * mod(k, 3.0)) * (1.0 + step(0.3, uSnare));
  // Never so many that a petal is under 30 pixels across at the ring's
  // inner edge: past that, mirrors only alias into a flat colour.
  highp float rIn = CORONA_START * pow(CORONA_GROWTH, k + flow);
  nk = min(nk, max(2.0 * floor(rIn * uRes.y * PI / 60.0), 4.0));
  // Each part of the song pairs its own hues and windows on the cover, so
  // a chorus comes back as itself and doesn't look like the verse.
  float part = hash12(vec2(uSection, 3.7));
  // Each snare shears the rings: odd ones a half-petal one way, even
  // ones the other, in one frame.
  float side = 2.0 * mod(k, 2.0) - 1.0;
  highp float tk = turn + side * (0.5 * uMelody * uLead + 0.02 * uSceneTime + floor(snares * 8.0 + 0.5) * PI / nk) + k6 * 0.9;
  float across;
  kaleido(p, nk, tk, across);
  // Inner rings show a small piece of the artwork, large and bold; the
  // outer ones more of it, finer, out at the tips.
  highp float ringW = r * (1.0 - 1.0 / CORONA_GROWTH) * uRes.y;
  float span = clamp(ringW / 500.0, 0.18, 0.6);
  // and every four bars the rings move on to another part of the artwork,
  // so a long groove keeps changing.
  float phrase = floor(uBeats / 16.0);
  highp vec2 window = vec2(fract(k6 * 0.37 + uSeed + part + phrase * 0.29), fract(k6 * 0.61 + uSeed * 2.3 + phrase * 0.17)) * (1.0 - span);
  highp vec2 cc = window + vec2(across, u) * span;
  vec3 raw = cover(cc);
  float lum = dot(raw, vec3(0.3, 0.55, 0.15));
  float chroma = peakOf3(raw) - min(raw.r, min(raw.g, raw.b));
  vec3 ringHue = pal(seedPhase + k6 * 0.17 + part);
#ifdef FILM
  vec3 art = mix(glowIn(clamp(lum * 1.3, 0.0, 1.0), ringHue),
    saturate3(raw, 1.8) / max(peakOf3(raw), 0.2), smoothstep(0.06, 0.25, chroma));
#else
  // The TV grades it in one step: a grey cover's light in the ring's hue.
  vec3 art = mix(ringHue * min(lum * 1.3, 1.0), (raw * 1.8 - 0.8 * lum) / max(peakOf3(raw), 0.2), smoothstep(0.06, 0.25, chroma));
#endif
  // Lace with holes: what stands out from the artwork around it stays
  // (its lines, letters and edges), its darks and the flat between drop
  // to black, so even a pale, flat cover gives lace rather than a band.
  highp vec2 dn = vec2(0.06 * span, 0.0);
#ifdef FILM
  vec3 near4 = cover(cc + dn.xy) + cover(cc - dn.xy) + cover(cc + dn.yx) + cover(cc - dn.yx);
  float artAround = 0.25 * dot(near4, vec3(0.3, 0.55, 0.15));
  // A film smooths the artwork first, so a grainy photo gives smooth
  // lace, not noise.
  art = art * (0.25 * dot(near4, vec3(0.3, 0.55, 0.15)) + 0.02) / (lum + 0.02);
#else
  // The TV keeps no second look: it holds the artwork's lights, by a
  // threshold on their brightness alone.
  float artAround = 0.45;
#endif
  // Grain under the threshold is dropped; the inner rings, large and
  // bold, keep their flat areas too.
  float detail = smoothstep(0.06, 0.18, abs(lum - artAround) + 0.03 + 0.06 * smoothstep(0.4, 0.18, span));
  art *= detail * smoothstep(0.08, 0.35, lum + chroma * 0.5);
  // A landing: the corona in one saturated colour of the cover.
  // (Fully saturated: a cover's anchor can be cream.)
  vec3 one = (uColorA - min(uColorA.r, min(uColorA.g, uColorA.b))) / max(peakOf3(uColorA) - min(uColorA.r, min(uColorA.g, uColorA.b)), 0.05);
  art = mix(art, one * max(peakOf3(art), 0.55), smoothstep(0.0, 0.6, burst));
  // Deep navy between the rings: a dark band an eighth of the ring wide.
  float seamU = min(u, 1.0 - u) * ringW;
  art *= smoothstep(2.0, 2.0 + (0.12 + 0.15 * calm) * ringW, seamU);
  float ringBand = spectrum(0.08 + 0.13 * k6);
  // Every other ring is a solid band of light, scalloped into hard
  // petals, a place for the eye to rest among the lace; every other band
  // in the complement of its hue. On a snare the band's outer half slips
  // half a petal against its inner half: bricks, in that one frame.
  if (mod(k, 2.0) == 1.0) {
    float slip = step(0.3, uSnare) * step(0.55, u);
    float acrossS = mix(across, 1.0 - across, slip);
    float petal = 0.5 + 0.5 * cos(acrossS * PI);
    float bandU = smoothstep(0.12 + 0.3 * petal, 0.18 + 0.3 * petal, u) * smoothstep(0.92, 0.86, u);
    vec3 bandHue = mod(k, 4.0) == 3.0 ? hueTurn(ringHue, 0.5) : ringHue;
    vec3 solid = max(bandHue - min(bandHue.r, min(bandHue.g, bandHue.b)) * 0.7, 0.0) / max(peakOf3(bandHue), 0.2);
    art = max(art, solid * bandU * (0.7 + 0.3 * petal));
  }
  float lit = (0.35 + 0.75 * ringBand) * (0.5 + 0.5 * sing) * (1.0 + 0.6 * pull * (1.0 - lastBeat));
  // A kick lights the ring it crosses.
  lit *= (1.0 + 0.8 * shock) * (1.0 - 0.35 * burst);
  art = mix(art, art * mix(uColorA, uColorHot, 0.4) / max(peakOf3(uColorA), 0.2), 0.5 * pull * pull);
  float corona = step(ringR, r) * (1.0 - uStop) * (1.0 - fresh);
  color = max(color, art * lit * corona);
  // A landing stuns: hot white-gold cores down every mirror seam and the
  // seams between rings, in one saturated colour of the cover, while the
  // shadows stay black.
  float seamGlow = 0.0;
  if (burst > 0.0 || uHit > 0.05) {
    highp float seamPx = min(across, 1.0 - across) * PI * r / nk * uRes.y;
    float seams = exp(-seamPx * seamPx / 4.0) + exp(-seamU * seamU / 4.0);
    seamGlow = seams * corona;
    vec3 stun = mix(one, uColorHot, 0.6);
    color += stun * seams * corona * (1.5 * burst + 0.35 * uHit * uHit);

  }

  // THE MEDALLION: the cover itself, upright and whole, about a quarter of
  // the screen's height, turning slowly with the melody, graded vivid; a
  // drab one lit in the seed's colour. The kick blooms it.
  float inside = smoothstep(ringR, ringR - 0.01, r);
  if (inside > 0.0) {
    highp vec2 c = rot(0.04 * uSceneTime + 0.4 * uMelody * uLead) * p * (0.5 / ringR) * (1.0 - 0.2 * uHit) + 0.5;
    vec3 m = cover(c);
    float mLum = dot(m, vec3(0.3, 0.55, 0.15));
    float mChroma = peakOf3(m) - min(m.r, min(m.g, m.b));
    // A smooth grade, no bands: a grey cover's light in the seed's colour.
    vec3 seedN = seed / max(peakOf3(seed), 0.2);
    vec3 med = mix(mix(vec3(mLum) * 1.05, seedN * mLum * 1.3, 0.15), saturate3(m, 1.5) * 1.1, smoothstep(0.02, 0.2, mChroma));
    // A warm glowing core, always; the kick fires it.
    float hot = exp(-r / 0.025) * (0.3 + 0.6 * uHit);
    color = mix(color, med * (0.85 + 0.4 * uHit) + mix(uColorHot, vec3(1.0, 0.55, 0.2), 0.5) * hot, inside * (1.0 - 0.7 * lastBeat));
  }

  // The ground: deep violet shadow in the cracks, never flat or grey.
  vec3 shadow = vec3(0.13, 0.03, 0.24) * mix(1.0, 0.4, smoothstep(0.0, 1.0, burst));
#ifdef FILM
  vec3 ground = shadow * (0.4 + 0.6 * fbm(p * 3.0 + vec2(0.0, uDrive * 0.02)));
#else
  // The TV's shadow shades by the ring instead of by noise.
  vec3 ground = shadow * (0.55 + 0.35 * u);
#endif
  color = max(color, ground);
  // No mud: nothing below the highlights is let under 0.6 saturation; a
  // greyish dim colour (olive, khaki, brown) sinks toward violet instead
  // of greying, and a greyish mid tone is pushed out from its grey.
  float cPeak = peakOf3(color);
  float cMin = min(color.r, min(color.g, color.b));
  float sat = (cPeak - cMin) / max(cPeak, 1e-3);
  float below = 1.0 - smoothstep(0.85, 1.0, sat * 0.0 + cPeak) * smoothstep(0.3, 0.1, sat);
  vec3 pushed = vec3(cPeak) - (vec3(cPeak) - color) * (0.6 / max(sat, 0.15));
  vec3 violetAt = vec3(0.55, 0.15, 1.0) * cPeak;
  vec3 floored = mix(violetAt, max(pushed, 0.0), smoothstep(0.15, 0.4, sat));
  // (The medallion keeps the cover's own colours, grey ones too.)
  color = mix(color, floored, below * step(sat, 0.7) * (1.0 - inside));
  // Olive, khaki and brown (red and green both well over blue, below the
  // highlights) take the cover's own colour at full strength instead.
  float drab = smoothstep(0.25, 0.05, color.b / max(cPeak, 1e-3)) * step(0.35, color.g / max(cPeak, 1e-3))
    * (1.0 - smoothstep(0.6, 0.85, cPeak)) * (1.0 - inside);
  // (A yellow cover's colour is itself olive when dim: those go crimson.)
  vec3 drabTo = mix(coverHue, vec3(1.0, 0.12, 0.45), step(0.5, coverHue.g) * step(coverHue.b, 0.35));
  color = mix(color, drabTo * cPeak * 1.2, drab);
#ifdef FILM
  // Dark olive and brown (red and green both well above blue, dim) sink
  // toward violet too (the TV leaves it to the floor below).
  float olive = smoothstep(0.1, 0.0, color.b - 0.5 * min(color.r, color.g)) * (1.0 - smoothstep(0.25, 0.6, cPeak));
  color = mix(color, violetAt * 0.9, min(0.1 * olive * frames, 1.0) * (1.0 - inside));
#endif
  // Dim orange reads brown, rust or salmon: it leans to crimson instead.
  float warm = smoothstep(0.0, 0.2, color.r - color.b) * step(color.b, color.g) * (1.0 - smoothstep(0.5, 0.85, cPeak)) * (1.0 - inside);
  color = mix(color, vec3(color.r * 0.85, color.g * 0.25, color.r * 0.55), 0.75 * warm);
  // Dim maroon (red with little else) leans to magenta.
  color.b = max(color.b, 0.5 * color.r * (1.0 - smoothstep(0.35, 0.6, cPeak)) * (1.0 - inside));
  // Low light is never a dark shade of its hue: it goes to deep indigo.
  color = mix(color, vec3(0.42, 0.14, 1.0) * min(cPeak * 1.35, 0.4), smoothstep(0.32, 0.1, cPeak) * (1.0 - inside));
  // As a build's tension rises, the outer frame darkens; the middle
  // gets denser.
  color *= 1.0 - pull * smoothstep(0.2, 0.7, r) * (1.0 - min(edge, 1.0));
  // A landing is a stun, not a wash: for a moment only the brightest of
  // the lace stays white-hot; the rest goes to one saturated cover hue,
  // deep between the spokes. The medallion stays clean.
  float stunCut = smoothstep(0.05, 0.35, uCueLanded) * smoothstep(0.8, 0.05, uCueSince) * step(uCueSince, 98.0) * (1.0 - inside);
  float sp = peakOf3(color);
  // Spokes down the mirror seams, deep shadow between, whatever was lit.
  // Each cover lands its own way: spokes down the seams, down the middle
  // of each petal, or doubled either side of it.
  // Their width and twist are the cover's too. The wedges fill with the
  // cover's colour, the lace in them kept as its light, so the landing
  // is the densest frame, not an empty web.
  float style = floor(fract(uSeed * 5.17) * 3.0);
  float twist = (fract(uSeed * 3.31) - 0.5) * 6.0 * r;
  float acrossT = fract(across + twist);
  float fromSeam = min(acrossT, 1.0 - acrossT);
  float spokeAt = style < 0.5 ? fromSeam : (style < 1.5 ? 0.5 - fromSeam : abs(fromSeam - 0.25));
  float spokeW = 0.02 + 0.05 * fract(uSeed * 7.7);
  float spoke = smoothstep(spokeW + 0.04, spokeW, spokeAt);
  float laceIn = detail * smoothstep(0.08, 0.35, lum + chroma * 0.5) * smoothstep(2.0, 6.0, seamU);
  // (Deep: the engine's landing flash lifts whatever is lit.)
  vec3 wedge = mix(vec3(0.03, 0.0, 0.09) * (0.6 + 0.8 * u), one * 0.8, smoothstep(0.3, 0.9, laceIn));
  vec3 stunned = mix(wedge, mix(one, vec3(1.0, 0.95, 0.85), 0.5), spoke);
  color = mix(color, stunned, stunCut);
  // White-hot only in a thin core down the seams; a clean rim round the
  // medallion.
  color += vec3(1.0, 0.95, 0.85) * smoothstep(0.6, 1.0, min(seamGlow, 1.0)) * stunCut * 0.7;
  // A hard rim round the medallion, always, hot at a landing.
  float rimD = (r - ringR - 0.004) * uRes.y / 3.0;
  vec3 seedS = (seed - min(seed.r, min(seed.g, seed.b))) / max(peakOf3(seed) - min(seed.r, min(seed.g, seed.b)), 0.05);
  color = mix(color, mix(seedS, one, stunCut), exp(-rimD * rimD) * 0.9);
  // Past white, scaled back by its brightest channel: it keeps its hue
  // instead of clipping to white.
  color /= max(peakOf3(color), 1.0);

  // What this pixel's lace has reached: new light takes the seed's step.
  float stamp = smoothstep(0.05, 0.4, light);
  float outPhase = mix(at, seedPhase, stamp);
  ivec2 here = ivec2(gl_FragCoord.xy);
  float flowHi = floor(flow / 6.0 * 255.0) / 255.0;
  float flowLo = fract(flow / 6.0 * 255.0);
  if (here.y == 0 && here.x < 6) {
    outPhase = here.x == 0 ? seedPhase : (here.x == 1 ? uChordChange : (here.x == 2 ? snares
      : (here.x == 3 ? uSnare : (here.x == 4 ? flowHi : flowLo))));
  }
  fragColor = vec4(color, outPhase);
}

#endif
