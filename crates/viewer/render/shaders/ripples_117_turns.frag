uniform sampler2D u_input;
uniform int u_part;             // inPartSize
uniform int u_rows;             // 0: along the columns, 1: along the rows
uniform int u_last;             // 1: keep the height (StoreRow), its sign corrected
out vec4 o_wave;
vec2 stored(int index, ivec2 texel) {
    return texelFetch(u_input, u_rows == 1 ? ivec2(index, texel.y)
                                           : ivec2(texel.x, index), 0).xy;
}
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy);
    int target = u_rows == 1 ? texel.x : texel.y;
    int in_part = target % u_part;
    int thread = target / (2 * u_part) * u_part + in_part;
    float angle = -PI / float(u_part) * float(in_part);
    vec2 w = vec2(cos(angle), sin(angle));
    vec2 even = stored(thread, texel);
    vec2 odd = stored(thread + SIZE / 2, texel);
    odd = vec2(w.x * odd.x - w.y * odd.y, w.y * odd.x + w.x * odd.y);
    vec2 sum = target % (2 * u_part) < u_part ? even + odd : even - odd;
    if (u_last == 1) sum = vec2(((texel.x + texel.y) & 1) == 1 ? -sum.x : sum.x, 0.0);
    o_wave = vec4(sum, 0.0, 0.0);
}
