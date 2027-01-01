@HEAD@

uniform sampler2D u_image;
uniform vec2 u_dir;
uniform float u_scale;
uniform int u_count;             // samples on one side
uniform float u_steps[@MOST@];
uniform float u_weights[@MOST@]; // the middle one first
void main() {
    vec2 uv = gl_FragCoord.xy / vec2(u_out), texel = 1.0 / vec2(u_in);
    vec3 sum = texture(u_image, uv).rgb * u_weights[0];
    float total = u_weights[0];
    for (int i = 0; i < u_count; ++i) {
        vec2 away = u_dir * (texel * u_steps[i] * u_scale + texel * 0.5);
        sum += (texture(u_image, uv + away).rgb + texture(u_image, uv - away).rgb)
             * u_weights[i + 1];
        total += 2.0 * u_weights[i + 1];
    }
    frag = vec4(sum / total, 1.0);
}
