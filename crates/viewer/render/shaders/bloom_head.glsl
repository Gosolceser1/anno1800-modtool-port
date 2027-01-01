#version 330 core
uniform ivec2 u_in;              // size of the texture read
uniform ivec2 u_out;             // size of the texture written
out vec4 frag;
ivec2 game_pixel() {
    return ivec2(int(gl_FragCoord.x), u_out.y - 1 - int(gl_FragCoord.y));
}
vec2 here(vec2 game_uv) { return vec2(game_uv.x, 1.0 - game_uv.y); }
