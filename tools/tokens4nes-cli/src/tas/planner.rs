//! Optional local planner hook (off by default; no implementation ships yet).
//!
//! A planner is a locally run model that reads what the search sees and
//! proposes subgoals and buttons. The search never needs one: every method in
//! `search.rs` runs without it, and the ablation reports both arms once an
//! implementation exists. The contract:
//!
//! - **Off by default.** Nothing is contacted unless `--planner URL` is given.
//! - **Localhost only.** [`check_endpoint`] accepts only `http://127.0.0.1`,
//!   `http://localhost` or `http://[::1]` with an optional port and path. Any
//!   other host is refused before a connection is attempted.
//! - **No telemetry.** The view below is the entire payload; it holds the
//!   screen text, a RAM summary of discovered variables, the goal and notes.
//!   No ROM bytes, file paths or user details are sent.
//! - **Advisory.** A proposal can only bias the search (subgoals add progress
//!   terms, preferred buttons weight action choice). Verdicts stay with the
//!   goal predicate and movie verification, so a wrong planner can waste
//!   budget but never produce an unverified result.

// The interface types are unused until an implementation lands; the CLI
// already validates `--planner` against them.
/// What the search shows a planner at a decision point.
#[allow(dead_code, reason = "interface for a later local planner implementation")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub frame: u32,
    pub screen_text: String,
    /// (address, kind from `observe`, current value) for each discovered variable.
    pub ram: Vec<(u16, &'static str, u8)>,
    pub goal: String,
    pub notes: Vec<String>,
}

/// A planner's advice. Every field is optional.
#[allow(dead_code, reason = "interface for a later local planner implementation")]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proposal {
    /// Extra goal clauses (same grammar as `--goal`) to reward as progress.
    pub subgoal: Option<String>,
    /// Controller mask of buttons to favour, in the movie bit order.
    pub prefer: u8,
    /// The planner's own 0..1 progress estimate, logged beside the search's.
    pub progress: Option<f64>,
}

#[allow(dead_code, reason = "interface for a later local planner implementation")]
pub trait Planner {
    fn name(&self) -> &str;
    fn propose(&mut self, view: &View) -> Result<Proposal, String>;
}

/// Refuse any planner endpoint that is not on this machine.
pub fn check_endpoint(url: &str) -> Result<(), String> {
    let rest = url.strip_prefix("http://").ok_or("planner endpoint must be plain http:// on localhost")?;
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if let Some(v6) = host_port.strip_prefix('[') {
        v6.split(']').next().map(|h| format!("[{h}]")).unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    };
    let port_ok = match host_port.rsplit_once(':') {
        Some((h, p)) if !h.ends_with('[') && (h.ends_with(']') || !h.contains('[')) && !p.contains(']') => p.parse::<u16>().is_ok(),
        _ => true,
    };
    if !matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") || !port_ok || rest.contains('@') {
        return Err(format!("planner endpoint {url} is not localhost; only http://127.0.0.1, http://localhost or http://[::1] are allowed"));
    }
    Ok(())
}

/// Resolve `--planner`. This build has no planner implementation, so a valid
/// localhost endpoint is still an error that says so, instead of silently
/// running without it.
pub fn open(url: Option<&str>) -> Result<Option<Box<dyn Planner>>, String> {
    match url {
        None => Ok(None),
        Some(u) => {
            check_endpoint(u)?;
            Err(format!("no local planner implementation is built in yet; {u} passed the localhost check. See docs/speedrun-toolset.md for the interface."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_localhost_endpoints_pass() {
        for ok in ["http://127.0.0.1:11434/api/generate", "http://localhost", "http://localhost:8080", "http://[::1]:9000/x"] {
            assert!(check_endpoint(ok).is_ok(), "{ok}");
        }
        for bad in [
            "https://127.0.0.1",
            "http://example.com",
            "http://127.0.0.1.evil.net",
            "http://localhost@evil.net",
            "http://10.0.0.2:11434",
            "http://localhost:notaport",
            "127.0.0.1:11434",
        ] {
            assert!(check_endpoint(bad).is_err(), "{bad}");
        }
        assert!(open(None).unwrap().is_none());
        assert!(open(Some("http://example.com")).err().unwrap().contains("not localhost"));
        assert!(open(Some("http://127.0.0.1:11434")).err().unwrap().contains("no local planner"));
    }
}
