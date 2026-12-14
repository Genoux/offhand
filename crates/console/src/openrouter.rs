//! Service health for the Support screen.

#[derive(Debug, Clone)]
pub enum Outcome {
    NoKey,
    /// Carries nothing on purpose: which model refines is a fact about the
    /// build, and naming it here put it on screen and pinned it in a test.
    Accepted,
    Rejected(String),
    Unreachable(String),
}

/// Parses `offhand probe --porcelain`'s two lines. `None` is the same handshake
/// `system::damage_for` uses on `check --porcelain`: an older `offhand`, or one
/// that did not answer, looks like a verdict this cannot read rather than a
/// clean bill of health.
pub fn parse_probe(text: &str) -> Option<Outcome> {
    let mut router = None;
    let mut detail = String::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("router\t") {
            router = Some(value);
        } else if let Some(value) = line.strip_prefix("detail\t") {
            detail = value.to_owned();
        }
    }
    match router? {
        "no-key" => Some(Outcome::NoKey),
        "accepted" => Some(Outcome::Accepted),
        "rejected" => Some(Outcome::Rejected(detail)),
        "unreachable" => Some(Outcome::Unreachable(detail)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_output_reads_into_the_matching_outcome() {
        assert!(matches!(
            parse_probe("router\tno-key\ndetail\tCleanup is not configured\n"),
            Some(Outcome::NoKey)
        ));
        assert!(matches!(
            parse_probe("router\taccepted\ndetail\tgoogle/gemini-3.1-flash-lite\n"),
            Some(Outcome::Accepted)
        ));
        // Whatever the refining model is called, acceptance reads the same.
        assert!(matches!(
            parse_probe("router\taccepted\ndetail\tsome/other-model-v9\n"),
            Some(Outcome::Accepted)
        ));
        assert!(matches!(
            parse_probe("router\trejected\ndetail\tMissing Authentication header\n"),
            Some(Outcome::Rejected(reason)) if reason == "Missing Authentication header"
        ));
        assert!(matches!(
            parse_probe("router\tunreachable\ndetail\ttimed out\n"),
            Some(Outcome::Unreachable(reason)) if reason == "timed out"
        ));
    }

    #[test]
    fn unparseable_probe_output_is_no_verdict_at_all() {
        assert!(parse_probe("").is_none());
        assert!(parse_probe("garbage\n").is_none());
    }
}
