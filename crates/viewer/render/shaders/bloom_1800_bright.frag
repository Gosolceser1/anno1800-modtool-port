@HEAD@
@SCENE@

uniform float u_bias;
uniform float u_brightness;
uniform float u_post_blur;
uniform float u_limit;
void main() {
    vec3 sum = vec3(0.0);
    for (int y = 0; y < 2; ++y) for (int x = 0; x < 2; ++x) {
        // int2(Position.xy * 2 + (x, y)) with Position at the pixel's middle.
        vec3 light = clamp(scene_at(game_pixel() * 2 + 1 + ivec2(x, y)).rgb, 0.0, u_limit);
        sum += mix(max(light - u_bias, 0.0) * u_brightness, light, u_post_blur);
    }
    frag = vec4(sum / 4.0, 1.0);
}
