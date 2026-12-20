#version 300 es
// A film's lyrics over its scene. The scene gives way to the words: it
// dims, most of all right around them, is pushed in as a word hits, and a
// shock runs out from the hardest ones through it. Then the light the
// words throw, the words, and the line that shows how far the song is.
precision highp float;

uniform sampler2D uScene;
uniform sampler2D uWords;
uniform sampler2D uHalo;
uniform vec2 uScreen;
// 1 when there are words this frame.
uniform float uTexted;
// How much light the words take from the scene beside them, and what share
// of that they take from all of it.
uniform float uDim;
uniform float uWide;
uniform float uPunch;
uniform vec2 uShake;
// Shock rings: where each started (0 to 1), how wide, how strong.
uniform vec4 uRings[4];
uniform vec3 uHot;
// How much of the song has played, 0 to 1; below 0 shows no line.
uniform float uPlayed;

in highp vec2 vUv;
out vec4 fragColor;

void main() {
  vec2 aspect = vec2(uScreen.x / uScreen.y, 1.0);
  vec2 uv = (vUv - 0.5) * (1.0 - uPunch) + 0.5 + uShake;
  float crest = 0.0;
  for (int i = 0; i < 4; i++) {
    if (uRings[i].w <= 0.0) continue;
    vec2 off = (vUv - uRings[i].xy) * aspect;
    float far = max(length(off), 1e-4);
    float d = (far - uRings[i].z) / 0.05;
    float wave = exp(-d * d) * uRings[i].w;
    uv -= off / far / aspect * wave * 0.030;
    crest += wave;
  }
  vec3 color = textureLod(uScene, clamp(uv, vec2(0.0005), vec2(0.9995)), 0.0).rgb;
  if (uTexted > 0.0) {
    vec4 halo = textureLod(uHalo, vUv, 0.0);
    // A shade around the words, wide and soft, and some of it everywhere.
    float near = smoothstep(0.0, 0.5, textureLod(uHalo, vUv, 3.0).a + 0.35 * halo.a);
    float keep = 1.0 - uDim * mix(uWide, 1.0, near);
    // The brighter it is, the more it gives: no glare beside a word. And it
    // falls off toward the edges, so a pale scene doesn't turn flat gray.
    float bright = max(color.r, max(color.g, color.b));
    float edge = smoothstep(0.25, 0.95, length((vUv - 0.5) * vec2(1.5, 1.2)));
    color *= keep * (1.0 - 0.6 * uDim * bright) * (1.0 - 0.45 * uDim * edge);
    color *= 1.0 + 0.9 * crest;
    color += halo.rgb * 0.30 * (1.0 - bright * 0.6);
    vec4 words = texelFetch(uWords, ivec2(gl_FragCoord.xy), 0);
    color = color * (1.0 - words.a) + words.rgb;
  }
  if (uPlayed >= 0.0) {
    // As the app draws it when no film does (ui/app.slint).
    vec2 p = vec2(gl_FragCoord.x, uScreen.y - gl_FragCoord.y) / uScreen.y * 54.0;
    float left = uScreen.x / uScreen.y * 54.0 * 0.05;
    float right = uScreen.x / uScreen.y * 54.0 - left;
    float y = abs(p.y - 52.67) - 0.12;
    float row = 1.0 - smoothstep(-0.025, 0.025, y);
    float across = step(left, p.x) * step(p.x, right);
    float played = 1.0 - smoothstep(-0.03, 0.03, p.x - mix(left, right, uPlayed));
    color = mix(color, vec3(1.0), row * across * mix(0.16, 0.88, played));
  }
  float grain = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
  fragColor = vec4(color + (grain - 0.5) * 0.006, 1.0);
}
