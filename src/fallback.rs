//! Provider fallback helpers: base URL rules, candidate chains, selection,
//! allowlist checks and fallback notice text.
//!
//! The crate has no provider table and no network code. An app passes its own
//! ordered provider list; these helpers trim it, pick the starting provider,
//! find the next usable one, and describe why a fallback happened.

use crate::capabilities::{Capability, ProviderCapabilities};
use crate::retry::WireError;

/// Base URL without surrounding whitespace or trailing slashes, so paths
/// never get a double slash.
pub fn clean_base_url(base_url: &str) -> &str {
    base_url.trim().trim_end_matches('/')
}

/// Compare two Base URLs, ignoring case and trailing slashes.
pub fn same_base_url(a: &str, b: &str) -> bool {
    clean_base_url(a).eq_ignore_ascii_case(clean_base_url(b))
}

/// `GET {base}/models` URL for an OpenAI-compatible endpoint.
pub fn models_url(base_url: &str) -> String {
    format!("{}/models", clean_base_url(base_url))
}

/// Plain data for one provider in a fallback chain.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProviderSpec {
    pub id: String,
    pub label: String,
    pub base_url: String,
    pub model: String,
    /// What this provider/model can do. Defaults to the safe capability set
    /// (streaming only, no tool calls, keyed).
    pub capabilities: ProviderCapabilities,
}

impl ProviderSpec {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        base_url: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        ProviderSpec {
            id: id.into(),
            label: label.into(),
            base_url: base_url.into(),
            model: model.into(),
            capabilities: ProviderCapabilities::default(),
        }
    }

    /// Attach the capability model to this provider entry.
    pub fn with_capabilities(mut self, capabilities: ProviderCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// True when this provider supports `capability`.
    pub fn supports(&self, capability: Capability) -> bool {
        self.capabilities.supports(capability)
    }

    /// True when `key` names this provider: its id (case-insensitive) or its
    /// Base URL (ignoring case and a trailing slash).
    pub fn matches(&self, key: &str) -> bool {
        let key = key.trim();
        if key.is_empty() {
            return false;
        }
        (!self.id.trim().is_empty() && self.id.trim().eq_ignore_ascii_case(key))
            || same_base_url(&self.base_url, key)
    }
}

/// Remove repeated providers, keeping the first of each. Providers with ids
/// are compared by id and model; others by Base URL and model.
pub fn dedupe_providers(providers: Vec<ProviderSpec>) -> Vec<ProviderSpec> {
    let mut out: Vec<ProviderSpec> = Vec::new();
    for p in providers {
        let dup = out.iter().any(|q| {
            let same_model = q.model.trim().eq_ignore_ascii_case(p.model.trim());
            if !p.id.trim().is_empty() && !q.id.trim().is_empty() {
                q.id.trim().eq_ignore_ascii_case(p.id.trim()) && same_model
            } else {
                same_base_url(&q.base_url, &p.base_url) && same_model
            }
        });
        if !dup {
            out.push(p);
        }
    }
    out
}

/// Index of the first item after `after` for which `keep` is true.
pub fn next_matching_index<T>(
    items: &[T],
    after: usize,
    keep: impl Fn(&T) -> bool,
) -> Option<usize> {
    let start = after.saturating_add(1);
    if start >= items.len() {
        return None;
    }
    items
        .iter()
        .enumerate()
        .skip(start)
        .find(|(_, item)| keep(item))
        .map(|(i, _)| i)
}

/// An ordered list of providers to try for one turn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FallbackChain {
    providers: Vec<ProviderSpec>,
}

impl FallbackChain {
    /// Chain from a provider list, with duplicates removed.
    pub fn new(providers: Vec<ProviderSpec>) -> Self {
        FallbackChain {
            providers: dedupe_providers(providers),
        }
    }

