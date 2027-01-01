struct BRDFInput {
    vec2 PixelPos; vec3 PositionWS, NormalWS; float Albedo, Glow, Metallic, Gloss;
};
struct PSOutRTTDefault { vec4 Color; };
struct SceneInfo { float RefractionDepthWS; };
#define PackRTTDefault(made)
uniform vec3 u_sh[9];
uniform vec3 u_sun_dir, u_sun_col;
const float M_PI = 3.14159265359;
float g_spec_scale = 1.0;
uniform mat4 u_into_scene;  // from the island's own space
uniform int u_env_has_cubes; // 0: the light of a studio
uniform float u_env_max_lod;
uniform samplerCube u_env_specular;
uniform sampler2D u_brdf_map;
#define u_anno_mode 1
// Of ComputeAmbientLighting and ComputeDirectionalLighting with the flags the lava sets: no ambient
// occlusion, no reflections of the scene, no bounced light.
