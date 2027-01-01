#version 330 core
// The build grid of a game: gsBuildGrid of its misc.fx, a corner at a time. What the game works out for a whole tile
// (`build_grid.rs`) comes with the corner.
layout(location = 0) in vec4 a_ends;      // x and z where this corner stands, and where the other end of its line does
layout(location = 1) in vec4 a_how;       // 0: a tile, 1: a line, 2: the edge; to which side; 1: the end, not the start;
                                          // the viewer's: how much is there, none under the ground of a region
uniform mat4 u_proj;
uniform mat4 u_view;
uniform float u_level;                    // the height of the ground
uniform vec2 u_middle;                    // of the grid
uniform vec2 u_thick;                     // cBuildGridLineThickness, cBuildGridBorderThickness
uniform vec4 u_colors[3];
flat out vec4 v_color;
out vec2 v_from_middle;
out float v_bare;

vec4 seen(vec2 at) { return u_proj * u_view * vec4(at.x, u_level, at.y, 1.0); }

void main() {
    int kind = int(a_how.x + 0.5);
    vec4 own = seen(a_ends.xy);
    if (kind > 0) {
        vec4 other = seen(a_ends.zw);
        // As the game does it: before the division by w, and in parts of the picture, so that a line down the picture is
        // wider than one across it.
        vec2 dir = normalize(a_how.z > 0.5 ? own.xy - other.xy : other.xy - own.xy);
        own.xy += vec2(dir.y, -dir.x) * own.w * u_thick[kind - 1] * a_how.y;
    }
    gl_Position = own;
    v_color = u_colors[kind];
    v_bare = a_how.w;
    v_from_middle = a_ends.xy - u_middle;
}
