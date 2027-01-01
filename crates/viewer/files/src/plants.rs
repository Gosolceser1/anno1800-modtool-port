//! Plants, grass and what else sways: how the wind moves it and which of its texels are cut away.
//!
//! Anno 1800 has effects of its own for them (prop_plant.fx, others with prop_terrain_object.fxh), and each tests the
//! alpha itself. Anno 117 draws them with its model effects, which ask the material for all numbers.
use crate::shaders::squeezed;
use crate::templates::Fields;

#[derive(Clone, Debug, PartialEq)]
pub enum Sway {
    /// Anno 1800 (functions.fxh ComputeWind).
    Prop {
        /// How far trunk and leaves bend, each times the height scale. Grass has the height of the vertex in it too.
        trunk: f64,
        leaf: f64,
        /// All of it is leaf and trembles along the wind; that of a plant does along its normal.
        is_grass: bool,
        /// It moves with the gusts over a field, which also make it brighter by this much.
        field: Option<f64>,
    },
    /// Anno 117 (functions_wind.fxh ComputeWind).
    Plant {
        height_exponent: f64,
        distance: f64,
        frequency: f64,
        adherence: f64,
        branch_distance: f64,
        ripple_frequency: f64,
        ripple_distance: f64,
        color_boost: f64,
        /// The red of the vertex colours says what is leaf; otherwise all is.
        has_leaf_mask: bool,
    },
    /// Anno 117: it moves with the water of a river.
    River { frequency: f64, amount: f64 },
}

/// A map over the island that colours plants (PROP_TINT_ENABLED).
#[derive(Clone, Debug, PartialEq)]
pub struct Tint {
    pub map: String,
    pub tiling: f64,
    pub intensity: f64,
}

/// What the source of an effect says about the wind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Wind {
    /// Anno 1800: for trunk and leaves.
    pub deflection: Option<[f64; 2]>,
    /// `Sway::Prop::is_grass`.
    pub is_grass: bool,
    pub has_field: bool,
    /// Anno 117: it moves by the numbers of the material.
    pub is_asked: bool,
    /// The effect itself sets one of `leaf_switches`, as those of trees do.
    pub has_leaf_mask: bool,
}

/// The switches with which model_base.fxh of Anno 117 (*code*) reads the vertex colours, of the material or the effect: all
/// that stand in an `#if` above `#define VERTEX_COLOR_ENABLED`. In small letters, as the fields of a material have them.
pub(crate) fn leaf_switches(code: &str) -> Vec<String> {
    let (mut found, mut asked) = (Vec::new(), Vec::new());
    for line in code.lines() {
        let Some(line) = line.trim_start().strip_prefix('#').map(str::trim_start) else { continue };
        if line.starts_with("if") {
            let names = line.split("defined(").skip(1).filter_map(|own| own.split_once(')'));
            asked = names.map(|own| own.0.trim().to_lowercase()).collect();
        } else if line.starts_with("end") || line.starts_with("el") {
            asked.clear();
        } else if line.split_whitespace().take(2).eq(["define", "VERTEX_COLOR_ENABLED"]) {
            found.append(&mut asked);
        }
    }
    found
}

