use std::fs;
use std::path::PathBuf;

/// Load every `~/.rixagent/skills/<name>/SKILL.md` as a context block.
///
/// Skills are plain markdown the user drops into the skills folder; they are
/// appended to the system prompt on every turn so the agent picks them up
/// without a restart.
pub struct Skill {
    pub name: String,
    pub body: String,
}

impl Skill {
    /// Guard rail: a skill cannot silently eat the whole context window.
    const MAX_BODY_CHARS: usize = 12_000;
    const MAX_SKILLS: usize = 24;

    pub fn dir() -> PathBuf {
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home).join(".rixagent").join("skills");
            }
        }
        PathBuf::from(".rixagent/skills")
    }

    pub fn load_all() -> Vec<Skill> {
        let root = Self::dir();
        let Ok(entries) = fs::read_dir(&root) else {
            return Vec::new();
        };
        let mut found: Vec<Skill> = Vec::new();
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs.into_iter().take(Self::MAX_SKILLS) {
            let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let path = dir.join("SKILL.md");
            let Ok(body) = fs::read_to_string(&path) else {
                continue;
            };
            let body = body.trim().to_string();
            if body.is_empty() {
                continue;
            }
            let body = if body.chars().count() > Self::MAX_BODY_CHARS {
                let cut: String = body.chars().take(Self::MAX_BODY_CHARS).collect();
                format!("{cut}\n… skill truncated at {} chars", Self::MAX_BODY_CHARS)
            } else {
                body
            };
            found.push(Skill {
                name: name.to_string(),
                body,
            });
        }
        found
    }

    /// Rendered block appended to the system prompt. Empty when no skills.
    pub fn render_block(skills: &[Skill]) -> String {
        if skills.is_empty() {
            return String::new();
        }
        let mut out = String::from("\n\n## Loaded skills\n");
        for s in skills {
            out.push_str(&format!("\n### skill: {}\n{}\n", s.name, s.body));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_when_no_dir() {
        // HOME points somewhere without skills for this test process only if
        // the real home lacks them; render_block must always be safe.
        assert_eq!(Skill::render_block(&[]), "");
    }
}