    /// Chain starting at the selected provider.
    ///
    /// `selected` matches a provider id (case-insensitive) or Base URL. When
    /// it is missing or not found, the chain starts at the first provider.
    /// With `allow_fallback` false only the starting provider is kept;
    /// otherwise every provider after it in list order is included.
    pub fn from_selected(
        providers: &[ProviderSpec],
        selected: Option<&str>,
        allow_fallback: bool,
    ) -> Self {
        let all = dedupe_providers(providers.to_vec());
        if all.is_empty() {
            return FallbackChain::default();
        }
        let start = selected
            .and_then(|key| all.iter().position(|p| p.matches(key)))
            .unwrap_or(0);
        let providers = if allow_fallback {
            all[start..].to_vec()
        } else {
            vec![all[start].clone()]
        };
        FallbackChain { providers }
    }

    pub fn providers(&self) -> &[ProviderSpec] {
        &self.providers
    }

    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    pub fn len(&self) -> usize {
        self.providers.len()
    }

    pub fn first(&self) -> Option<&ProviderSpec> {
        self.providers.first()
    }

    /// The next provider after `current`, with its index.
    pub fn next_after(&self, current: usize) -> Option<(usize, &ProviderSpec)> {
        let next = current.saturating_add(1);
        self.providers.get(next).map(|p| (next, p))
    }

    /// Index of the next provider after `current` that `keep` accepts.
    pub fn next_matching(
        &self,
        current: usize,
        keep: impl Fn(&ProviderSpec) -> bool,
    ) -> Option<usize> {
        next_matching_index(&self.providers, current, keep)
    }

    /// First provider (from the start) that supports `capability`, with its index.
    pub fn first_supporting(&self, capability: Capability) -> Option<(usize, &ProviderSpec)> {
        self.providers
            .iter()
            .enumerate()
            .find(|(_, p)| p.supports(capability))
    }

    /// Next provider after `current` that supports `capability`, with its index.
    pub fn next_supporting(
        &self,
        current: usize,
        capability: Capability,
    ) -> Option<(usize, &ProviderSpec)> {
        self.next_supporting_all(current, &[capability])
    }

    /// Next provider after `current` that supports every listed capability.
    pub fn next_supporting_all(
        &self,
        current: usize,
        capabilities: &[Capability],
    ) -> Option<(usize, &ProviderSpec)> {
        let start = current.saturating_add(1);
        self.providers
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, p)| p.capabilities.supports_all(capabilities))
    }
}

/// Pick the next provider after `current` in a fallback chain that supports
/// `capability`. Returns its index and entry, or `None` when none follows.
pub fn next_supporting_provider(
    chain: &FallbackChain,
    current: usize,
    capability: Capability,
) -> Option<(usize, &ProviderSpec)> {
    chain.next_supporting(current, capability)
}

/// Pick the next provider after `current` that supports every listed capability.
pub fn next_supporting_provider_all<'a>(
    chain: &'a FallbackChain,
    current: usize,
    capabilities: &[Capability],
) -> Option<(usize, &'a ProviderSpec)> {
    chain.next_supporting_all(current, capabilities)
}

/// True when `model` is in an allowlist (trimmed, exact match).
pub fn model_allowed(allowed: &[&str], model: &str) -> bool {
    let model = model.trim();
    !model.is_empty() && allowed.iter().any(|m| m.trim() == model)
}

/// Short reason for a fallback line, like "limit reached".
pub fn fallback_reason(err: &WireError) -> &'static str {
    if err.status == 402 || err.code.as_deref() == Some("FREE_LIMIT") {
        "limit reached"
    } else if err.status == 429 {
        "rate limited"
    } else if (500..=599).contains(&err.status) {
        "server error"
    } else {
        "could not be reached"
    }
}

/// Notice shown when a chain moves on to the next provider:
/// `"{from_label} {reason}, switching to {next_label}"`.
pub fn fallback_notice(from_label: &str, next_label: &str, err: &WireError) -> String {
    format!(
        "{from_label} {}, switching to {next_label}",
        fallback_reason(err)
    )
}

