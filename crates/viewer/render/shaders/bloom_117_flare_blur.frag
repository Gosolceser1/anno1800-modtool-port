@HEAD@

uniform sampler2D u_image;
uniform vec2 u_dir;
uniform int u_count;             // the middle sample included
uniform vec3 u_samples[@MOST@];  // offset in pixels, weight, 0
vec3 mirrored(vec2 pixel) {
    vec2 uv = mod(pixel / vec2(u_in), 2.0);
    return texture(u_image, 1.0 - abs(1.0 - uv)).rgb;
}
void main() {
    vec3 sum = u_samples[0].y * mirrored(gl_FragCoord.xy);
    for (int i = 1; i < u_count; ++i) {
        vec2 away = u_samples[i].x * u_dir;
        sum += u_samples[i].y * (mirrored(gl_FragCoord.xy - away) + mirrored(gl_FragCoord.xy + away));
    }
    frag = vec4(sum, 1.0);
}
