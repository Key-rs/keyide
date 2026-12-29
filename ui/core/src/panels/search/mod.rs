mod controller;
mod panel;

pub use controller::{SearchController, SearchPanelView};
pub use panel::{
    SEARCH_CANCEL_REPLACE_ID, SEARCH_CASE_ID, SEARCH_CONFIRM_REPLACE_ID, SEARCH_EMPTY_ID,
    SEARCH_FILTER_ID, SEARCH_QUERY_ID, SEARCH_REPLACE_ALL_ID, SEARCH_REPLACE_ID, SEARCH_RESULTS_ID,
    SEARCH_RUN_ID, SEARCH_TOGGLE_REPLACE_ID, SEARCH_UNDO_ID, SEARCH_WORD_ID, SearchPanel,
};

use std::sync::Arc;

use gpui_kit::component::dock::panel_handle;
use gpui_kit::{AppContext as _, Entity};

use crate::panels::{PanelFactory, PanelFacts};

/// Factory for the generic `search` tool window.
#[cfg(test)]
mod tests;

pub fn search_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |window, cx| {
        let controller = crate::runtime::workspace::runtime_for_window(window, cx)
            .and_then(|runtime| runtime.read(cx).session.get::<Entity<SearchController>>());
        panel_handle(cx.new(move |cx| SearchPanel::new(facts, controller, cx)))
    })
}
