#define LOADDEPTH(map, at) one_texel(map, vec2(at)).r
#define cDeInterleavedDepthTex cLinearDepthTex
#define cDeInterleavedAOTex cQuarterSizeAO
uniform vec2 cProjDesc;
uniform float u_eye_distance;   // parallel view only
uniform mat4 cMtxView;
uniform sampler2D cDepthBuffer;
uniform sampler2D cSceneNormalsBuffer;
uniform sampler2D cLinearDepthTex;
uniform sampler2D cQuarterSizeAO;
uniform sampler2D cAOZTex;
