// The scene as the game's passes want it: light, depth, how each pixel moved, what is seen through.
uniform sampler2D u_scene;     // rgb: light over nothing, a: how much is covered
uniform sampler2D u_depth;
uniform sampler2D u_moved;     // movement.frag; b: 1 is seen through, a: how far away, 0 where only the camera moved
uniform mat4 u_to_eye;         // from the picture as it was drawn, shifted, to the eye
uniform mat4 u_to_now;         // to where that is without the shift
uniform mat4 u_to_then;        // and where it was in the picture before
void main() {
    ivec2 at = ivec2(gl_GlobalInvocationID.xy);
    if (any(greaterThanEqual(at, u_size))) return;
    ivec2 own = ivec2(at.x, u_size.y - 1 - at.y);
    vec4 scene = texelFetch(u_scene, own, 0);
    vec4 moved = texelFetch(u_moved, own, 0);
    float depth = texelFetch(u_depth, own, 0).r;
    vec4 place = vec4((vec2(own) + 0.5) / vec2(u_size) * 2.0 - 1.0, depth * 2.0 - 1.0, 1.0);
    vec4 eye = u_to_eye * place;
    vec2 way = moved.xy;
    float away = -eye.z / eye.w;
    bool level = u_to_eye[2][3] == 0.0; // without perspective there is no such distance
    bool through = moved.a > 0.0 && moved.b > 0.5;
    // What was drawn after the normals (rubble, guns) can hide what moved behind it.
    // Twice the slack of movement.frag, as the picture has half floats.
    bool hidden = !through && !level && abs(moved.a - away) > 0.004 * away;
    if (moved.a <= 0.0 || hidden) {
        vec4 now = u_to_now * place;
        vec4 then = u_to_then * place;
        way = then.xy / then.w - now.xy / now.w;
    }
    imageStore(o_color, at, vec4(max(scene.rgb, 0.0), 1.0));
    imageStore(o_depth, at, vec4(depth < 1.0 ? -eye.w / eye.z : 0.0));
    imageStore(o_moved, at, vec4(way, 0.0, 0.0));
    imageStore(o_stencil, at, vec4(through ? float(SEEN_THROUGH) / 255.0 : 0.0));
    imageStore(o_cover, at, vec4(clamp(scene.a, 0.0, 1.0)));
}
