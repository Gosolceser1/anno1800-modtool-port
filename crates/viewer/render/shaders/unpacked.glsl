// UncompressQuaternion64 of functions.fxh, and the place beside it.
vec4 turn_of(uvec4 key) {
    uvec3 bits = uvec3((key.y >> 12) & 0xfffffu, ((key.x >> 24) & 0xffu) | ((key.y << 8) & 0xfff00u),
                       (key.x >> 4) & 0xfffffu);
    vec3 own = (vec3(bits) - 524287.0) * (sqrt(0.5) / 524287.0);
    float rest = ((key.x & 4u) != 0u ? -1.0 : 1.0) * sqrt(1.0 - dot(own, own));
    vec4 turn;
    switch (key.x & 3u) {
        case 0u: turn = vec4(rest, own); break;
        case 1u: turn = vec4(own.x, rest, own.yz); break;
        case 2u: turn = vec4(own.xy, rest, own.z); break;
        default: turn = vec4(own, rest);
    }
    return normalize(turn);
}

vec3 place_of(uvec4 key) {
    return vec3(unpackHalf2x16(key.z >> 16).x, unpackHalf2x16(key.z & 0xffffu).x, unpackHalf2x16(key.w & 0xffffu).x);
}
