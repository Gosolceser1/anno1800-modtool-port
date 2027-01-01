uniform sampler2D u_picture;
uniform sampler2D u_depth;      // 0 near, 1 far, rows upwards
uniform vec2 u_planes;          // the camera's near and far plane
#define SAMPLETEXTURE2D_UPSCALED(name, sampler_, uv) texture(u_picture, uv)
#define RENDERTARGETCOORDS2D(uv, cropped) (uv)
float copied_depth(vec2 uv) { return textureLod(u_depth, vec2(uv.x, 1.0 - uv.y), 0.0).r; }
uniform vec4 cLightConstants[192];
float GetUndiscoveredCoverage(vec3 at) { return 0.0; }
uniform float cLightSettings;   // 1 for squares, 0 for meshes
