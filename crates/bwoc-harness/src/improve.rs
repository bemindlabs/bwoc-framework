//! Draft a prompt patch from recorded sessions and test it (HV3-4).
//!
//! The model proposes, the eval fixtures check, a person merges. Nothing here
//! edits the agent: the output is a patch file and the evidence for it. Only
//! the prompt is drafted — a model is not asked to rewrite its own permissions.

use crate::eval::EvalResult;
use crate::retrospective::Retrospective;

/// Longest addition accepted from the model, in characters.
pub const MAX_ADDITION: usize = 1500;

/// The request that asks the model for an addition.
pub fn draft_request(prompt: &str, retro: &Retrospective) -> String {
    format!(
        "You are improving the instructions of a coding agent.\n\n\
         What its recent sessions showed:\n{}\n\
         Its current instructions:\n<instructions>\n{prompt}\n</instructions>\n\n\
         Write at most five short bullet points to ADD to these instructions that \
         would address what the sessions showed. Do not repeat existing rules, do \
         not name a model or vendor, and do not loosen any safety rule. Reply with \
         the bullet points only.",
        retro.render()
    )
}

/// Turn the model's reply into the section to append, or say why not.
pub fn section(reply: &str) -> Result<String, String> {
    let body: Vec<&str> = reply
        .lines()
        .filter(|l| !l.trim_start().starts_with("```"))
        .collect();
    let body = body.join("\n").trim().to_string();
    if body.is_empty() {
        return Err("the model proposed nothing".into());
    }
    if body.chars().count() > MAX_ADDITION {
        return Err(format!(
            "the proposed addition is over {MAX_ADDITION} characters"
        ));
    }
    Ok(format!("\n## Lessons from recent sessions\n\n{body}\n"))
}

/// A unified diff that appends `addition` to `original`, as `file`.
pub fn append_patch(file: &str, original: &str, addition: &str) -> String {
    let old: Vec<&str> = original.lines().collect();
    let added: Vec<&str> = addition.lines().collect();
    let mut patch = format!("--- a/{file}\n+++ b/{file}\n");
    match old.last() {
        None => patch.push_str(&format!("@@ -0,0 +1,{} @@\n", added.len())),
        Some(last) => {
            let n = old.len();
            patch.push_str(&format!("@@ -{n},1 +{n},{} @@\n", added.len() + 1));
            if original.ends_with('\n') {
                patch.push_str(&format!(" {last}\n"));
            } else {
                patch.push_str(&format!("-{last}\n\\ No newline at end of file\n+{last}\n"));
            }
        }
    }
    for line in added {
        patch.push_str(&format!("+{line}\n"));
    }
    patch
}

/// Why a result cannot count as evidence, if it cannot.
pub fn unusable(result: &EvalResult) -> Option<String> {
    if result.skipped {
        Some(format!("fixture `{}` was skipped", result.fixture_id))
    } else if result.checks.is_empty() {
        Some(format!(
            "fixture `{}` has no checks, so it would pass anything",
            result.fixture_id
        ))
    } else {
        None
    }
}

/// The gate: no fixture may pass before and fail after, or score lower.
pub fn regressions(before: &[EvalResult], after: &[EvalResult]) -> Vec<String> {
    before
        .iter()
        .zip(after)
        .filter(|(b, a)| (b.passed && !a.passed) || a.score < b.score)
        .map(|(b, a)| {
            format!(
                "`{}` went from {:.2} to {:.2}",
                b.fixture_id, b.score, a.score
            )
        })
        .collect()
}

/// The evidence that travels with a patch.
pub fn evidence(
    retro: &Retrospective,
    model: &str,
    before: &[EvalResult],
    after: &[EvalResult],
) -> String {
    let mut out = format!(
        "# Drafted prompt change\n\nDrafted by `{model}`; review it as untrusted text.\n\n\
         ## Why\n\n```\n{}```\n\n## Eval, one run each side\n\n\
         | fixture | before | after |\n|---|---|---|\n",
        retro.render()
    );
    for (b, a) in before.iter().zip(after) {
        out.push_str(&format!(
            "| {} | {:.2} | {:.2} |\n",
            b.fixture_id, b.score, a.score
        ));
    }
    out.push_str("\nModel output varies between runs; one run is weak evidence.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(id: &str, passed: bool, score: f32) -> EvalResult {
        let mut r = EvalResult::skipped(id, String::new());
        (r.skipped, r.passed, r.score) = (false, passed, score);
        r
    }

    #[test]
    fn the_gate_refuses_any_fixture_getting_worse() {
        let before = [result("a", true, 1.0), result("b", false, 0.5)];
        let same = [result("a", true, 1.0), result("b", false, 0.5)];
        assert!(regressions(&before, &same).is_empty());
        let worse = [result("a", false, 0.5), result("b", true, 1.0)];
        assert_eq!(regressions(&before, &worse).len(), 1);
        assert!(unusable(&result("a", true, 1.0)).is_some(), "no checks");
    }

    #[test]
    fn model_replies_are_bounded() {
        assert!(section("```\n```").is_err());
        assert!(section(&"x".repeat(MAX_ADDITION + 1)).is_err());
        assert!(
            section("```md\n- check gates\n```")
                .unwrap()
                .ends_with("\n- check gates\n")
        );
    }

    #[test]
    fn the_patch_applies_with_and_without_a_final_newline() {
        for original in ["# Agent\nrule\n", "# Agent\nrule", ""] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("AGENTS.md"), original).unwrap();
            let addition = "\n## Lessons\n\n- one\n";
            std::fs::write(
                dir.path().join("p.patch"),
                append_patch("AGENTS.md", original, addition),
            )
            .unwrap();
            let status = std::process::Command::new("git")
                // Windows git defaults to rewriting line endings.
                .args(["-c", "core.autocrlf=false", "apply", "p.patch"])
                .current_dir(dir.path())
                .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
                .status()
                .unwrap();
            assert!(status.success(), "{original:?}");
            let now = std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
            assert!(
                now.ends_with("- one\n") && now.starts_with(original),
                "{now:?}"
            );
        }
    }
}
