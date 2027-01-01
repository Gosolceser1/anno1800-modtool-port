#define LOADDEPTH(map, at) game_depth(one_texel(map, vec2(at)).r)
#define cDeInterleavedDepthTex cViewDepthNormalTex
// Which of the pixels of a smaller shade take the nearest and which the farthest depth. The game counts its pictures
// here, and the two change places in every one, which its smoothing over several pictures evens out. There is none here:
// it stays 0, and a picture that stands still does not flicker.
uniform uint cFrameCounter;
uniform vec2 camera_ProjDesc;
uniform mat4 camera_MtxView;
uniform vec2 u_depth_range;     // near and far of the depth buffer being read
uniform sampler2D cDepthBuffer;
uniform sampler2D cSceneNormalsBuffer;
uniform sampler2D cViewDepthNormalTex;
uniform sampler2D cDeInterleavedAOTex;
uniform sampler2D cAOTex;
float game_depth(float depth) {
    return camera_ProjDesc.x * (1.0 / u_depth_range.x
        + depth * (1.0 / u_depth_range.y - 1.0 / u_depth_range.x)) * float(depth < 1.0);
}
