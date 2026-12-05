//! Optional ACP update enrichment for grok tool rows.

use std::sync::Arc;

use agent_client_protocol::schema::v1::SessionUpdate;
use vst_types::{NormalizedEvent, NormalizedEventKind};

use crate::normalize::AcpEnrichHook;

/// Pass-through enrich hook; grok tool rows use the generic ACP mapper unless a
/// fixture proves a vendor-specific shape needs rewriting.
pub fn grok_enrich_hook() -> Arc<AcpEnrichHook> {
    Arc::new(|_update: &SessionUpdate, ev: &NormalizedEvent| {
        if ev.kind == NormalizedEventKind::ToolUse {
            return None;
        }
        None
    })
}
