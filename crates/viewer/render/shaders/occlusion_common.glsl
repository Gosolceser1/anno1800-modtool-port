// The types and reads of HLSL for ambient_ssao.fx (hlsl.rs).
#define float2 vec2
#define float3 vec3
#define float4 vec4
#define int2 ivec2
#define uint2 uvec2
#define uint3 uvec3
#define lerp mix
#define frac fract
#define rsqrt inversesqrt
#define round roundEven
#define STATIC_LOOP_HINT
#define DYNAMIC_BRANCH_HINT
#define MUL(v, m) ((v) * (m))
#define GET_TEXTURE2D_SIZE(map, own) own = uvec2(textureSize(map, 0))
uniform ivec2 u_size;           // of the picture that is made
uniform vec4 u_jitter[SLICES];
float saturate(float x) { return x > 0.0 ? min(x, 1.0) : 0.0; }  // NaN gives 0
// Row 0 is the uppermost one; beside the picture everything is 0, as Load has it.
vec4 one_texel(sampler2D map, vec2 at) {
    ivec2 size = textureSize(map, 0);
    ivec2 own = ivec2(int(at.x), size.y - 1 - int(at.y));
    return own.x < size.x && own.y >= 0 ? texelFetch(map, own, 0) : vec4(0.0);
}
vec4 nearest(sampler2D map, vec2 uv) {
    ivec2 at = clamp(ivec2(floor(uv * vec2(u_size))), ivec2(0), u_size - 1);
    return texelFetch(map, ivec2(at.x, u_size.y - 1 - at.y), 0);
}
vec4 smooth_read(sampler2D map, vec2 uv) {
    return textureLod(map, vec2(uv.x, 1.0 - uv.y), 0.0);
}
// The texel of one quarter-size slice, read from the full-size picture.
vec4 slice_texel(sampler2D map, ivec2 at, int slice) {
    ivec2 pixel = min(at * 4 + ivec2(slice & 3, slice >> 2), u_size - 1);
    return texelFetch(map, ivec2(pixel.x, u_size.y - 1 - pixel.y), 0);
}
vec4 slice_nearest(sampler2D map, vec2 uv, float slice) {
    ivec2 quarter = (u_size + 3) >> 2;
    ivec2 at = clamp(ivec2(floor(uv * vec2(quarter))), ivec2(0), quarter - 1);
    return slice_texel(map, at, int(slice));
}
