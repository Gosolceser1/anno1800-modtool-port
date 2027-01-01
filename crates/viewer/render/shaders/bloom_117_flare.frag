@HEAD@

uniform sampler2D u_image;
uniform float u_ghost_strength;
uniform float u_halo_strength;
uniform float u_dispersal;
uniform float u_halo_size;
uniform float u_distortion;
uniform int u_ghosts;
vec3 split_sample(vec2 at, vec2 direction, float drift) {
    return vec3(texture(u_image, at - direction * drift).r, texture(u_image, at).g,
                texture(u_image, at + direction * drift).b);
}
void main() {
    vec2 uv = 1.0 - gl_FragCoord.xy / vec2(u_out);
    vec2 ghost = (0.5 - uv) * (u_dispersal / float(u_ghosts));
    if (length(ghost) < 0.001) ghost = vec2(1.0, 0.0);
    vec2 direction = normalize(ghost);
    float drift = u_distortion / float(u_out.x), corner = length(vec2(0.5));
    vec3 sum = vec3(0.0);
    for (int i = 0; i < u_ghosts; ++i) {
        vec2 at = clamp(uv + ghost * float(i), 0.0, 1.0);
        float weight = pow(abs(1.0 - length(0.5 - at) / corner), 10.0);
        sum += u_ghost_strength * weight * split_sample(at, direction, drift);
    }
    vec2 halo = direction * u_halo_size;
    float weight = pow(abs(1.0 - length(0.5 - fract(uv + halo)) / corner), 5.0);
    frag = vec4(sum + u_halo_strength * weight * split_sample(uv + halo, direction, drift), 1.0);
}
