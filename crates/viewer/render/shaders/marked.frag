#version 330 core
// The line around what the mask shows (app/gl_outline.py). In the mask the first two numbers are
// those of the material, from 1; where nothing is, both are 0. The others are those of the piece,
// from 1, or 0 of a model that is whole.
uniform sampler2D u_mask;
uniform vec3 u_color;
uniform int u_width;
uniform int u_some;            // 1: only of the pieces that have their bit
uniform uvec4 u_pieces[256];
out vec4 frag;
bool there(ivec2 at) {
    vec4 number = texelFetch(u_mask, at, 0);
    if (number.r + number.g <= 0.0) return false;
    if (u_some == 0) return true;
    int piece = int(number.b * 255.0 + 0.5) + 256 * int(number.a * 255.0 + 0.5) - 1;
    if (piece < 0 || piece >= 32768) return false;
    return ((u_pieces[piece >> 7][(piece >> 5) & 3] >> uint(piece & 31)) & 1u) == 1u;
}
void main() {
    ivec2 here = ivec2(gl_FragCoord.xy);
    ivec2 last = textureSize(u_mask, 0) - 1;
    if (there(here)) discard;
    float nearest = 1e6;
    for (int y = -u_width; y <= u_width; ++y)
        for (int x = -u_width; x <= u_width; ++x)
            if (there(clamp(here + ivec2(x, y), ivec2(0), last)))
                nearest = min(nearest, length(vec2(x, y)));
    float cover = clamp(float(u_width) + 0.5 - nearest, 0.0, 1.0);
    if (cover <= 0.0) discard;
    frag = vec4(u_color, cover);
}