impl Sway {
    /// *leaf_switches*: see there.
    pub(crate) fn of(fields: &Fields, wind: Wind, leaf_switches: &[String]) -> Option<Self> {
        let number = |name| fields.number(name);
        if let Some([trunk, leaf]) = wind.deflection {
            let has_field = wind.has_field && fields.is_on("farm_field_wind");
            let field = if has_field { Some(number("cwindcolorboost")?) } else { None };
            return Some(Self::Prop { trunk, leaf, is_grass: wind.is_grass, field });
        }
        if !wind.is_asked {
            return None;
        }
        if fields.is_on("enable_river_plant") {
            return Some(Self::River {
                frequency: number("cmovefrequency")?,
                amount: number("cmoveamount")?,
            });
        }
        if leaf_switches.is_empty() {
            return None; // NOT FOUND and told: `effects_beyond_light`
        }
        Some(Self::Plant {
            height_exponent: number("cglobalwindheightexponent")?,
            distance: number("cglobalwindmovedistance")?,
            frequency: number("cglobalwindfrequency")?,
            adherence: number("cglobalwinddirectionaladherence")?,
            branch_distance: number("cbranchwindmovedistance")?,
            ripple_frequency: number("cleafripplesfrequency")?,
            ripple_distance: number("cleafripplesmovedistance")?,
            color_boost: number("cwindcolorboost")?,
            has_leaf_mask: wind.has_leaf_mask
                || leaf_switches.iter().any(|name| fields.is_on(name)),
        })
    }
}

impl Tint {
    pub(crate) fn of(fields: &Fields, shipped: crate::layers::Shipped) -> Option<Self> {
        if !fields.is_on("prop_tint_enabled") {
            return None;
        }
        let (tiling, intensity) =
            (fields.number("cproptinttiling")?, fields.number("cproptintintensity")?);
        Some(Self { map: shipped("cproptinttex")?, tiling, intensity })
    }
}

/// How an effect of Anno 1800 tests the alpha of its texture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rule {
    /// Without smooth edges the limit is raised: times the first, up to the second.
    raised: Option<[f64; 2]>,
    /// With smooth edges: nothing is drawn below the limit times the first; the share of a pixel that shows is
    /// `lerp(limit, alpha, second)`.
    soft: Option<[f64; 2]>,
    /// Leaves seen from the side fade: the power of that.
    edge: Option<f64>,
    has_own_shadow_limit: bool,
    asks_in_shadow: bool,
    casts: bool,
}

/// The limits of a material and the rule of its effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlphaTests {
    limit: Option<f64>,
    shadow: Option<f64>,
    rule: Rule,
}

/// The tests as a picture needs them. *Limit*: texels with less alpha are left out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tests {
    pub limit: f64,
    /// Where a pixel has one sample: depth, picking.
    pub single: f64,
    /// Texels are also left out where alpha * |normal . to the eye| ^ (second * leaf mask) is below the first.
    pub edge: Option<[f64; 2]>,
    /// The share of a pixel's samples that a texel covers: `lerp(first, alpha, second)`; None: all or nothing.
    pub soft: Option<[f64; 2]>,
    pub casts: bool,
    pub shadow: f64,
}

impl AlphaTests {
    pub(crate) fn of(fields: &Fields, rule: Rule) -> Self {
        Self { limit: fields.number("calpharef"), shadow: fields.number("cshadowalpharef"), rule }
    }

    /// *limit*: that of the material's `Alpha`, 0 without one. *is_smooth*: the picture has several samples a pixel.
    pub fn tests(&self, limit: f64, is_smooth: bool) -> Tests {
        let rule = self.rule;
        let own_shadow = if rule.has_own_shadow_limit { self.shadow } else { self.limit };
        let shadow = own_shadow.filter(|_| rule.asks_in_shadow).unwrap_or(limit);
        let even =
            Tests { limit, single: limit, edge: None, soft: None, casts: rule.casts, shadow };
        let Some(own) = self.limit else { return even };
        let edge = rule.soft.zip(rule.edge).map(|([early, _], power)| [own * early, power]);
        match (rule.soft, rule.raised) {
            (Some([early, gain]), _) if is_smooth => {
                // The first sample is there once the share is above 0.
                let single = (own * (1.0 - 1.0 / gain)).max(own * early);
                Tests { limit: own * early, single, edge, soft: Some([own, gain]), ..even }
            }
            (_, Some([by, most])) => {
                let limit = (own * by).min(most);
                Tests { limit, single: limit, edge, ..even }
            }
            _ => Tests { edge, ..even },
        }
    }
}

