#version 400 core
#define TEXELFETCH2D(name, at, level) fetched(name, ivec2(at))
#define GetTextureSize(name) textureSize(name, 0)
#define DYNAMIC_LOOP_HINT
// Outside a picture Direct3D reads zero.
vec4 fetched(sampler2D name, ivec2 at) {
    return any(lessThan(at, ivec2(0))) || any(greaterThanEqual(at, textureSize(name, 0)))
        ? vec4(0.0) : texelFetch(name, at, 0);
}
