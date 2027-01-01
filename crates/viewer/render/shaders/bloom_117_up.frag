@HEAD@

uniform sampler2D u_image;       // the smaller, blurrier level
uniform sampler2D u_sharper;
uniform float u_radius;
uniform float u_weight;
void main() {
    vec2 uv = gl_FragCoord.xy / vec2(u_out);
    vec3 blurred = vec3(0.0);
    for (int y = -1; y <= 1; ++y) for (int x = -1; x <= 1; ++x) {
        float weight = float((x == 0 ? 2 : 1) * (y == 0 ? 2 : 1)) / 16.0;
        blurred += weight * texture(u_image, uv + u_radius * vec2(x, y) / vec2(u_in)).rgb;
    }
    frag = vec4(mix(blurred, texelFetch(u_sharper, ivec2(gl_FragCoord.xy), 0).rgb, u_weight), 1.0);
}
