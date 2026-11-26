//! Custom serialization for egui types that don't implement Serialize/Deserialize by default.
//!
//! We serialize Pos2, Vec2, Rect, and Color32 as simple arrays/structs of primitives.
//!
//! Some functions here are only used by certain item types; they're kept for
//! completeness and may be used by future features.

use eframe::egui::{Color32, Pos2, Rect, Vec2};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Serialize Pos2 as [x, y].
pub fn serialize_pos2<S>(pos: &Pos2, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    [pos.x, pos.y].serialize(serializer)
}

/// Deserialize Pos2 from [x, y].
pub fn deserialize_pos2<'de, D>(deserializer: D) -> Result<Pos2, D::Error>
where
    D: Deserializer<'de>,
{
    let arr: [f32; 2] = Deserialize::deserialize(deserializer)?;
    Ok(Pos2::new(arr[0], arr[1]))
}

/// Serialize Vec2 as [x, y].
pub fn serialize_vec2<S>(vec: &Vec2, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    [vec.x, vec.y].serialize(serializer)
}

/// Deserialize Vec2 from [x, y].
pub fn deserialize_vec2<'de, D>(deserializer: D) -> Result<Vec2, D::Error>
where
    D: Deserializer<'de>,
{
    let arr: [f32; 2] = Deserialize::deserialize(deserializer)?;
    Ok(Vec2::new(arr[0], arr[1]))
}

/// Serialize Rect as [min_x, min_y, max_x, max_y].
#[allow(dead_code)]
pub fn serialize_rect<S>(rect: &Rect, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y].serialize(serializer)
}

/// Deserialize Rect from [min_x, min_y, max_x, max_y].
#[allow(dead_code)]
pub fn deserialize_rect<'de, D>(deserializer: D) -> Result<Rect, D::Error>
where
    D: Deserializer<'de>,
{
    let arr: [f32; 4] = Deserialize::deserialize(deserializer)?;
    Ok(Rect::from_min_max(
        Pos2::new(arr[0], arr[1]),
        Pos2::new(arr[2], arr[3]),
    ))
}

/// Serialize Color32 as [r, g, b, a].
pub fn serialize_color32<S>(color: &Color32, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let (r, g, b, a) = color.to_tuple();
    [r, g, b, a].serialize(serializer)
}

/// Deserialize Color32 from [r, g, b, a].
pub fn deserialize_color32<'de, D>(deserializer: D) -> Result<Color32, D::Error>
where
    D: Deserializer<'de>,
{
    let arr: [u8; 4] = Deserialize::deserialize(deserializer)?;
    Ok(Color32::from_rgba_unmultiplied(
        arr[0], arr[1], arr[2], arr[3],
    ))
}

/// Serialize Option<Pos2> as Option<[x, y]>.
#[allow(dead_code)]
pub fn serialize_option_pos2<S>(pos: &Option<Pos2>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match pos {
        Some(p) => serializer.serialize_some(&[p.x, p.y]),
        None => serializer.serialize_none(),
    }
}

/// Deserialize Option<Pos2> from Option<[x, y]>.
#[allow(dead_code)]
pub fn deserialize_option_pos2<'de, D>(deserializer: D) -> Result<Option<Pos2>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt: Option<[f32; 2]> = Deserialize::deserialize(deserializer)?;
    Ok(opt.map(|arr| Pos2::new(arr[0], arr[1])))
}

/// Serialize Option<Rect> as Option<[min_x, min_y, max_x, max_y]>.
#[allow(dead_code)]
pub fn serialize_option_rect<S>(rect: &Option<Rect>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match rect {
        Some(r) => serializer.serialize_some(&[r.min.x, r.min.y, r.max.x, r.max.y]),
        None => serializer.serialize_none(),
    }
}

/// Deserialize Option<Rect> from Option<[min_x, min_y, max_x, max_y]>.
#[allow(dead_code)]
pub fn deserialize_option_rect<'de, D>(deserializer: D) -> Result<Option<Rect>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt: Option<[f32; 4]> = Deserialize::deserialize(deserializer)?;
    Ok(opt.map(|arr| Rect::from_min_max(Pos2::new(arr[0], arr[1]), Pos2::new(arr[2], arr[3]))))
}

/// Serialize a vector of Color32 as [[r,g,b,a], ...].
pub fn serialize_color_vec<S>(colors: &Vec<Color32>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(colors.len()))?;
    for color in colors {
        let (r, g, b, a) = color.to_tuple();
        seq.serialize_element(&[r, g, b, a])?;
    }
    seq.end()
}

/// Deserialize a vector of Color32 from [[r,g,b,a], ...].
pub fn deserialize_color_vec<'de, D>(deserializer: D) -> Result<Vec<Color32>, D::Error>
where
    D: Deserializer<'de>,
{
    let vec: Vec<[u8; 4]> = Deserialize::deserialize(deserializer)?;
    Ok(vec
        .into_iter()
        .map(|arr| Color32::from_rgba_unmultiplied(arr[0], arr[1], arr[2], arr[3]))
        .collect())
}
