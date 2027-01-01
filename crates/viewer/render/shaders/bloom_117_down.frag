@HEAD@

uniform sampler2D u_image;
uniform int u_count;
uniform vec3 u_samples[@MOST@];  // offset in pixels, weight
void main() {
    vec2 uv = vec2(2 * game_pixel() + 1) / vec2(u_in);
    vec3 sum = vec3(0.0);
    for (int i = 0; i < u_count; ++i)
        sum += u_samples[i].z * texture(u_image, here(uv + u_samples[i].xy / vec2(u_in))).rgb;
    frag = vec4(sum, 1.0);
}
