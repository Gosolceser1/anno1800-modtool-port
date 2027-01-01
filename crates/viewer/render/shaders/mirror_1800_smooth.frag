#version 330 core
uniform sampler2D u_color;
uniform sampler2D u_blur;
uniform vec2 u_axis;
out vec4 o_color;
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy);
    ivec2 size = textureSize(u_color, 0);
    // Where there is no water the result says so: the water shader leaves
    // those texels out, as the game does by their normal.
    if (texelFetch(u_blur, texel, 0).g <= 0.0) { o_color = vec4(0.0, 0.0, 0.0, -1.0); return; }
    float blur = 0.0;
    for (int y = -1; y <= 1; ++y)
        for (int x = -1; x <= 1; ++x)
            blur += texelFetch(u_blur, clamp(texel + ivec2(x, y) * 2, ivec2(0), size - 1), 0).r;
    blur = @BLUR_BASE@ + @BLUR_SHARE@ * (@BLUR_FLOOR@ + blur / 9.0);
    vec4 sum = vec4(0.0);
    float weights = 0.0;
    int reach = int(@KERNEL@);
    for (int i = -reach; i <= reach; ++i) {
        vec2 at = (gl_FragCoord.xy + float(i) * u_axis * pow(blur, @KERNEL_POWER@) * @KERNEL_SCALE@)
                / vec2(size);
        float weight = float(reach - abs(i) + 1) * textureLod(u_blur, at, 0.0).g;
        sum += max(textureLod(u_color, at, 0.0), 0.0) * weight;
        weights += weight;
    }
    o_color = weights > 0.0 ? sum / weights : sum;
}
