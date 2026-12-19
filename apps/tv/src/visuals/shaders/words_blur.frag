#version 300 es
// The light the words throw around them: their picture, small, blurred one
// way and then the other.
precision highp float;

uniform sampler2D uPicture;
// One step along the blur, and how small a copy of the picture it reads.
uniform vec2 uStep;
uniform float uLevel;

in highp vec2 vUv;
out vec4 fragColor;

void main() {
  vec4 sum = vec4(0.0);
  float total = 0.0;
  for (int i = -12; i <= 12; i++) {
    float w = exp(-float(i * i) / 60.0);
    sum += textureLod(uPicture, vUv + uStep * float(i), uLevel) * w;
    total += w;
  }
  fragColor = sum / total;
}
