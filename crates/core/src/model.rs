use crate::ink::{Frame, Spot};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Nib {
    Marker,
    #[default]
    #[serde(other)]
    Pen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Line,
    Arrow,
    Rect,
    Ellipse,
    Triangle,
    #[serde(other)]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Face {
    Hand,
    Stamp,
    #[default]
    #[serde(other)]
    Plain,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Words {
    pub text: String,
    pub size: f32,
    pub wide: f32,
    pub face: Face,
}

#[derive(Clone, PartialEq)]
pub enum Grain {
    Jpeg { data: Vec<u8>, gray: bool },
    Pixels { rgb: Vec<u8>, alpha: Option<Vec<u8>> },
}

#[derive(Clone, PartialEq)]
pub struct Picture {
    pub wide: u32,
    pub high: u32,
    pub grain: Grain,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "Picture({} x {})", self.wide, self.high)
    }
}

pub type Corners = [Spot; 3];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stroke {
    pub id: String,
    pub tool: Nib,
    pub color: String,
    pub width: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f32; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<Frame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corners: Option<Corners>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Words>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip)]
    pub picture: Option<Arc<Picture>>,
}

impl Stroke {
    pub fn written(words: Words, at: Spot, color: &str) -> Self {
        let mut stroke = Self { id: crate::fresh(), color: color.into(), corners: Some([at; 3]), ..Self::default() };
        stroke.rewrite(words);
        stroke
    }

    pub fn rewrite(&mut self, words: Words) {
        let (wide, high) = crate::letters::size(&words);
        let [at, right, down] = self.corners.unwrap_or_default();
        let way = |to: Spot, usual: Spot| {
            let long = crate::ink::far(at, to);
            if long < 1e-3 { usual } else { [(to[0] - at[0]) / long, (to[1] - at[1]) / long] }
        };
        let (across, below) = (way(right, [1., 0.]), way(down, [0., 1.]));
        self.corners = Some([at, [at[0] + across[0] * wide, at[1] + across[1] * wide], [at[0] + below[0] * high, at[1] + below[1] * high]]);
        self.words = Some(words);
    }

    pub fn pictured(picture: Arc<Picture>, area: Frame) -> Self {
        let corners = [[area.left, area.top], [area.right, area.top], [area.left, area.bottom]];
        Self { id: crate::fresh(), corners: Some(corners), picture: Some(picture), ..Self::default() }
    }

    pub fn is_ink(&self) -> bool {
        self.areas.is_empty() && self.corners.is_none()
    }
}
