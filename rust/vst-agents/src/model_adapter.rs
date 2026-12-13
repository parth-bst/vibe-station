//! Provider-neutral model selection types shared by catalog consumers.

use vst_types::rest::modes::{ModelFamily, ModelSelectionPatch, ModelSettings, ModelTarget};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelSelectionError {
    UnknownBase(String),
    UnsupportedCombination(String),
    Ambiguous(String),
}

impl std::fmt::Display for ModelSelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownBase(m) => write!(f, "unknown model selection: {m}"),
            Self::UnsupportedCombination(m) => write!(f, "unsupported model settings: {m}"),
            Self::Ambiguous(m) => write!(f, "ambiguous model selection: {m}"),
        }
    }
}

impl std::error::Error for ModelSelectionError {}

/// Resolve a partial edit or exact full id to one catalog variant id for `target`.
pub fn resolve_selection(
    families: &[ModelFamily],
    base_or_full_id: &str,
    patch: &ModelSelectionPatch,
    target: ModelTarget,
) -> Result<String, ModelSelectionError> {
    let trimmed = base_or_full_id.trim();
    if trimmed.is_empty() {
        return Err(ModelSelectionError::UnknownBase(String::new()));
    }
    if patch.model_id.is_none() && patch.settings.effort.is_none() && patch.settings.fast.is_none()
    {
        if families.is_empty() {
            return Ok(trimmed.to_string());
        }
        for family in families {
            for variant in &family.variants {
                if variant.id == trimmed && variant.targets.contains(&target) {
                    return Ok(trimmed.to_string());
                }
            }
        }
        return Ok(trimmed.to_string());
    }

    let family_id = patch.model_id.clone().or_else(|| family_id_for_full_id(families, trimmed));
    let Some(family_id) = family_id else {
        return Err(ModelSelectionError::UnknownBase(trimmed.to_string()));
    };

    let family = families
        .iter()
        .find(|f| f.id == family_id)
        .ok_or_else(|| ModelSelectionError::UnknownBase(trimmed.to_string()))?;

    let mut settings = starting_settings_for_id(families, trimmed);
    if let Some(id) = &patch.model_id {
        settings = ModelSettings::default();
        let _ = id;
    }
    if let Some(effort) = &patch.settings.effort {
        settings.effort = Some(effort.clone());
    }
    if let Some(fast) = patch.settings.fast {
        settings.fast = Some(fast);
    }

    let mut matches: Vec<&str> = family
        .variants
        .iter()
        .filter(|v| v.targets.contains(&target))
        .filter(|v| settings_match(&v.settings, &settings))
        .map(|v| v.id.as_str())
        .collect();
    matches.sort_unstable();
    matches.dedup();
    match matches.len() {
        0 => Err(ModelSelectionError::UnsupportedCombination(format!(
            "{family_id} {:?} for {:?}",
            settings, target
        ))),
        1 => Ok(matches[0].to_string()),
        _ => Err(ModelSelectionError::Ambiguous(format!(
            "{family_id} {:?} for {:?}",
            settings, target
        ))),
    }
}

fn family_id_for_full_id(families: &[ModelFamily], full_id: &str) -> Option<String> {
    for family in families {
        if family.variants.iter().any(|v| v.id == full_id) {
            return Some(family.id.clone());
        }
    }
    None
}

fn starting_settings_for_id(families: &[ModelFamily], full_id: &str) -> ModelSettings {
    for family in families {
        for variant in &family.variants {
            if variant.id == full_id {
                return variant.settings.clone();
            }
        }
    }
    ModelSettings::default()
}

fn settings_match(actual: &ModelSettings, wanted: &ModelSettings) -> bool {
    if let Some(e) = &wanted.effort {
        if actual.effort.as_deref() != Some(e.as_str()) {
            return false;
        }
    }
    if let Some(f) = wanted.fast {
        if actual.fast != Some(f) {
            return false;
        }
    }
    true
}