/// The number at the beginning of *text*.
fn leading(text: &str) -> Option<f64> {
    let end =
        text.find(|letter: char| !letter.is_ascii_digit() && letter != '.').unwrap_or(text.len());
    text[..end].parse().ok()
}

/// The body behind the first place where *is_start* holds, up to its closing bracket.
fn body<'a>(code: &'a str, word: &str, is_start: impl Fn(&str) -> bool) -> Option<&'a str> {
    let (at, _) =
        code.match_indices(word).find(|&(at, _)| is_start(code[at + word.len()..].trim_start()))?;
    let own = &code[at + code[at..].find('{')?..];
    let mut depth = 0;
    let end = own.char_indices().find_map(|(at, letter)| {
        depth += i32::from(letter == '{') - i32::from(letter == '}');
        (depth == 0).then_some(at)
    })?;
    Some(&own[..end])
}

fn name(text: &str) -> &str {
    text.split(|letter: char| !letter.is_alphanumeric() && letter != '_').next().unwrap_or("")
}

impl Rule {
    /// *code*: an effect and what it shares with others, without remarks. None: written in another way than expected.
    pub fn read(code: &str) -> Option<Self> {
        let tight = squeezed(code);
        let tests = tight.split("AlphaTest(").skip(1).filter_map(|rest| rest.split(';').next());
        let (mut raised, mut early) = (None, None);
        for test in tests {
            if let Some((_, rest)) = test.split_once("min(cAlphaRef*") {
                let by = crate::shaders::defined(code, name(rest))?;
                raised = Some([leading(by)?, leading(rest.split_once(',')?.1)?]);
            } else if let Some((_, rest)) = test.split_once("lphaRef*") {
                early = early.or(Some((leading(rest)?, test.contains("cameraAlpha"))));
            }
        }
        let gain = tight.split("lerp(").skip(1).find_map(|rest| {
            let own = rest
                .split(';')
                .next()?
                .strip_prefix("cAlphaRef,")
                .or_else(|| rest.strip_prefix("alphaRef,"))?;
            leading(own.split_once(',')?.1)
        });
        if early.is_some() != gain.is_some() {
            return None;
        }
        let edge = match early {
            Some((_, true)) => Some(leading(tight.split_once("edgeAlphaIntensity=")?.1)?),
            _ => None,
        };
        let technique =
            body(code, "technique", |rest| name(rest).ends_with("Shadow")).unwrap_or("");
        let switch = technique.split_once("#ifdef").map(|(_, rest)| name(rest.trim_start()));
        let casts = technique.contains("SetVertexShader")
            && switch.is_none_or(|switch| crate::shaders::defined(code, switch).is_some());
        let is_test = |rest: &str| name(rest).starts_with("ps") && name(rest).ends_with("Shadow");
        let test = body(code, "void", is_test).unwrap_or("");
        let has_own_shadow_limit = test.contains("cShadowAlphaRef");
        Some(Self {
            raised,
            soft: early.zip(gain).map(|((early, _), gain)| [early, gain]),
            edge,
            has_own_shadow_limit,
            asks_in_shadow: has_own_shadow_limit || test.contains("cAlphaRef"),
            casts,
        })
    }
}