/// True when an error, an available next provider and the cancel flag all
/// allow moving on to the next provider.
pub fn should_try_next(err: &WireError, has_next: bool, cancelled: bool) -> bool {
    err.should_fall_back() && has_next && !cancelled
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specs() -> Vec<ProviderSpec> {
        vec![
            ProviderSpec::new("a", "Alpha", "https://a.test/v1", "m1"),
            ProviderSpec::new("b", "Beta", "https://b.test/v1/", "m2"),
            ProviderSpec::new("c", "Gamma", "https://c.test/v1", "m3"),
        ]
    }

    #[test]
    fn base_url_rules() {
        assert_eq!(clean_base_url(" https://x.test/v1/ "), "https://x.test/v1");
        assert_eq!(clean_base_url("https://x.test/v1///"), "https://x.test/v1");
        assert!(same_base_url("https://X.test/v1/", "https://x.test/v1"));
        assert!(!same_base_url("https://x.test/v1", "https://x.test/v2"));
        assert_eq!(models_url("https://x.test/v1/"), "https://x.test/v1/models");
        assert_eq!(
            models_url(" https://x.test/v1 "),
            "https://x.test/v1/models"
        );
    }

    #[test]
    fn provider_matches_id_or_base_url() {
        let p = ProviderSpec::new("deepai", "DeepAI", "https://api.deepai.org/api", "m");
        assert!(p.matches("DeepAI"));
        assert!(p.matches(" deepai "));
        assert!(p.matches("https://api.deepai.org/api/"));
        assert!(!p.matches("https://other.test"));
        assert!(!p.matches("  "));
    }

    #[test]
    fn dedupe_keeps_first_of_each() {
        let list = vec![
            ProviderSpec::new("a", "Alpha", "https://a.test/v1", "m1"),
            ProviderSpec::new("A", "Alpha again", "https://different.test", "m1"),
            ProviderSpec::new("a", "Alpha", "https://a.test/v1", "other-model"),
            ProviderSpec::new("", "No id", "https://b.test/v1/", "m2"),
            ProviderSpec::new("", "No id again", "https://b.test/v1", "m2"),
        ];
        let out = dedupe_providers(list);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].label, "Alpha");
        assert_eq!(out[1].model, "other-model");
        assert_eq!(out[2].label, "No id");
    }

    #[test]
    fn chain_from_selected_starts_at_selection() {
        let all = specs();
        let chain = FallbackChain::from_selected(&all, Some("b"), true);
        let ids: Vec<&str> = chain.providers().iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["b", "c"]);
        assert_eq!(chain.first().unwrap().label, "Beta");
        assert_eq!(chain.len(), 2);
        assert!(!chain.is_empty());
        assert_eq!(chain.next_after(0).unwrap().0, 1);
        assert_eq!(chain.next_after(0).unwrap().1.id, "c");
        assert_eq!(chain.next_after(1), None);
        assert_eq!(chain.next_matching(0, |p| p.id == "c"), Some(1));
        assert_eq!(chain.next_matching(1, |_| true), None);

        // Selection by Base URL, and no fallback keeps one provider.
        let chain = FallbackChain::from_selected(&all, Some("https://b.test/v1"), false);
        assert_eq!(chain.len(), 1);
        assert_eq!(chain.first().unwrap().id, "b");

        // Unknown selection starts at the first provider.
        let chain = FallbackChain::from_selected(&all, Some("zzz"), true);
        assert_eq!(chain.len(), 3);
        assert_eq!(chain.first().unwrap().id, "a");
        let chain = FallbackChain::from_selected(&all, None, false);
        assert_eq!(chain.len(), 1);
        assert_eq!(chain.first().unwrap().id, "a");

        let empty = FallbackChain::from_selected(&[], Some("a"), true);
        assert!(empty.is_empty());
        assert_eq!(FallbackChain::new(all.clone()).len(), 3);
        assert_eq!(empty.next_after(0), None);
    }

    #[test]
    fn chain_picks_next_provider_with_a_capability() {
        let list = vec![
            ProviderSpec::new("chat", "Chat", "https://chat.test/v1", "m1")
                .with_capabilities(ProviderCapabilities::free(false, true, false, None)),
            ProviderSpec::new("blind", "Blind", "https://blind.test/v1", "m2")
                .with_capabilities(ProviderCapabilities::free(true, true, false, None)),
            ProviderSpec::new("tools", "Tools", "https://tools.test/v1", "m3")
                .with_capabilities(ProviderCapabilities::free(true, true, false, Some(32000))),
        ];
        let chain = FallbackChain::new(list);
        assert!(chain.first().unwrap().capabilities.is_chat_only());
        assert_eq!(chain.first_supporting(Capability::ToolCalls).unwrap().0, 1);
        assert_eq!(chain.first_supporting(Capability::Vision), None);
        // From index 0, the next tool-capable provider is index 1.
        assert_eq!(
            chain
                .next_supporting(0, Capability::ToolCalls)
                .unwrap()
                .1
                .id,
            "blind"
        );
        // From index 1, it moves on to index 2. Past the end there is none.
        assert_eq!(
            chain
                .next_supporting(1, Capability::ToolCalls)
                .unwrap()
                .1
                .id,
            "tools"
        );
        assert!(chain.next_supporting(2, Capability::ToolCalls).is_none());
        assert_eq!(
            chain
                .next_supporting_all(0, &[Capability::ToolCalls, Capability::Streaming])
                .unwrap()
                .0,
            1
        );
        assert!(chain
            .next_supporting_all(1, &[Capability::ToolCalls, Capability::Vision])
            .is_none());
        // The free-function helper gives the same answer.
        assert_eq!(
            next_supporting_provider(&chain, 0, Capability::ToolCalls)
                .unwrap()
                .0,
            1
        );
        assert!(next_supporting_provider_all(&chain, 1, &[Capability::Streaming]).is_some());
        assert!(next_supporting_provider_all(&chain, 2, &[Capability::Streaming]).is_none());
    }

    #[test]
    fn next_matching_index_skips_items() {
        let items = [0, 1, 2, 3, 4];
        assert_eq!(next_matching_index(&items, 0, |x| *x % 2 == 0), Some(2));
        assert_eq!(next_matching_index(&items, 2, |x| *x == 4), Some(4));
        assert_eq!(next_matching_index(&items, 4, |_| true), None);
        assert_eq!(next_matching_index(&items, 99, |_| true), None);
        assert_eq!(next_matching_index::<u8>(&[], 0, |_| true), None);
    }

    #[test]
    fn model_allowlist_check() {
        assert!(model_allowed(&["a", "b"], "b"));
        assert!(model_allowed(&[" a "], "a"));
        assert!(!model_allowed(&["a"], "A"));
        assert!(!model_allowed(&["a"], ""));
        assert!(!model_allowed(&[], "a"));
    }

    #[test]
    fn fallback_reason_notice_and_decision() {
        let limit = WireError::http(402, "{}", None);
        assert_eq!(fallback_reason(&limit), "limit reached");
        let free = WireError::http(400, r#"{"error":{"code":"FREE_LIMIT"}}"#, None);
        assert_eq!(fallback_reason(&free), "limit reached");
        let rate = WireError::http(429, "{}", None);
        assert_eq!(fallback_reason(&rate), "rate limited");
        let server = WireError::http(503, "{}", None);
        assert_eq!(fallback_reason(&server), "server error");
        let net = WireError::network("drop");
        assert_eq!(fallback_reason(&net), "could not be reached");
        let bad = WireError::http(400, "{}", None);
        assert_eq!(fallback_reason(&bad), "could not be reached");

        assert_eq!(
            fallback_notice("Pollinations", "Yqcloud", &limit),
            "Pollinations limit reached, switching to Yqcloud"
        );
        assert_eq!(
            fallback_notice("Alpha", "Beta", &rate),
            "Alpha rate limited, switching to Beta"
        );

        assert!(should_try_next(&rate, true, false));
        assert!(!should_try_next(&rate, false, false));
        assert!(!should_try_next(&rate, true, true));
        assert!(!should_try_next(&bad, true, false));
        assert!(should_try_next(&net, true, false));
    }
}
