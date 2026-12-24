//! Settings metadata contributed by editor intention providers. Context-dependent
//! code actions without stable provider identities are not intention contributions.

use crate::extensions::{ExtensionArea, ExtensionPoint};

pub const EDITOR_INTENTION_EP: ExtensionPoint<IntentionDescriptor> =
    ExtensionPoint::new("keyide.editorIntention", ExtensionArea::Application);

/// Application preference: a JSON array of stable intention IDs, empty by default.
pub const DISABLED_ACTIONS_KEY: &str =
    crate::product_settings_key_prefix!("editor.intentions.ignored_actions");

/// A provider contributes one descriptor for each implemented intention that users
/// can enable or disable. Presentation text may be localized independently of IDs.
#[derive(Debug)]
pub struct IntentionDescriptor {
    /// Globally unique, provider-namespaced ID. Do not derive it from display text.
    pub id: String,
    pub category_path: Vec<String>,
    pub family: String,
    /// Plain-text explanation supplied by the provider, if available.
    pub description: Option<String>,
    /// Provider-supplied read-only examples; omitted when the provider has none.
    pub examples: Option<IntentionExamples>,
}

#[derive(Debug)]
pub struct IntentionExamples {
    pub before: String,
    pub after: String,
}
