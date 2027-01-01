// The viewer's scene, and with it its light, is the game's mirrored along X.
vec3 in_scene(vec3 direction) { return normalize(mat3(u_into_scene) * direction); }
// SampleSpecular and what ComputeAmbientLighting makes of it.
vec3 sky_shine(vec3 normal, vec3 view, vec3 shine, float roughness) {
    if (u_env_has_cubes == 0) return vec3(0.0);
    float facing = clamp(dot(normal, view), 0.0, 1.0);
    vec2 returned = textureLod(u_brdf_map, vec2(facing, 1.0 - roughness), 0.0).rg;
    vec3 share = fresnel_schlick_roughness(facing, shine, roughness) * returned.x + returned.y;
    vec3 sky = textureLod(u_env_specular, reflect(-view, normal), u_env_max_lod * roughness).rgb;
    return sky * share * LinearStep(0.0, ZERO_GLOSS_SKY, 1.0 - roughness);
}
vec3 PbrLighting(BRDFInput rock) {
    vec3 view = in_scene(cCameraBuffer[CAMERA_JITTERED].CamPosition.xyz - rock.PositionWS);
    rock.NormalWS = in_scene(rock.NormalWS);
    float roughness = 1.0 - rock.Gloss;
    vec3 shine = vec3(DIELECTRIC);
    g_spec_scale = LinearStep(0.0, ZERO_GLOSS, 1.0 - roughness);
    vec3 lit = max(world_irradiance(rock.NormalWS), vec3(0.0)) * rock.Albedo
             + engine_analytical_lighting(rock.NormalWS, normalize(u_sun_dir), view, u_sun_col,
                                          vec3(rock.Albedo), shine, 1.0, roughness, true)
             + sky_shine(rock.NormalWS, view, shine, roughness)
             + eval_anno_point_lights((u_into_scene * vec4(rock.PositionWS, 1.0)).xyz,
                                      rock.NormalWS, view, vec3(rock.Albedo), shine, roughness);
    return lit;
}
