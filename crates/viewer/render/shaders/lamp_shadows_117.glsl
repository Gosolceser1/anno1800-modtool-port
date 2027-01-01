#define rcp(x) (1.0 / (x))
void cone_axes(vec3 away, out vec3 x, out vec3 y) {
    float turn = away.z < 0.0 ? -1.0 : 1.0;
    float a = -1.0 / (turn + away.z), b = away.x * away.y * a;
    x = vec3(1.0 + turn * away.x * away.x * a, turn * b, -turn * away.x);
    y = vec3(b, turn + away.y * away.y * a, -away.y);
}
//@ lookup
uniform sampler2DShadow u_lamp_atlas;   // cLocalShadowAtlas: 1 near the lamp, 0 at its reach
#define SHADOW_MUL(v, m) ((m) * (v))
#define GET_TEXTURE2D_SIZE(map, size) size = textureSize(map, 0)
#define SAMPLETEXTURE2D_CMP(map, how, at) texture(map, (at).xyz)
#define cLocalShadowAtlas u_lamp_atlas
@SHIPPED@
// What the lamp at u_lamp[at] leaves at p, or 0 where the game goes on to the next lamp. The
// game's angle also changes with the time (cTimer). A lamp has a map of what stands still and one of what moves, and
// what both let through is multiplied (functions_lighting_base.fxh, ShadowStatic and ShadowDynamic).
// *own*: 1 + column + rows of the smallest tiles + levels above them, and half of how much of its shadow is there; 0: none.
ShadowAtlasSlot lamp_slot(float own) {
    int at = int(own) - 1;
    if (at < 0) return ShadowAtlasSlot(vec2(0.0), 0.0, 1.0);
    vec2 corner = vec2(at % @ACROSS@, at / @ACROSS@ % @ACROSS@);
    return ShadowAtlasSlot(corner / @ACROSS@.0, float(1 << at / (@ACROSS@ * @ACROSS@)) / @ACROSS@.0, 2.0 * fract(own));
}
float lamp_shadow(vec3 p, int at) {
    vec4 tile = u_lamp[at + 3];             // Delta; the maps of what stands still and of what moves
    if (max(tile.y, tile.z) <= 0.0) return 1.0;
    vec3 dir = p - u_lamp[at].xyz;
    float reach = u_lamp[at].w, turn = RandomFromPos(p), z;
    vec2 suv;
    int face = 0;
    bool cone = tile.x > 0.0;
    if (cone) {
        vec4 aim = u_lamp[at + 2];
        vec3 x, y;
        cone_axes(-aim.xyz, x, y);
        z = -dot(dir, aim.xyz);
        if (z <= 0.0) return 0.0;
        suv = vec2(dot(dir, x), dot(dir, y)) / z * aim.w / sqrt(1.0 - aim.w * aim.w);
        if (max(abs(suv.x), abs(suv.y)) > 1.0) return 0.0;
    } else {
        face = GetCubemapProjection(dir, suv, z);
    }
    float depth = ViewZToDepth(z, @NEAR@, reach);
    if (depth < 0.0 || depth > 1.0) return 0.0;
    float left = 1.0;
    for (int which = 1; which < 3; which++) {
        if (tile[which] <= 0.0) continue;
        ShadowAtlasSlot slot = lamp_slot(tile[which]);
        left *= cone ? SampleLocalShadowAtlas(slot, face, suv, depth, @SPOT@, turn)
                     : SampleLocalShadowAtlas(slot, face, suv, depth, @POINT@, turn);
    }
    return left;
}
//@ caster
// The lamp's place, bias factor; the cone's direction, 1 / tan of half its opening; the map's
// corner and size, the lamp's reach; the cube's face (-1: a cone).
uniform vec4 u_lamp_face[4];
const vec3 CUBE_AXES[18] = vec3[18](@AXES@);
vec4 lamp_projection(vec3 positionWS, vec3 normalWS) {
    vec3 cLocalShadowLightPos = u_lamp_face[0].xyz;
    float cLocalShadowBiasFactor = u_lamp_face[0].w;
    @SHIPPED@
    int face = int(u_lamp_face[3].x);
    vec3 x, y, away;
    if (face < 0) {
        away = u_lamp_face[1].xyz;
        cone_axes(away, x, y);
    } else {
        x = CUBE_AXES[3 * face];
        y = CUBE_AXES[3 * face + 1];
        away = CUBE_AXES[3 * face + 2];
    }
    vec3 dir = positionWS - cLocalShadowLightPos;
    float z = dot(dir, away);
    vec2 suv = vec2(dot(dir, x), dot(dir, y)) * u_lamp_face[1].w;
    // Nothing may be drawn into the maps beside this one.
    gl_ClipDistance[0] = z + suv.x;
    gl_ClipDistance[1] = z - suv.x;
    gl_ClipDistance[2] = z + suv.y;
    gl_ClipDistance[3] = z - suv.y;
    vec4 tile = u_lamp_face[2];
    float q = @NEAR@ / (@NEAR@ - tile.w);     // functions_lighting_base.fxh ViewZToDepth
    return vec4((2.0 * tile.xy + tile.z - 1.0) * z + tile.z * suv, 2.0 * q * (z - tile.w) - z, z);
}
