#version 330 core
// A black hole as light goes round it, and the glowing disc of what it tears apart: one sees that
// over and under it too, because its light is bent. All of it is a look of the viewer's own.
//
// Near it lengths are its own radii (Schwarzschild's). There light goes as if something pulled it
// with 1.5 h h / r^4, h: how far from the middle it would have passed (the null geodesics as an
// equation of motion). What passes nearer than SHADOW falls in: that is the black which one sees.
in vec2 v_at;
uniform mat4 u_view;
uniform sampler2D u_picture;
uniform vec3 u_sh[9], u_sun_col;
uniform float u_fed;            // how much it has swallowed, 0 to 1: with that its disc glows
uniform float u_clock;          // seconds that its disc has turned
out vec4 frag;
const float REACHES = 5.0;
const float BENDS = 2.2;        // the square of the ring in which all that is right behind it is seen
const float SHADOW = 2.598;
const float FAR = REACHES * SHADOW;
const int STEPS = 72;
const vec2 DISC = vec2(3.0, 11.0);      // from where to where it reaches
const float TURNS = 9.0;                // radians a second at a radius of 1, as Kepler has it
const float FLOWS = 2.4;                // seconds until what it is made of is mixed anew

float by_chance(vec2 at) {
    vec3 own = fract(vec3(at.xyx) * 0.1031);
    own += dot(own, own.yzx + 33.33);
    return fract((own.x + own.y) * own.z);
}
// *around*: how many of these go once round it.
float wisps(vec2 at, float around) {
    vec2 own = floor(at), share = at - own;
    share = share * share * (3.0 - 2.0 * share);
    vec2 beside = vec2(mod(own.x, around), mod(own.x + 1.0, around));
    return mix(mix(by_chance(vec2(beside.x, own.y)), by_chance(vec2(beside.y, own.y)), share.x),
               mix(by_chance(vec2(beside.x, own.y + 1.0)), by_chance(vec2(beside.y, own.y + 1.0)),
                   share.x), share.y);
}
// How thick it is at that radius and angle: threads that what is inside of them overtakes. They
// would wind up for ever, so two of them take turns.
float threads(float radius, float angle) {
    float found = 0.0;
    for (int own = 0; own < 2; own++) {
        float share = fract(u_clock / FLOWS + 0.5 * float(own));
        float gone = angle - TURNS * pow(radius, -1.5) * (share - 0.5) * FLOWS;
        float round = gone / 6.2831853;
        float thick = 0.6 * wisps(vec2(round * 9.0, radius * 1.7 + 40.0 * float(own)), 9.0)
            + 0.4 * wisps(vec2(round * 23.0, radius * 5.0 + 90.0 * float(own)), 23.0);
        found += thick * (1.0 - abs(2.0 * share - 1.0));
    }
    return found;
}
// The light and the thickness of the disc at *place*, seen along *ray*; *up*: the way through it.
vec4 disc(vec3 place, vec3 ray, vec3 up, vec3 right, float bright) {
    float radius = length(place);
    if (radius <= DISC.x || radius >= DISC.y) return vec4(0.0);
    vec3 ahead = cross(right, up);      // the way round that the pieces go (`Scene::around`)
    float angle = atan(dot(place, ahead), dot(place, right));
    float edge = smoothstep(DISC.x, DISC.x + 0.5, radius)
        * (1.0 - smoothstep(0.45 * DISC.y, DISC.y, radius));
    float thick = edge * smoothstep(0.15, 0.75, threads(radius, angle)) * u_fed;
    // Hot inside, red outside; what comes towards us is brighter.
    float hot = pow(DISC.x / radius, 1.5);
    vec3 glows = mix(vec3(1.0, 0.22, 0.05), vec3(1.0, 0.86, 0.68), smoothstep(0.15, 0.9, hot));
    float comes = -dot(normalize(cross(place, up)), ray);
    float fast = 0.35 * sqrt(DISC.x / radius);
    float shines = pow(1.0 / (1.0 - fast * comes), 3.0);
    return vec4(glows * bright * 7.0 * hot * hot * shines, 1.0) * clamp(thick, 0.0, 0.95);
}

void main() {
    float far = length(v_at);
    if (far >= REACHES) discard;
    vec2 size = vec2(textureSize(u_picture, 0));
    // Light that passes nearer is bent more: near the ring one sees the other side. At its reach
    // nothing is left of it.
    float calm = 1.0 - smoothstep(0.45 * REACHES, REACHES, far);
    float from = far - BENDS / max(far, 0.5) * calm;
    vec2 way = v_at / max(far, 1e-4);
    // One half width of it on the screen, of the picture's height, is the change of v_at.
    vec2 each = vec2(1.0) / max(vec2(length(dFdx(v_at)), length(dFdy(v_at))), vec2(1e-6));
    vec2 at = (gl_FragCoord.xy + way * (from - far) * each) / size;
    // Beyond the edge of the picture nothing is known: turned back there.
    at = 1.0 - abs(1.0 - mod(at, 2.0));
    vec4 behind = texture(u_picture, at);
    float soft = max(fwidth(far), 0.02);
    // It is darker towards it and black in it: so is what the picture does not cover, the
    // background, which comes behind it later.
    float lit = (smoothstep(1.0, 2.0, far) * 0.75 + 0.25) * smoothstep(1.0 - soft, 1.0 + soft, far);
    frag = vec4(behind.rgb * lit, 1.0 - (1.0 - behind.a) * lit);
    // A thin edge of light goes round, of all that is behind it.
    vec3 light = max(u_sh[0], vec3(0.0)) + 0.3 * u_sun_col;
    float bright = max(dot(light, vec3(0.2126, 0.7152, 0.0722)), 0.02);
    float edge = exp(-pow((far - 1.03) / max(0.035, soft), 2.0));
    frag = mix(frag, vec4(vec3(1.0, 0.72, 0.42) * bright * 2.5, 1.0), edge);
    if (u_fed <= 0.0) return;
    // The way of the light, from the eye on, through the disc.
    vec3 up = normalize(mat3(u_view) * vec3(0.0, 1.0, 0.0));
    vec3 right = normalize(mat3(u_view) * vec3(1.0, 0.0, 0.0));
    vec3 place = vec3(v_at * SHADOW, FAR), ray = vec3(0.0, 0.0, -1.0);
    float turns = 1.5 * dot(place.xy, place.xy);
    vec4 found = vec4(0.0);
    for (int step = 0; step < STEPS; step++) {
        float radius = length(place);
        if (radius < 1.0 || (ray.z * place.z > 0.0 && radius > FAR)) break;
        float long = clamp(0.22 * radius, 0.05, 2.0);
        ray -= 0.5 * long * turns * place / pow(radius, 5.0);
        vec3 next = place + ray * long;
        ray -= 0.5 * long * turns * next / pow(max(length(next), 0.5), 5.0);
        float over = dot(place, up), under = dot(next, up);
        if (over * under < 0.0) {
            vec4 own = disc(mix(place, next, over / (over - under)), normalize(ray), up, right,
                            bright);
            found += (1.0 - found.a) * own;
            if (found.a > 0.97) break;
        }
        place = next;
    }
    frag = found + (1.0 - found.a) * frag;
}
