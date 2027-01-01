#version 460 core
// What the passes of the shipped smaa.fx read and write. Their pictures lie as in the game, the
// first row on top; `gather` and over_time_back.frag turn them.
layout(local_size_x = 8, local_size_y = 8) in;
#define half float
#define half2 vec2
#define half3 vec3
#define asuint floatBitsToInt
#define asfloat intBitsToFloat
#define groupshared shared
#define mul(m, v) ((v) * (m))
#define GroupMemoryBarrierWithGroupSync() { memoryBarrierShared(); barrier(); }
uniform ivec2 u_size;
#define cSrcDims u_size
#define cDstDims u_size
#define cViewportCropFactor vec2(1.0)
#define GET_TEXTURE2D_SIZE(picture, into) into = vec2(u_size)
uniform int cFrameCounter;
uniform mat4 camera_MtxJitterInv;
uniform mat4 camera_MtxDepthProjection;
// Depths are one through the distance from the eye here: only what they are of each other counts.
const vec4 camera_ProjDesc = vec4(1.0);
// Beside a picture there is nothing.
vec4 fetched(sampler2D picture, ivec2 at) {
    if (any(lessThan(at, ivec2(0))) || any(greaterThanEqual(at, textureSize(picture, 0))))
        return vec4(0.0);
    return texelFetch(picture, at, 0);
}
#define TEXELFETCH2D(picture, at, level) fetched(picture, at)
#define FETCH_X(picture, at, level) fetched(picture, at).x
#define FETCH_XY(picture, at, level) fetched(picture, at).xy
#define FETCH_XYZ(picture, at, level) fetched(picture, at).xyz
#define FETCH_STENCIL(picture, at, level) ivec2(0, int(fetched(picture, at).x * 255.0 + 0.5))
#define SAMPLETEXTURE2D_LOD(picture, how, at, level) textureLod(picture, at, level)
#define SAMPLE_RGB(picture, how, at, level) textureLod(picture, at, level).rgb
vec4 four(float own) { return vec4(own); }
vec4 four(vec2 own) { return vec4(own, 0.0, 0.0); }
vec4 four(vec3 own) { return vec4(own, 1.0); }
vec4 four(vec4 own) { return own; }
