//! Agent configuration and command construction metadata.

/// Describes a single supported agent runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentConfig {
    /// Stable agent identifier used by CLI flags and persisted state.
    pub id: &'static str,
    /// Human-readable label for documentation and status output.
    pub display_name: &'static str,
    /// Default executable name expected on `PATH`.
    pub command: &'static str,
    /// Environment variable that overrides the executable path.
    pub binary_env: &'static str,
}

/// Built-in agents that the Rust rewrite is expected to support.
pub const BUILT_IN_AGENTS: &[AgentConfig] = &[
    AgentConfig {
        id: "opencode",
        display_name: "OpenCode",
        command: "opencode",
        binary_env: "RALPH_OPENCODE_BINARY",
    },
    AgentConfig {
        id: "claude-code",
        display_name: "Claude Code",
        command: "claude",
        binary_env: "RALPH_CLAUDE_BINARY",
    },
    AgentConfig {
        id: "codex",
        display_name: "Codex",
        command: "codex",
        binary_env: "RALPH_CODEX_BINARY",
    },
    AgentConfig {
        id: "copilot",
        display_name: "Copilot CLI",
        command: "copilot",
        binary_env: "RALPH_COPILOT_BINARY",
    },
];

/// Returns the built-in agent metadata for a persisted or CLI agent id.
pub fn find_agent_config(agent_id: &str) -> Option<&'static AgentConfig> {
    BUILT_IN_AGENTS.iter().find(|config| config.id == agent_id)
}

/// Returns a stable list of agent ids for user-facing validation messages.
pub fn supported_agent_ids() -> Vec<&'static str> {
    BUILT_IN_AGENTS.iter().map(|config| config.id).collect()
}

#[cfg(test)]
mod tests {
    use super::{find_agent_config, supported_agent_ids};

    #[test]
    fn exposes_all_supported_agent_ids() {
        assert_eq!(
            supported_agent_ids(),
            vec!["opencode", "claude-code", "codex", "copilot"]
        );
    }

    #[test]
    fn looks_up_known_agents() {
        let agent = find_agent_config("claude-code").expect("agent should exist");
        assert_eq!(agent.display_name, "Claude Code");
        assert_eq!(agent.command, "claude");
        assert_eq!(agent.binary_env, "RALPH_CLAUDE_BINARY");
        assert!(find_agent_config("unknown").is_none());
    }
}
