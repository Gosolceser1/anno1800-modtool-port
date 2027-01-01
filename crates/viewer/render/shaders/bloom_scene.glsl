uniform sampler2D u_scene;
uniform sampler2D u_glow;
vec4 scene_at(ivec2 pixel) {
    if (any(lessThan(pixel, ivec2(0))) || any(greaterThanEqual(pixel, u_in))) return vec4(0.0);
    ivec2 at = ivec2(pixel.x, u_in.y - 1 - pixel.y);
    vec4 scene = texelFetch(u_scene, at, 0);
    return vec4(scene.rgb + texelFetch(u_glow, at, 0).rgb, scene.a);
}
