//! 边缘竖条入口（F-6）：实现已迁入 `keyide_ui::api::chrome::rail`。

#[allow(unused_imports)]
pub use keyide_ui::api::chrome::rail::{
    RAIL_LEFT_ID, RAIL_RIGHT_ID, RailAvailability, RailMoreEvent, RailMoreItem, RailMoreMenu, Slot,
    clear_rail_availability, install_rail_availability, layout_slots, left_rail,
    rail_panel_enabled, right_rail, slots_from, slots_in_group_from, with_drop_preview,
};

#[cfg(test)]
mod tests;
