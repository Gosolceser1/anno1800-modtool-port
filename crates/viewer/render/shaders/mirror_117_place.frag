#version 330 core
// ssr.fx csSpatialResolve: amd_ffx_denoiser_reflections_resolve_spatial.fxh. The neighbours of a pixel help it as far
// as they look the same way and lie as deep.
uniform sampler2D u_mask;
uniform sampler2D u_mask_depth;
uniform sampler2D u_traced;
uniform float u_rough_limit;
uniform float u_nearest;            // of the game's camera
//CAMERA
//DEPTH
out vec4 o_color;
const int REUSED[] = int[](@REUSED@);
float bell(float x, float sigma) { float a = x / sigma; return exp(-0.5 * a * a); }
float blur_of(float roughness) {
    return clamp((roughness - @SMOOTH_FROM@) / (@SMOOTH_WHOLE@ - @SMOOTH_FROM@), 0.0, 1.0);
}
// Where no water is the game takes the solid scene, which looks another way or lies elsewhere: it counts nothing here.
bool water_at(ivec2 at, out vec3 normal, out float depth) {
    if (at != clamp(at, ivec2(0), textureSize(u_mask, 0) - 1)) return false;
    float kept = texelFetch(u_mask_depth, at, 0).r;
    if (kept >= 1.0) return false;
    normal = normalize(texelFetch(u_mask, at, 0).xyz * 2.0 - 1.0);
    normal.z = 1.0 - length(normal.xy);         // two numbers are kept, and the third is made so
    depth = u_nearest * near_first(distance_at(kept));
    return true;
}
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy);
    o_color = texelFetch(u_traced, texel, 0);
    float roughness = texelFetch(u_mask, texel, 0).a;
    vec3 normal, other;
    float depth, further;
    if (!water_at(texel, normal, depth) || roughness >= u_rough_limit || roughness <= @SMOOTH_LEAST@) return;
    float blur = @BLUR_LEAST@ + @BLUR_MORE@ * blur_of(roughness);
    int turned = 2 * (texel.x & 1) - 1;
    float weights = 1.0;
    for (int i = 0; i < int(@REUSED_COUNT@); ++i) {
        ivec2 way = ivec2(REUSED[2 * i], REUSED[2 * i + 1]);
        ivec2 at = texel + turned * way;
        if (!water_at(at, other, further)) continue;
        float weight = bell(float(way.x * way.x + way.y * way.y), blur)
                     * pow(clamp(@NORMAL_SCALE@ * dot(normal, other), 0.0, 1.0), @NORMAL_PLACE@)
                     * bell(depth - further, @DEPTH_SIGMA@);
        weights += weight;
        o_color += weight * texelFetch(u_traced, at, 0);
    }
    o_color /= weights;
}
