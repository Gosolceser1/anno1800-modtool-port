uniform sampler2D u_input;      // the height
out vec4 o_wave;
float height(ivec2 texel) { return texelFetch(u_input, (texel + SIZE) % SIZE, 0).x; }
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy);
    float span = difference_span * PATCH / float(SIZE);
    o_wave = vec4((height(texel - ivec2(1, 0)) - height(texel + ivec2(1, 0))) / span,
                  (height(texel - ivec2(0, 1)) - height(texel + ivec2(0, 1))) / span, 0.0, 0.0);
}
