uniform sampler2D u_input;      // SPECTRUM_SHADER's
uniform float u_seconds;        // cWaveTime
out vec4 o_wave;
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy);
    vec2 a = texelFetch(u_input, texel.yx, 0).xy;
    vec2 b = texelFetch(u_input, SIZE - 1 - texel.yx, 0).xy;    // not the conjugate (:263)
    float turn = texelFetch(u_input, texel, 0).z * u_seconds;
    float s = sin(turn), c = cos(turn);
    o_wave = vec4((a.x + b.x) * c - (a.y - b.y) * s,
                  (a.x - b.x) * s + (a.y + b.y) * c, 0.0, 0.0);
}
