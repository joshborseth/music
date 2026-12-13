// NAVE (the landing's panes): the hall's walls breaking into panes of
// stained glass that fly apart and tumble past you as a build lands, gone
// within two bars. Comes after nave.glsl (`with_scene`); a quad a pane,
// all `NOWHERE` between landings.

out vec2 vPane;
out vec3 vColor;
out float vLight;

void main() {
  int id = gl_VertexID / 6;
  int corner = gl_VertexID - id * 6;
  float lb = float(naveLandBeats());
  float panes = float(uVertices / 6);
  vPane = vec2(0.0);
  vColor = vec3(0.0);
  vLight = 0.0;
  // A calm song's landing folds open: fewer panes, drifting slowly.
  float calm = naveCalm();
  if (lb > 10.0 || uCueLanded < 0.05 || calm > 0.6) {
    gl_Position = NOWHERE;
    return;
  }
  float fid = float(id);
  vec2 h = vec2(hash12(vec2(fid, 3.1)), hash12(vec2(fid, 7.7)));
  vec2 g = vec2(hash12(vec2(fid, 11.3)), hash12(vec2(fid, 17.9)));
  NaveFrame f = naveFrame();
  highp float cam = f.cam;
  float spacing = f.spacing;
  // Where it stood: on the narrow hall's wall, ahead of the camera as it
  // landed.
  highp float landCam = uBeats - lb;
  highp float b = landCam + 0.4 + h.y * 11.0;
  highp float z = (b - cam) * spacing;
  float secs = uCueSince * mix(1.0, 0.3, calm);
  float angle = h.x * TAU;
  vec2 out2 = vec2(cos(angle), sin(angle));
  float r = 0.95 * f.R + secs * (2.5 + 4.0 * g.x) + secs * secs * 2.0;
  float size = (0.16 + 0.14 * g.y) * (1.0 + secs * 0.8);
  float tumble = secs * (3.0 + 6.0 * g.x) * (g.y < 0.5 ? -1.0 : 1.0);
  vec2 c = quadCorner(corner) * vec2(2.0, 1.0) - vec2(1.0, 0.0);
  vec2 tangent = vec2(-out2.y, out2.x);
  highp vec3 w = vec3(out2 * r + tangent * c.x * size, z);
  // Tumbling about its own width: part of its height turns toward you.
  w.xy += out2 * c.y * size * cos(tumble);
  w.z += c.y * size * sin(tumble);
  if (w.z < 0.08 || z < 0.1) {
    gl_Position = NOWHERE;
    return;
  }
  gl_Position = placed(naveProject(w, f.bank));
  vPane = c * 0.5 + 0.5;
  vColor = navePaneHue(floor(h.x * 12.0) + uSection * 5.0);
  float fade = 1.0 - smoothstep(4.0, 10.0, lb);
  vLight = fade * uCueLanded * exp(-float(z) * 0.05) * (0.6 + 0.4 * abs(cos(tumble)));
}
