use serde::{Deserialize, Serialize};

use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MaterialPreset {
    #[default]
    PrintedPlastic,
    Matte,
    Glossy,
    Translucent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct StudioColor(pub [u8; 3]);

impl TryFrom<String> for StudioColor {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let error = "Expected a color like \"#AABBCC\"";
        let hex = value
            .strip_prefix('#')
            .filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(error)?;
        let rgb = u32::from_str_radix(hex, 16)
            .map_err(|_| error)?
            .to_be_bytes();
        Ok(Self([rgb[1], rgb[2], rgb[3]]))
    }
}

impl From<StudioColor> for String {
    fn from(StudioColor([r, g, b]): StudioColor) -> Self {
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudioMaterial {
    pub preset: MaterialPreset,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<StudioColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transparency: Option<f32>,
}

impl StudioMaterial {
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        check(
            self.roughness,
            0.045..=1.,
            "Material roughness must be within 0.045..1",
        )?;
        check(
            self.transparency,
            0. ..=1.,
            "Material transparency must be within 0..1",
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudioCamera {
    pub yaw: f32,
    pub pitch: f32,
    #[serde(skip_serializing_if = "default_zoom")]
    pub zoom: f32,
    #[serde(skip_serializing_if = "zero_pan")]
    pub pan: [f32; 3],
}

fn zero_pan(pan: &[f32; 3]) -> bool {
    *pan == [0.; 3]
}

fn default_zoom(zoom: &f32) -> bool {
    *zoom == 1.0
}

impl StudioCamera {
    pub const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.2..=3.0;
}

impl Default for StudioCamera {
    fn default() -> Self {
        Self {
            yaw: -0.65,
            pitch: 0.34,
            zoom: 1.0,
            pan: [0.; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LightPreset {
    #[default]
    Dark,
    Neutral,
    Bright,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudioLighting {
    pub preset: LightPreset,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<StudioColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f32>,
    pub rotation: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StudioResolution {
    #[serde(rename = "720p")]
    Hd,
    #[default]
    #[serde(rename = "1080p")]
    FullHd,
    #[serde(rename = "1440p")]
    Qhd,
    #[serde(rename = "4K")]
    Uhd,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StudioSettings {
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_items: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub shown_items: BTreeSet<String>,
    pub camera: StudioCamera,
    pub lighting: StudioLighting,
    pub resolution: StudioResolution,
}

impl StudioSettings {
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        if !self.hidden_items.is_disjoint(&self.shown_items) {
            return Err("A solid cannot be both hidden and shown in Studio");
        }
        if !self
            .hidden_items
            .iter()
            .chain(&self.shown_items)
            .all(|id| is_identifier(id))
        {
            return Err("Studio visibility must refer to item IDs");
        }
        if !self.camera.yaw.is_finite() || !(0.06..=1.45).contains(&self.camera.pitch) {
            return Err(
                "Studio camera pitch must be within 0.06..1.45 radians and yaw must be finite",
            );
        }
        if !StudioCamera::ZOOM_RANGE.contains(&self.camera.zoom) {
            return Err("Studio camera zoom must be within 0.2..3.0");
        }
        if !self.camera.pan.iter().all(|value| value.is_finite()) {
            return Err("Studio camera pan must be finite");
        }
        if !self.lighting.rotation.is_finite() {
            return Err("Studio light rotation must be finite");
        }
        check(
            self.lighting.brightness,
            0.25..=2.5,
            "Light box brightness must be within 0.25..2.5",
        )
    }
}

fn check(
    value: Option<f32>,
    range: std::ops::RangeInclusive<f32>,
    error: &'static str,
) -> Result<(), &'static str> {
    if value.is_some_and(|value| !range.contains(&value)) {
        Err(error)
    } else {
        Ok(())
    }
}

pub(super) fn read<T: serde::de::DeserializeOwned>(
    tokens: Tokens<'_>,
    error: &'static str,
) -> Result<T, &'static str> {
    serde_json::from_value(literal(tokens)?).map_err(|_| error)
}

fn literal(tokens: Tokens<'_>) -> Result<serde_json::Value, &'static str> {
    match tokens.word(0) {
        "{" => Ok(serde_json::Value::Object(
            tokens
                .options()?
                .into_iter()
                .map(|(key, value)| Ok((key.to_owned(), literal(value)?)))
                .collect::<Result<_, &'static str>>()?,
        )),
        "[" => Ok(serde_json::Value::Array(
            tokens
                .list("[", "]")?
                .into_iter()
                .map(literal)
                .collect::<Result<_, _>>()?,
        )),
        _ => serde_json::from_str(tokens.text()).map_err(|_| "Expected a literal Studio setting"),
    }
}
