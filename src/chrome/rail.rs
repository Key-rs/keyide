//! 边缘竖条入口（F-6）：实现已迁入 `keyide_ui::chrome::rail`。

#[allow(unused_imports)]
pub use keyide_ui::chrome::rail::{
    RAIL_LEFT_ID, RAIL_RIGHT_ID, Slot, left_rail, right_rail, slots_from, slots_in_group_from,
    with_drop_preview,
};

#[cfg(test)]
mod tests;
