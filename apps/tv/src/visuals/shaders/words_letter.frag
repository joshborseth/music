#version 300 es
// A film's lyrics, one letter: a solid cut from its distance field, walked
// to by the ray through each pixel (`uDepth` above 0), or the flat letter,
// soft or outlined. The solid's face is the cover's light, its sides the
// cover's color; both catch the scene behind the camera, so the words look
// like they stand in it.
precision highp float;
precision highp int;

uniform mat3 uTurn;
// The letter's field: its corner and ems to texture, and the box it covers.
uniform sampler2D uField;
uniform vec4 uCell;
uniform vec4 uBox;
uniform float uDepth;
// The camera, in the letter's ems, and how wide a pixel is an em away.
uniform vec3 uEye;
uniform float uPixel;
uniform float uBlur;
uniform float uOutline;
uniform float uAlpha;
uniform float uLight;
uniform float uFlash;
uniform vec3 uFace;
uniform vec3 uSide;
uniform vec3 uHot;
// The scene, smaller and smaller, and the screen's size.
uniform sampler2D uScene;
uniform vec2 uScreen;

in vec3 vAt;
out vec4 fragColor;

// Ems from `p` to the letter's outline, negative inside.
float letter(vec2 p) {
  vec2 inside = clamp(p, uBox.xy + 0.004, uBox.zw - 0.004);
  return texture(uField, uCell.xy + (inside - uBox.xy) * uCell.zw).r + length(p - inside);
}

// The solid: the letter, as deep as `uDepth`, its edges rounded off.
const float ROUND = 0.014;
float solid(vec3 p) {
  vec2 w = vec2(letter(p.xy), abs(p.z + 0.5 * uDepth) - 0.5 * uDepth) + ROUND;
  return min(max(w.x, w.y), 0.0) + length(max(w, 0.0)) - ROUND;
}

void main() {
  vec3 way = normalize(vAt - uEye);

  if (uDepth <= 0.0) {
    // Flat: where the ray meets the letter's plane.
    float t = -uEye.z / way.z;
    vec2 p = (uEye + way * t).xy;
    float d = letter(p);
    float soft = max(t * uPixel * 0.75, uBlur);
    float a = uOutline > 0.0
      ? 1.0 - smoothstep(uOutline - soft, uOutline + soft, abs(d))
      : 1.0 - smoothstep(-soft, soft, d);
    a *= uAlpha;
    fragColor = vec4(uFace * uLight * a, a);
    return;
  }

  // Walk to the solid, keeping the nearest miss: the edge is as covered as
  // the ray passes near it.
  vec3 low = vec3(uBox.xy, -uDepth - 0.02);
  vec3 high = vec3(uBox.zw, 0.02);
  vec3 a = (low - uEye) / way;
  vec3 b = (high - uEye) / way;
  vec3 near3 = min(a, b);
  vec3 far3 = max(a, b);
  float t = max(max(near3.x, near3.y), max(near3.z, 0.0));
  float end = min(far3.x, min(far3.y, far3.z));
  float nearest = 1e3;
  float at = t;
  for (int i = 0; i < 40 && t < end; i++) {
    float d = solid(uEye + way * t);
    float miss = d / (t * uPixel);
    if (miss < nearest) {
      nearest = miss;
      at = t;
    }
    if (miss < 0.35) break;
    t += max(d * 0.96, 0.25 * t * uPixel);
  }
  float cover = clamp(1.35 - nearest, 0.0, 1.0);
  if (cover <= 0.0) discard;

  vec3 p = uEye + way * at;
  vec2 e = vec2(1.0, -1.0) * max(0.0022, 0.6 * at * uPixel);
  vec3 n = normalize(e.xyy * solid(p + e.xyy) + e.yyx * solid(p + e.yyx) +
                     e.yxy * solid(p + e.yxy) + e.xxx * solid(p + e.xxx));
  vec3 N = normalize(uTurn * n);
  vec3 V = normalize(uTurn * -way);
  float face = smoothstep(0.80, 0.985, n.z);

  // The light: high on the left, in front.
  vec3 L = normalize(vec3(-0.45, 0.75, 0.62));
  float lit = max(dot(N, L), 0.0);
  // What it reflects: the scene, blurred, where the glance lands.
  vec3 R = reflect(-V, N);
  vec2 seen = gl_FragCoord.xy / uScreen;
  vec3 around = textureLod(uScene, clamp(mix(seen, vec2(0.5), 0.35) + R.xy * 0.42, 0.02, 0.98), 5.0).rgb;
  float graze = pow(1.0 - clamp(dot(N, V), 0.0, 1.0), 3.0);

  float back = clamp(-p.z / uDepth, 0.0, 1.0);
  vec3 side = uSide * (0.26 + 0.95 * lit) * mix(1.0, 0.30, back) + around * (0.35 + 0.9 * graze);
  // The face is clean, so it reads: its own color, a breath of the scene,
  // a little brighter to the top.
  vec3 front = uFace * (0.90 + 0.12 * smoothstep(0.0, 0.73, p.y)) * (0.86 + 0.16 * lit)
             + around * 0.14;
  vec3 color = mix(side, front, face);
  // The rounded edge between them catches the light.
  float edge = (1.0 - face) * smoothstep(-0.03, -0.004, p.z);
  color += uHot * edge * (0.10 + 0.9 * pow(max(dot(N, normalize(L + V)), 0.0), 24.0));
  color *= uLight;
  color = mix(color, uHot * 1.25, uFlash * mix(0.45, 1.0, face));
  float alpha = cover * uAlpha;
  fragColor = vec4(min(color, vec3(1.0)) * alpha, alpha);
}
