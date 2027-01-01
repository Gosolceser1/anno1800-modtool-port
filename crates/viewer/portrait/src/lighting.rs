//! The light that the game shows its portraits in: one of its ambient documents
//! (`data/config/engine/ambientsettings/local/*.xml`), with the curve and the colour table that it
//! puts over the finished picture and the sky that shines back from smooth surfaces.
use anno_files::color_table::{self, ColorTable};
use anno_files::daylight_1800;
use anno_files::environment::Environment;
use anno_files::game::{Game, Which};
use anno_render::curves::Curves;
use anno_render::light::Light;

/// The document that the game names for a portrait that names none (`properties.xml`:
/// `PortraitCameraAmbientConfig/AmbientName`, "Portrait Light ").
pub const DEFAULT: &str = "Portrait Light ";

/// A light of the game, read from its files. Needs no OpenGL.
pub struct Lighting {
    /// The file it was read from.
    pub file: String,
    pub light: Light,
    /// The game's tone curve, from its shader text; None: not found, the studio's is used.
    pub curves: Option<Curves>,
    /// The table that changes the colours of the finished picture, if the document names one.
    pub table: Option<ColorTable>,
    /// The sky that shines back.
    pub environment: Option<Environment>,
    /// What was not found and is left out.
    pub notes: Vec<String>,
}

/// The name of the file of an ambient document: the game writes "Portrait Light " and means
/// `portrait_light_.xml`.
pub fn file_name(ambient: &str) -> String {
    ambient.to_lowercase().replace(' ', "_")
}

impl Lighting {
    /// Read the ambient document with that name (`AmbientName` of an asset, or `DEFAULT`).
    pub fn read(game: &Game, ambient: &str) -> Result<Self, String> {
        let name = file_name(ambient);
        let mut day = daylight_1800::read(game, &name, None)
            .map_err(|missing| format!("the light {name}: not found: {}", missing.join(", ")))?;
        let mut notes: Vec<String> =
            day.without.iter().map(|own| format!("not found: {own}")).collect();
        let curves = Curves::read(game).map_err(|why| notes.push(format!("no tone curve: {why}")));
        let table = color_table::read(game, &day.color_tables)
            .map_err(|why| notes.push(format!("no colour table: {why}")));
        Ok(Self {
            file: format!("data/config/engine/ambientsettings/local/{name}.xml"),
            light: Light::of(Which::Anno1800, &day),
            curves: curves.ok(),
            table: table.ok().flatten(),
            environment: day.environment.take(),
            notes,
        })
    }
}
