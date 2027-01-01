
uniform mat3 u_ground_from;     // (x, y, 1) of a pixel -> its place on the ground (x, z), times w
uniform vec3 u_ground_middle;   // (x, z) that the lines fade away from, how far they reach
uniform vec4 u_ground_look;     // how strong: tile lines, each fifth, the plot's corners, the shade
uniform vec4 u_ground_color;    // what the lines are mixed with; how wide they are, in pixels
uniform vec2 u_ground_start;    // where a tile begins
uniform vec4 u_ground_box;      // around the plot: low x and z, high x and z
uniform vec3 u_ground_corners[64];     // of the plot: x, z, 1 where an outline begins
uniform int u_ground_corner_count;
uniform float u_ground_axes;    // 1: the model's own axes are shown
uniform vec3 u_ground_area;     // the ground that it works on: low x and z, how strong it is
uniform ivec2 u_ground_area_size;      // its tiles along x and z; 0: none
uniform int u_ground_area_tiles[512];  // four bits a tile, its quarters at +x, +z, -x and -z
uniform vec3 u_ground_cover;    // the ground of a region on it: low x and z, how far its places are apart; 0: none
uniform ivec2 u_ground_cover_size;     // its places: then the four bits are how much lies at each, in fifteenths

struct Ground {
    float line;                 // how strong the line here is
    float shade;                // how much of the light is gone at the foot of the model
    vec4 axis;                  // the colour of one of the model's axes, and how much of it
};

// How much of a pixel is covered by a line *wide* pixels wide that is *off* its middle.
float ground_cover(float wide, float off) {
    return clamp(0.5 * wide + 0.5 - off, 0.0, 1.0);
}

// How strong the tile lines across one axis are *at* a place on it; *per*: tiles in a pixel.
// Lines that come too close together fade, and those five times as far apart go on for them.
float ground_lines(float at, float per) {
    float wide = u_ground_color.a, strongest = 0.0;
    for (float cell = 1.0; cell < 2000.0; cell *= 5.0) {
        float apart = cell / per / wide;
        float strength = mix(u_ground_look.x, u_ground_look.y, smoothstep(60.0, 150.0, apart))
                         * smoothstep(7.0, 24.0, apart);
        float off = abs(fract(at / cell + 0.5) - 0.5) * cell / per;
        strongest = max(strongest, strength * ground_cover(wide, off));
        if (apart > 150.0) break;       // those further apart are among these
    }
    return strongest;
}

// x: how strong the edge of the plot is *at* a place, most of all at its corners; y: how many
// tiles outside the plot that is. *change*: how the place changes from pixel to pixel.
vec2 ground_plot(vec2 at, mat2 change) {
    float strongest = 0.0, outside = 1e6;                       // of the outlines so far
    float edge = 0.0, nearest = 1e12;                           // of the one at hand
    bool inside = false;
    for (int i = 1; i < u_ground_corner_count; ++i) {
        vec3 last = u_ground_corners[i - 1], next = u_ground_corners[i];
        if (next.z > 0.0) {     // that one is complete. What lies inside another is no edge
            float away = inside ? -sqrt(nearest) : sqrt(nearest);
            strongest = max(away > -0.01 ? strongest : 0.0, outside > -0.01 ? edge : 0.0);
            outside = min(outside, away);
            edge = 0.0; nearest = 1e12; inside = false;
            continue;
        }
        vec2 from = at - last.xy, side = next.xy - last.xy;
        float size = length(side);
        vec2 along = side / size, across = vec2(-along.y, along.x);
        float went = dot(from, along), to_corner = min(went, size - went);  // under 0 past it
        vec2 gap = from - along * clamp(went, 0.0, size);
        nearest = min(nearest, dot(gap, gap));
        if ((last.y > at.y) != (next.y > at.y) && from.x < side.x * from.y / side.y)
            inside = !inside;
        float off = max(abs(dot(from, across)) / length(across * change),
                        -to_corner / length(along * change));
        edge = max(edge, mix(1.0, 0.45, smoothstep(0.30, 0.55, to_corner))
                         * ground_cover(1.5 * u_ground_color.a, off));
    }
    return vec2(strongest, outside);
}

// 1: that place, in tiles from the low corner of the area, lies in it.
float ground_in_area(vec2 at) {
    ivec2 tile = ivec2(floor(at));
    if (any(lessThan(tile, ivec2(0))) || any(greaterThanEqual(tile, u_ground_area_size)))
        return 0.0;
    int number = tile.y * u_ground_area_size.x + tile.x;
    vec2 past = at - vec2(tile) - 0.5;
    int quarter = abs(past.x) > abs(past.y) ? (past.x > 0.0 ? 0 : 2) : (past.y > 0.0 ? 1 : 3);
    return float((u_ground_area_tiles[number / 8] >> (4 * (number % 8) + quarter)) & 1);
}

float ground_cover_at(ivec2 own) {
    if (any(lessThan(own, ivec2(0))) || any(greaterThanEqual(own, u_ground_cover_size))) return 0.0;
    int number = own.y * u_ground_cover_size.x + own.x;
    return float((u_ground_area_tiles[number / 8] >> (4 * (number % 8))) & 15) / 15.0;
}

