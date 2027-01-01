#version 420 core
#define mul MUL
#define fmod(x, y) ((x) - (y) * trunc((x) / (y)))
#define ENABLE_INTERLEAVED_GRADIENT_NOISE   // USING_DEFERRED_SHADING, as the app's other passes
#define GET_TEXTURE2D_SIZE(map, size) size = u_size
#define LOADDEPTH(map, at) game_depth(map, at)
#define SAMPLETEXTURE2D_LOD(map, how, at, level) smooth_depth(map, at)
#define WriteDebugOverlay(overlay, at, value)
#define cOutTex 0
uniform ivec2 u_size;
uniform vec2 u_depth_range;     // near and far of the depth buffer being read
uniform sampler2D cDepthBuffer;
uniform vec4 camera_ProjDesc;
uniform mat4 camera_MtxView, camera_MtxProj, camera_MtxProjInv;
uniform vec3 cLgtDirection;
uniform float cFrameCounter;
layout(location = 0) out float frag;
// The game's depth is turned round: near / distance, 0 at the sky. It counts
// the rows from the top.
float game_depth(sampler2D map, ivec2 at) {
    float depth = texelFetch(map, ivec2(at.x, u_size.y - 1 - at.y), 0).r;
    return camera_ProjDesc.x * (1.0 / u_depth_range.x
        + depth * (1.0 / u_depth_range.y - 1.0 / u_depth_range.x)) * float(depth < 1.0);
}
// cLinearClampSampler: between four pixels, each in the game's form.
float smooth_depth(sampler2D map, vec2 uv) {
    vec2 at = uv * vec2(u_size) - 0.5;
    ivec2 low = clamp(ivec2(floor(at)), ivec2(0), u_size - 1);
    ivec2 high = clamp(ivec2(floor(at)) + 1, ivec2(0), u_size - 1);
    vec2 share = at - floor(at);
    return mix(mix(game_depth(map, low), game_depth(map, ivec2(high.x, low.y)), share.x),
               mix(game_depth(map, ivec2(low.x, high.y)), game_depth(map, high), share.x),
               share.y);
}
