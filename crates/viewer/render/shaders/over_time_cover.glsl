// OURS: the game has no empty background, this program has. How much of a pixel the scene covers
// goes the same ways as its light, so that both fit together.
uniform sampler2D u_cover_now;
uniform sampler2D u_cover_last;
void cover_joined(ivec2 at, ivec2 before, float share) {
    float now = fetched(u_cover_now, at).r;
    imageStore(o_cover, at, vec4(mix(fetched(u_cover_last, before).r, now, share)));
}
void cover_filtered(ivec2 at, vec2 before, float share) {
    float now = fetched(u_cover_now, at).r;
    float low = now, high = now;
    for (int y = -1; y <= 1; ++y) for (int x = -1; x <= 1; ++x) {
        float own = texelFetch(u_cover_now, clamp(at + ivec2(x, y), ivec2(0), u_size - 1), 0).r;
        low = min(low, own);
        high = max(high, own);
    }
    float last = clamp(textureLod(u_cover_last, before, 0.0).r, low, high);
    imageStore(o_cover, at, vec4(mix(last, now, share)));
}
