//! The pointer's shapes, from their names in CSS.

use smithay_client_toolkit::reexports::protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape;

/// An app's own picture, or a name no one knows, is the arrow.
pub fn shape(name: &str) -> Shape {
    match name {
        "pointer" => Shape::Pointer,
        "text" => Shape::Text,
        "vertical-text" => Shape::VerticalText,
        "ew-resize" => Shape::EwResize,
        "ns-resize" => Shape::NsResize,
        "nwse-resize" => Shape::NwseResize,
        "nesw-resize" => Shape::NeswResize,
        "grab" => Shape::Grab,
        "grabbing" => Shape::Grabbing,
        "not-allowed" | "no-drop" => Shape::NotAllowed,
        "copy" => Shape::Copy,
        "alias" => Shape::Alias,
        "context-menu" => Shape::ContextMenu,
        "crosshair" => Shape::Crosshair,
        "zoom-in" => Shape::ZoomIn,
        "zoom-out" => Shape::ZoomOut,
        _ => Shape::Default,
    }
}
