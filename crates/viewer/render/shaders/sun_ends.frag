#version 330 core
// Where the parts of the sun's shadow end: split.rs `ends` and `Ends::next`, on the card.
// First texel: the ends; second: whether they still glide.
uniform sampler2D u_from;       // the nearest distance, and the farthest negated
uniform sampler2D u_last;       // what this gave for the picture before
uniform vec2 u_within;          // no nearer, no farther
uniform vec4 u_power;           // of each part; 0: it ends at u_fixed
uniform vec4 u_factor, u_fixed;
uniform vec4 u_stays;           // how much of the last ends stays
uniform float u_seen;           // so much of an end is a step that is seen
layout(location = 0) out vec4 o_found;
void main() {
    vec4 found = texelFetch(u_from, ivec2(0), 0);
    float near = max(found.x, u_within.x), far = min(-found.y, u_within.y);
    vec4 wanted = u_fixed;
    for (int i = 0; i < 4; ++i) {
        if (u_power[i] > 0.0) wanted[i] = near * pow(far / near, u_power[i]) * u_factor[i];
    }
    vec4 last = texelFetch(u_last, ivec2(0), 0), ends = wanted;
    for (int i = 0; i < 4; ++i) {   // where nothing stays there may be nothing yet
        if (u_stays[i] > 0.0) ends[i] += (last[i] - ends[i]) * u_stays[i];
    }
    bool moving = any(greaterThan(abs(ends - wanted), wanted * u_seen));
    o_found = int(gl_FragCoord.x) == 1 ? vec4(moving ? 1.0 : 0.0) : moving ? ends : wanted;
}
