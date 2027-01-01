#version 330 core
#define fmod(x, y) ((x) - (y) * trunc((x) / (y)))
// Anno 117, skin_blur.fx SeparableSkinBlur: once across, once down. Its numbers are read from there; the noise function
// of the game is set in at the mark.
uniform sampler2D u_light;      // the soft light on skin; alpha: how far away, 0 where there is no skin
uniform sampler2D u_kind_of;    // cSkinBlurColor, cSkinBlurRadius
uniform ivec2 u_way;
uniform vec4 u_blur;            // samples to each side, how many of them turn, what the middle weighs, power of the depth
uniform float u_reach;          // of a sample at a distance of one, for a radius of one
out vec4 frag;

// @NOISE@

// The depth of the game is near / distance.
float near_weight(float far, float middle) {
    float share = 1.0 - abs(1.0 / far - 1.0 / middle) * min(far, middle);
    return pow(abs(share), u_blur.w);
}

void main() {
    ivec2 at = ivec2(gl_FragCoord.xy), last = textureSize(u_light, 0) - 1;
    vec4 middle = texelFetch(u_light, at, 0);
    if (middle.a <= 0.0) {
        frag = vec4(0.0);
        return;
    }
    vec4 kind = texelFetch(u_kind_of, at, 0);
    int samples = int(u_blur.x);
    float reach = u_reach / middle.a * kind.a;
    vec3 sum = middle.rgb * u_blur.z, all = vec3(u_blur.z);
    for (int i = -samples; i <= samples; ++i) {
        vec2 off = vec2(i * u_way);
        if (abs(i) <= int(u_blur.y) && i != 0) {
            float turn = fract(InterleavedGradientNoise(at.x, last.y - at.y, float(i + samples))) * 6.283185307179586;
            off = vec2(cos(turn) * off.x - sin(turn) * off.y, sin(turn) * off.x + cos(turn) * off.y);
        }
        vec4 own = texelFetch(u_light, clamp(at + ivec2(round(off * reach)), ivec2(0), last), 0);
        if (own.a <= 0.0) continue;
        float weight = 1.0 - abs(float(i) / float(samples + 1));
        weight *= weight * near_weight(own.a, middle.a);
        sum += own.rgb * weight * kind.rgb;
        all += weight * kind.rgb;
    }
    frag = vec4(sum / all, middle.a);
}
