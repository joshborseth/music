// NAVE (the landing's flying glass shards): on LANDING, the tunnel panes
// blast radially outward past the frame as 3D tumbling crystal shards,
// clearing the center immediately for the vast backlit Gothic cathedral.
// Comes after nave.glsl (`with_scene`).

out vec2 vPane;
out vec3 vColor;
out float vLight;

void main() {
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  float lb = float(naveLandBeats());
  vPane = vec2(0.0);
  vColor = vec3(0.0);
  vLight = 0.0;
  float calm = naveCalm();
  if (lb > 5.5 || uCueLanded < 0.05 || calm > 0.6) {
    gl_Position = NOWHERE;
    return;
  }
  float fid = float(id);
  vec2 h = vec2(hash12(vec2(fid, 3.1)), hash12(vec2(fid, 7.7)));
  vec2 g = vec2(hash12(vec2(fid, 11.3)), hash12(vec2(fid, 17.9)));
  NaveFrame f = naveFrame();
  highp float cam = f.cam;
  float spacing = f.spacing;

  // Originating along the narrow tunnel perimeter ahead of landing, blasting
  // briskly outward so the cathedral rose window opens unobstructed at frame 0.
  highp float landCam = uBeats - lb;
  highp float b = landCam + 0.5 + h.y * 9.0;
  highp float z = (b - cam) * spacing;
  float secs = uCueSince * mix(1.0, 0.35, calm);
  float angle = h.x * TAU;
  vec2 out2 = vec2(cos(angle), sin(angle));
  float r = 1.15 * f.R + secs * (5.8 + 8.5 * g.x) + secs * secs * 4.5;
  float wSize = (0.14 + 0.12 * g.y) * (1.0 + secs * 0.55);
  float hSize = wSize * (1.35 + 0.9 * h.y);
  float tumble = secs * (4.0 + 7.0 * g.x) * (g.y < 0.5 ? -1.0 : 1.0);
  float spin = secs * (2.5 + 3.5 * h.x) * (h.y < 0.5 ? 1.0 : -1.0);
  vec2 c = quadCorner(corner) * vec2(2.0, 1.0) - vec2(1.0, 0.0);
  vec2 tangent = vec2(-out2.y, out2.x);
  vec2 tiltedTan = tangent * cos(spin) + out2 * sin(spin) * 0.45;
  highp vec3 w = vec3(out2 * r + tiltedTan * c.x * wSize, z);
  w.xy += out2 * c.y * hSize * cos(tumble);
  w.z += c.y * hSize * sin(tumble);
  if (w.z < 0.12 || z < 0.15) {
    gl_Position = NOWHERE;
    return;
  }
  gl_Position = placed(naveProject(w, f.bank));
  vPane = c * 0.5 + 0.5;
  vColor = navePaneHue(floor(h.x * 12.0) + uSection * 5.0);
  float fade = 1.0 - smoothstep(2.2, 5.2, lb);
  vLight = fade * uCueLanded * exp(-float(z) * 0.055) * (0.65 + 0.35 * abs(cos(tumble)));
}
