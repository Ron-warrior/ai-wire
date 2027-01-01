//! Provider capability model.
//!
//! Apps keep their own provider tables and prices. This module holds the
//! shared shape for what a provider or model can do, so a router can pick a
//! provider that supports the next turn instead of guessing from its name.

use serde_json::{json, Value};

/// A capability a caller can require from a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// Function / tool calling.
    ToolCalls,
    /// Incremental streaming replies (SSE or chunked text).
    Streaming,
    /// Image input (vision).
    Vision,
}

/// How a provider is paid for or accessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderAccess {
    /// No account or key is needed.
    Free,
    /// An API key or token is needed.
    Keyed,
}

/// What one provider or model can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub tool_calls: bool,
    pub streaming: bool,
    pub vision: bool,
    /// Maximum context in tokens when the provider publishes a limit.
    pub max_context: Option<usize>,
    pub access: ProviderAccess,
}

impl Default for ProviderCapabilities {
    /// Safe default for a plain OpenAI-compatible endpoint: it streams, it
    /// does not promise tool calls or vision, has no stated context limit,
    /// and needs a key.
    fn default() -> Self {
        ProviderCapabilities {
            tool_calls: false,
            streaming: true,
            vision: false,
            max_context: None,
            access: ProviderAccess::Keyed,
        }
    }
}

impl ProviderCapabilities {
    pub const fn new(
        tool_calls: bool,
        streaming: bool,
        vision: bool,
        max_context: Option<usize>,
        access: ProviderAccess,
    ) -> Self {
        ProviderCapabilities {
            tool_calls,
            streaming,
            vision,
            max_context,
            access,
        }
    }

    /// Capabilities for a free (no key) provider.
    pub const fn free(
        tool_calls: bool,
        streaming: bool,
        vision: bool,
        max_context: Option<usize>,
    ) -> Self {
        Self::new(
            tool_calls,
            streaming,
            vision,
            max_context,
            ProviderAccess::Free,
        )
    }

    /// Capabilities for a keyed provider.
    pub const fn keyed(
        tool_calls: bool,
        streaming: bool,
        vision: bool,
        max_context: Option<usize>,
    ) -> Self {
        Self::new(
            tool_calls,
            streaming,
            vision,
            max_context,
            ProviderAccess::Keyed,
        )
    }

    /// True when the provider supports `capability`.
    pub const fn supports(&self, capability: Capability) -> bool {
        match capability {
            Capability::ToolCalls => self.tool_calls,
            Capability::Streaming => self.streaming,
            Capability::Vision => self.vision,
        }
    }

    /// True when every capability in the list is supported.
    pub fn supports_all(&self, capabilities: &[Capability]) -> bool {
        capabilities.iter().all(|c| self.supports(*c))
    }

    /// True when tool definitions and tool calls work.
    pub const fn supports_tools(&self) -> bool {
        self.tool_calls
    }

    /// True when the provider only replies in plain text and cannot call tools.
    pub const fn is_chat_only(&self) -> bool {
        !self.tool_calls
    }

    pub const fn is_free(&self) -> bool {
        matches!(self.access, ProviderAccess::Free)
    }

    pub const fn requires_key(&self) -> bool {
        matches!(self.access, ProviderAccess::Keyed)
    }

    /// True when `tokens` fits the published context limit. An unknown limit
    /// (`None`) does not reject the request.
    pub fn fits_context(&self, tokens: usize) -> bool {
        match self.max_context {
            Some(max) => tokens <= max,
            None => true,
        }
    }

    /// Label for logs and pickers. A provider without tool calling is marked
    /// "chat only" so users and callers do not treat its plain reply as a
    /// tool-capable agent turn.
    pub fn label(&self, name: &str) -> String {
        if self.is_chat_only() {
            format!("{name} (chat only)")
        } else {
            name.to_string()
        }
    }

    /// JSON shape used by API status / model listings.
    pub fn to_json(&self) -> Value {
        json!({
            "tool_calls": self.tool_calls,
            "streaming": self.streaming,
            "vision": self.vision,
            "max_context": self.max_context,
            "access": match self.access {
                ProviderAccess::Free => "free",
                ProviderAccess::Keyed => "keyed",
            },
            "free": self.is_free(),
            "keyed": self.requires_key(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_flags_answer_each_question() {
        let caps = ProviderCapabilities::free(true, true, false, Some(8192));
        assert!(caps.supports(Capability::ToolCalls));
        assert!(caps.supports(Capability::Streaming));
        assert!(!caps.supports(Capability::Vision));
        assert!(caps.supports_all(&[Capability::ToolCalls, Capability::Streaming]));
        assert!(!caps.supports_all(&[Capability::ToolCalls, Capability::Vision]));
        assert!(caps.supports_tools());
        assert!(!caps.is_chat_only());
        assert!(caps.is_free());
        assert!(!caps.requires_key());
        assert!(caps.fits_context(8192));
        assert!(!caps.fits_context(8193));
        assert_eq!(caps.label("Free.ai"), "Free.ai");
    }

    #[test]
    fn chat_only_provider_is_labelled_and_has_no_tools() {
        let caps = ProviderCapabilities::free(false, true, false, None);
        assert!(!caps.supports(Capability::ToolCalls));
        assert!(!caps.supports_tools());
        assert!(caps.is_chat_only());
        assert!(caps.fits_context(usize::MAX));
        assert_eq!(caps.label("TensorNet"), "TensorNet (chat only)");
    }

    #[test]
    fn keyed_default_is_safe_and_json_has_access_fields() {
        let caps = ProviderCapabilities::default();
        assert!(!caps.supports(Capability::ToolCalls));
        assert!(caps.supports(Capability::Streaming));
        assert!(!caps.supports(Capability::Vision));
        assert!(caps.requires_key());
        assert_eq!(caps.max_context, None);

        let keyed = ProviderCapabilities::keyed(true, true, true, Some(128000));
        let v = keyed.to_json();
        assert_eq!(v["tool_calls"], true);
        assert_eq!(v["streaming"], true);
        assert_eq!(v["vision"], true);
        assert_eq!(v["max_context"], 128000);
        assert_eq!(v["access"], "keyed");
        assert_eq!(v["free"], false);
        assert_eq!(v["keyed"], true);

        let free = ProviderCapabilities::free(false, true, false, None).to_json();
        assert_eq!(free["access"], "free");
        assert_eq!(free["free"], true);
        assert_eq!(free["keyed"], false);
        assert!(free["max_context"].is_null());
    }
}