// How much ground of a region lies *at* a place (ground.rs Cover::at): no line is there.
float ground_covered(vec2 at) {
    if (u_ground_cover.z <= 0.0) return 0.0;
    vec2 own = (at - u_ground_cover.xy) / u_ground_cover.z, part = fract(own);
    ivec2 low = ivec2(floor(own));
    return mix(mix(ground_cover_at(low), ground_cover_at(low + ivec2(1, 0)), part.x),
               mix(ground_cover_at(low + ivec2(0, 1)), ground_cover_at(low + ivec2(1, 1)), part.x), part.y);
}

// How strong the area is *at* a place: its rim twice as strong as what lies in it.
float ground_area(vec2 at, mat2 change) {
    if (u_ground_area_size.x == 0) return 0.0;
    vec2 low = at - u_ground_area.xy;
    if (any(lessThan(low, vec2(-2.0))) || any(greaterThan(low, vec2(u_ground_area_size) + 2.0)))
        return 0.0;
    float inside = 0.0;         // of eight places around the pixel, as far away as a line is wide
    for (int i = 0; i < 8; ++i) {
        float turn = 0.7853982 * (float(i) + 0.5);
        inside += ground_in_area(low + change * vec2(cos(turn), sin(turn)) * u_ground_color.a);
    }
    inside /= 8.0;
    return u_ground_area.z * (inside + 4.0 * inside * (1.0 - inside));
}

// What a pixel shows of the ground. All samples of a pixel get the same: it is smooth already.
Ground ground_here() {
    Ground found = Ground(0.0, 0.0, vec4(0.0));
    vec3 seen = u_ground_from * vec3(floor(gl_FragCoord.xy) + 0.5, 1.0);
    if (u_ground_look.y <= 0.0 || seen.z <= 0.0) return found;  // no grid, or over the horizon
    vec2 at = seen.xy / seen.z;
    float far = distance(at, u_ground_middle.xy) / u_ground_middle.z;
    if (far >= 1.0) return found;
    mat2 change = mat2(u_ground_from[0].xy - at * u_ground_from[0].z,
                       u_ground_from[1].xy - at * u_ground_from[1].z) / seen.z;
    vec2 per = vec2(length(vec2(change[0].x, change[1].x)), length(vec2(change[0].y, change[1].y)));
    vec2 tile = at - u_ground_start;
    float fade = 1.0 - smoothstep(0.25, 1.0, far);
    found.line = max(ground_lines(tile.x, per.x), ground_lines(tile.y, per.y)) * fade;
    if (u_ground_corner_count > 0 && all(greaterThan(at, u_ground_box.xy - 2.0))
            && all(lessThan(at, u_ground_box.zw + 2.0))) {
        vec2 plot = ground_plot(at, change);
        found.line = max(found.line, u_ground_look.z * plot.x);
        found.shade = u_ground_look.w * (1.0 - smoothstep(-0.9, 1.1, plot.y));
    }
    float area = min(ground_area(at, change), 1.0);
    found.line = (area + found.line * (1.0 - area)) * (1.0 - ground_covered(at));
    if (u_ground_axes > 0.0) {      // the X axis is where z is 0
        float x_axis = ground_cover(u_ground_color.a, abs(at.y) / per.y) * fade;
        float z_axis = ground_cover(u_ground_color.a, abs(at.x) / per.x) * fade;
        found.axis = x_axis > z_axis ? vec4(0.62, 0.22, 0.24, x_axis)
                                     : vec4(0.36, 0.58, 0.18, z_axis);
    }
    return found;
}

// How much ground of a region lies where this pixel sees the ground, also where no grid is drawn.
float ground_of_region() {
    if (u_ground_cover.z <= 0.0) return 0.0;
    vec3 seen = u_ground_from * vec3(floor(gl_FragCoord.xy) + 0.5, 1.0);
    return seen.z <= 0.0 ? 0.0 : ground_covered(seen.xy / seen.z);
}

// *behind*, a colour as the screen shows it, with the ground on it.
vec3 with_ground(vec3 behind) {
    Ground here = ground_here();
    vec3 shown = mix(behind * (1.0 - here.shade), u_ground_color.rgb, here.line);
    if (here.shade > 0.0)           // so little is lost over so many pixels: no steps in it
        shown += (fract(52.9829189 * fract(dot(floor(gl_FragCoord.xy),
                                               vec2(0.06711056, 0.00583715)))) - 0.5) / 255.0;
    return mix(shown, here.axis.rgb, here.axis.a);
}

// The same for *light* that is still to be turned into colours of the screen. A line darkens
// what it crosses, so it shows as well in the shade of a studio's picture as in its sun.
vec3 light_with_ground(vec3 light) {
    Ground here = ground_here();
    light *= pow(1.0 - here.shade, 2.2) * exp2(-7.0 * here.line);
    return mix(light, pow(here.axis.rgb, vec3(2.2)), here.axis.a);
}
