// Comes after common.glsl in every mesh layer's fragment shader
// (scenes.rs), in place of fragment.glsl, and before helpers.glsl. As
// there, a plain `float` is mediump from here on. There is no `vUv`: a
// layer's vertex shader passes what its pixels need. Don't declare a
// uniform here or in a layer's fragment shader without `highp`: the vertex
// shader declares it highp, and a program whose stages disagree on a
// uniform's precision doesn't link.

// A film (`FILM`, rendered ahead on a desktop GPU) keeps highp throughout.
#ifdef FILM
precision highp float;
#else
precision mediump float;
#endif

layout(location = 0) out vec4 fragColor;

// Centered coordinates: y runs -0.5 to 0.5, x keeps the aspect.
highp vec2 centered() {
  return (gl_FragCoord.xy - 0.5 * uRes) / uRes.y;
}