impl Wind {
    /// *code*: as for `Rule::read`. *leaf_switches*: see there; none in Anno 1800.
    pub fn read(code: &str, leaf_switches: &[String]) -> Self {
        let is_set = |name: &str| crate::shaders::defined(code, name).is_some();
        let has_field = code.contains("FARM_FIELD_WIND");
        let is_asked = is_set("ENABLE_WIND_MOVEMENT");
        let has_leaf_mask = leaf_switches.iter().any(|name| is_set(&name.to_uppercase()));
        let own = Self { is_asked, has_leaf_mask, ..Self::default() };
        let tight = squeezed(code);
        let Some((_, call)) = tight.split_once("ComputeWind(") else { return own };
        if code.contains("ENABLE_PROP_WIND_MOVEMENT") && !is_set("ENABLE_PROP_WIND_MOVEMENT") {
            return own;
        }
        let number = |name| crate::shaders::defined(code, name).and_then(leading);
        // Grass bends further: `TRUNK_WIND_DEFLECTION * objectScale.y * 8.0`.
        let trunk =
            call.split(';').next().and_then(|call| call.split_once("TRUNK_WIND_DEFLECTION*"));
        let further =
            trunk.and_then(|(_, rest)| rest.split_once(".y*")).and_then(|(_, rest)| leading(rest));
        let deflection = number("TRUNK_WIND_DEFLECTION").zip(number("LEAF_WIND_DEFLECTION"));
        let deflection = deflection.map(|(trunk, leaf)| [trunk * further.unwrap_or(1.0), leaf]);
        // ComputeWind(place, corner, middle, along what the leaves tremble, how far they and the trunk move)
        let is_grass = call.split(',').nth(3).is_some_and(|own| !own.contains("Normal"));
        Self { deflection, is_grass, has_field, ..own }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRASS: &str = "#define MORE 18.0 // x\n#define TRUNK_WIND_DEFLECTION 0.4\n#define LEAF_WIND_DEFLECTION 0.05
        AlphaTest(d.a, cAlphaRef * 0.25); AlphaTest(d.a, min(cAlphaRef * MORE, 0.9)); AlphaTest(d.a, cAlphaRef);
        d.a = saturate(lerp(cAlphaRef, d.a, 2)); void psGrassShadow(in A b) { AlphaTest(a, cAlphaRef); }
        technique GrassShadow {\n#ifdef CASTS\n SetVertexShader(vs()); }
        ComputeWind(p, o, middle, dir, LEAF_WIND_DEFLECTION * w, TRUNK_WIND_DEFLECTION * scale.y * 8.0);";

    #[test]
    fn grass_is_soft_with_smooth_edges_and_raised_without() {
        let rule = Rule::read(GRASS).unwrap();
        let own = AlphaTests { limit: Some(0.2), shadow: None, rule };
        let smooth = own.tests(0.2, true);
        assert_eq!((smooth.limit, smooth.single, smooth.soft), (0.05, 0.1, Some([0.2, 2.0])));
        assert_eq!((own.tests(0.2, false).limit, smooth.casts, smooth.shadow), (0.9, false, 0.2));
        assert!(Rule::read(&format!("#define CASTS\n{GRASS}")).unwrap().casts);
    }

    #[test]
    fn the_source_tells_how_far_it_bends() {
        let own = Wind::read(GRASS, &[]);
        assert_eq!((own.deflection, own.is_grass), (Some([3.2, 0.05]), true));
        assert!(!Wind::read(&GRASS.replace(" dir,", " output.NormalWS,"), &[]).is_grass);
        let asked = format!("#ifdef ENABLE_PROP_WIND_MOVEMENT\n{GRASS}");
        assert_eq!(Wind::read(&asked, &[]).deflection, None);
        assert!(Wind::read("#define ENABLE_WIND_MOVEMENT\n", &[]).is_asked);
    }

    #[test]
    fn the_source_tells_what_has_a_leaf_mask() {
        let code = "#if defined(A_B) || defined(C)\n\t#define VERTEX_COLOR_ENABLED // x\n#endif\n
            #if defined(NOT_THIS)\n#define OTHER\n#endif\n#if (defined(TREE))\n
            #define VERTEX_COLOR_ENABLED\n#define VERTEX_COLOR_IN_PS_ENABLED\n#endif\n
            #ifdef VERTEX_COLOR_ENABLED\n#endif";
        let own = leaf_switches(code);
        assert_eq!(own, ["a_b", "c", "tree"]);
        assert!(Wind::read("#define TREE\n", &own).has_leaf_mask);
        assert!(!Wind::read("#define NOT_THIS\n", &own).has_leaf_mask);
    }
}
