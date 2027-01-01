uniform vec2 cClusterFlowRecTerrainSize;
uniform sampler2D cFlowTerrainHeightTex;
const bool g_UseHighPrecisionTerrainHeightSampling = false;
#define SAMPLETEXTURE2D_LOD(name, sampler_, at, level) \
    vec4((textureLod(name, at, level).r * 32767.0 + 32768.0) / 65536.0, 0.5, 0.0, 0.0)
#define GATHERTEXTURE2D_R(name, sampler_, at) textureGather(name, at, 0)
#define GATHERTEXTURE2D_G(name, sampler_, at) vec4(0.5)
