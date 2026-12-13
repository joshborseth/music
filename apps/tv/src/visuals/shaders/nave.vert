// NAVE (the melody): a thin line of light in the picture's bottom-left
// corner (the left 30%, the bottom 20%), the tune's pitch as its height:
// the note sung now at the left edge, the next seconds running right;
// dark where nobody sings. Comes
// after nave.glsl (`with_scene`). One triangle strip, two vertices a step,
// kept a few pixels wide on screen.

out float vAcross;
out float vLight;

// The tune `aheadBeats` past the camera: its pitch (y), and how sung (w).
vec4 naveTune(highp float cam, float R, float spacing, highp float aheadBeats) {
  highp float b = cam + aheadBeats;
  highp float secs = max(naveAhead(b), 0.0);
  float mel;
  float lead;
  if (hasScore() > 0.5) {
    // Averaged over a fifth of a second, so a wavering voice reads as
    // its notes, not a scribble.
    vec3 m3 = vec3(score(SCORE_MELODY, secs - 0.1), score(SCORE_MELODY, secs), score(SCORE_MELODY, secs + 0.1));
    vec3 on = step(vec3(0.003), m3);
    mel = dot(m3, on) / max(dot(on, vec3(1.0)), 1.0);
    lead = score(SCORE_LEAD, secs);
  } else {
    mel = uMelody;
    lead = uLead;
  }
  float sung = step(0.003, mel);
  return vec4(0.0, mel, aheadBeats * spacing, sung * smoothstep(0.05, 0.5, lead));
}

// Where the line's point a fraction t of the way ahead lands on screen.
vec2 naveTrack(float t, vec4 tune, float halfW) {
  float mel = tune.y;
  float x = mix(-halfW * 0.97, -halfW * 0.42, t * (2.0 - t));
  float y = mix(-0.47, -0.32, mel);
  return vec2(x, y);
}

void main() {
  int k = gl_VertexID / 2;
  float side = float(gl_VertexID - k * 2) * 2.0 - 1.0;
  int steps = uVertices / 2;
  float step1 = 1.0 / float(steps - 1);
  float t = float(k) * step1;
  NaveFrame f = naveFrame();
  float reach = min(4.0, 3.0 / naveBeatSeconds());
  vec4 here = naveTune(f.cam, f.R, f.spacing, uBeats - f.cam + reach * t);
  vec4 next = naveTune(f.cam, f.R, f.spacing, uBeats - f.cam + reach * (t + step1));
  // Across the left of the picture, low; pitch over a fifth of its height.
  float halfW = 0.5 * uRes.x / uRes.y;
  vec2 p0 = naveTrack(t, here, halfW);
  vec2 p1 = naveTrack(t + step1, next, halfW);
  vec2 dir = p1 - p0;
  vec2 normal = vec2(-dir.y, dir.x) / max(length(dir), 1e-5);
  float width = pixels(2.4) + pixels(2.6) * (1.0 - t);
  gl_Position = placed(p0 + normal * side * width);
  vAcross = side;
  float fade = smoothstep(0.0, 0.04, t) * (1.0 - smoothstep(0.7, 1.0, t));
  vLight = here.w * fade * (1.0 - f.hold) * (1.0 - uStop * 0.5);
}
