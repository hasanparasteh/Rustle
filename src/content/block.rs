use serde::{Deserialize, Serialize};

// Adjacent members share a layout. Their content, anchors and media stay independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockGroup {
    pub id: u32,
    pub layout: Layout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Group,
    Row,
    Stack,
    Columns,
    Grid,
}

impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Self::Group => "group",
            Self::Row => "row",
            Self::Stack => "stack",
            Self::Columns => "columns",
            Self::Grid => "grid",
        }
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<BlockGroup>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub align: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub style: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub anchor: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}
