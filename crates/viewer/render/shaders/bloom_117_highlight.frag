@HEAD@
@SCENE@

uniform float u_threshold;       // already divided by the eye's exposure
uniform float u_power;
@GRADE@
vec3 graded(ivec2 pixel) {
    vec4 light = scene_at(pixel);
    if (light.a <= 0.0) return color_grade(light.rgb);
    return color_grade(light.rgb / light.a) * light.a;
}
void main() {
    // One linear sample between four pixels.
    ivec2 first = game_pixel() * 2;
    ivec2 last = u_in - 1;
    vec3 sum = (graded(min(first, last)) + graded(min(first + ivec2(1, 0), last))
              + graded(min(first + ivec2(0, 1), last)) + graded(min(first + 1, last))) / 4.0;
    if (any(isinf(sum)) || any(isnan(sum))) sum = vec3(0.0);
    float norm = length(sum);
    frag = vec4(norm < u_threshold ? vec3(0.0)
                : sum * pow(max(norm - u_threshold, 0.0), u_power) / norm, 1.0);
}
