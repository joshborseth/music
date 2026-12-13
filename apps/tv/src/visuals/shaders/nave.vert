// NAVE (the 3D center melody beam): flies down the central corridor of
// the nave into the vanishing core / rose window, undulating horizontally
// and sculpting its 3D vertical elevation from the upcoming melody pitch.
// Comes after nave.glsl (`with_scene`).

out float vAcross;
out float vLight;

// The tune `aheadBeats` past the camera: pitch (y), and lead presence (w).
vec4 naveTune(highp float cam, float R, float spacing, highp float aheadBeats) {
  highp float b = cam + aheadBeats;
  highp float secs = max(naveAhead(b), 0.0);
  float mel;
  float lead;
  if (hasScore() > 0.5) {
    vec3 m3 = vec3(score(SCORE_MELODY, secs - 0.2), score(SCORE_MELODY, secs), score(SCORE_MELODY, secs + 0.2));
    vec3 on = step(vec3(0.003), m3);
    mel = dot(m3, on) / max(dot(on, vec3(1.0)), 1.0);
    lead = score(SCORE_LEAD, secs);
  } else {
    mel = uMelody;
    lead = uLead;
  }
  float sung = max(step(0.003, mel), 0.35 * smoothstep(0.05, 0.35, lead));
  return vec4(0.0, mel, aheadBeats * spacing, sung * smoothstep(0.04, 0.45, lead));
}

// 3D world position along the nave's central axis for fraction t in [0, 1].
vec2 naveTrack(float t, vec4 tune, NaveFrame f) {
  float mel = tune.y;
  float lead = tune.w;
  float z = mix(0.5, mix(10.5 * max(f.R, 0.7), NAVE_ROSE_Z * 0.86, f.open), t * (0.35 + 0.65 * t));
  float scale = mix(f.R * 0.85, 2.8, f.open);
  // A smooth ribbon: an S swinging side to side every four beats, bent
  // sideways and up by the pitch.
  float x = scale * (0.42 * sin(t * 3.0 + float(mod(uBeats, 64.0)) * 1.5708 + uSeed * 6.0) * (0.5 + 0.5 * lead) + 0.35 * (mel - 0.5));
  // Pitch bends it hard: the tune's swing around its middle, more than doubled.
  float y = scale * clamp(-0.2 + 2.6 * (mel - 0.5), -0.88, 0.7);
  return naveProject(vec3(x, y, z), f.bank);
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
  vec4 next = naveTune(f.cam, f.R, f.spacing, uBeats - f.cam + reach * min(t + step1, 1.05));
  vec2 p0 = naveTrack(t, here, f);
  vec2 p1 = naveTrack(t + step1, next, f);
  vec2 dir = p1 - p0;
  vec2 normal = vec2(-dir.y, dir.x) / max(length(dir), 1e-5);
  // Perspective width tapering cleanly down the nave, never thinner than 1.8px.
  float width = (pixels(2.6) + pixels(16.0) * (1.0 - t) * (1.0 - t)) * (0.5 + 0.8 * here.w);
  gl_Position = placed(p0 + normal * side * width);
  vAcross = side;
  float fade = smoothstep(0.0, 0.04, t) * (1.0 - smoothstep(0.75, 1.0, t));
  vLight = here.w * fade * (1.0 - f.hold) * (1.0 - uStop * 0.5);
}
